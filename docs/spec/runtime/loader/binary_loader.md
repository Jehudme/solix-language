# Binary Container Loader

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/bytecode/binary.rs`](../../../../crates/solix-common/src/bytecode/binary.rs), [`crates/solix-runtime/src/context.rs`](../../../../crates/solix-runtime/src/context.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The Binary Container Loader ingests raw `.slxb` bytecode files and extracted `.slxp` payloads, validates their structural integrity, interns immutable string constants onto `VirtualHeap`, and relocates multiple independent compilation units into a single flat execution image inside `RuntimeContext`. Because a `.slxb` stream can originate from untrusted caches or third-party packages, deserialization and multi-binary linking operate exclusively in pure safe Rust under `#![forbid(unsafe_code)]`, eliminating buffer over-reads, integer-overflowed allocations, and out-of-bounds table indices before the VM touches a single instruction.

Deserialization begins in `BinaryProgram::from_bytes`, which hashes the raw byte slice in a single pass to populate `content_sha256` and wraps the input in a bounds-checked `ByteReader`. Every class instance size and field offset is capped at `MAX_INSTANCE_SIZE_BYTES` (`64 * 1024 * 1024`, or 64 MiB), while vector pre-allocations are clamped via `checked_capacity` against remaining input bytes so a malformed length prefix cannot trigger an out-of-memory panic. For tooling that only inspects package dependencies or exported ASTs, `BinaryProgram::from_bytes_manifest_only` skips Sections 2–5 without allocating instruction or class vectors.

> [!NOTE]
> The wire layout of Sections 1–7 (`SLXB` magic, version `1.1`, constant pool, class descriptors, function bodies, `ExportManifest`, and `SLXAST01`) is specified in [SLXB Format](../../compilation/outputs/slxb_format.md), and content-addressed symbol mangling rules are defined in [SLXB Symbols](../../compilation/outputs/slxb_symbols.md).

Once [dependency verification](dependency_verification.md) has assembled the full list of required `BinaryProgram` units, `RuntimeContext::new` checks for duplicate static, class, and function symbols (`R0024`), assigns monotonically increasing `static_base_offset`, `function_id_offset`, and `vtable_offset` partitions to each unit, rewrites intra-binary instructions and class tables to global indices, and prepares pre-computed runtime metadata for the [Pre-Execution Bytecode Verifier](bytecode_verifier.md) and VM fast paths.

## Memory-Safety Boundary & Checked Deserialization

Both `crates/solix-common/src/bytecode/binary.rs` and `crates/solix-runtime/src/context.rs` carry crate-module `#![forbid(unsafe_code)]` attributes. `BinaryProgram::from_bytes` never casts raw byte pointers or performs unchecked slice indexing. Instead, `ByteReader` tracks the current cursor offset against `data.len()` and validates every read through explicit helpers.

When `from_bytes` starts, it computes `content_sha256` once via `sha256_hex(bytes)` so downstream dependency checks and symbol mangling never re-serialize the container unless `compute_fresh_sha256` is explicitly requested. It then verifies the 4-byte `SLXB` magic header, checks `version_major == 1` and `version_minor <= 2`, and—in `RuntimeContext::load_binary_file`, `RuntimeOptions::with_binary_bytes`, and `RuntimeContext::new`—enforces `check_compiler_compatibility()` so binaries compiled by a newer Solix toolchain (`E0335`) are rejected cleanly. Boolean and option tags are decoded with `read_flag_bool`, which rejects any byte other than `0` or `1` as `EmissionError::CorruptBinaryContainer`.

To prevent memory-exhaustion attacks from forged section counts, `checked_capacity(count, min_bytes_per_elem, section)` verifies that `count * min_bytes_per_elem` does not exceed the remaining unread bytes in the container and caps initial `Vec::with_capacity` reservations at `4096` elements. Similarly, `read_u64_usize("Classes", MAX_INSTANCE_SIZE_BYTES)` enforces the **64 MiB (`67,108,864` bytes)** ceiling on `CompiledClass::instance_size`, `reference_field_offsets`, `weak_field_offsets`, `field_types`, and `field_names` offsets. Any violation during file I/O or container parsing surfaces as `RuntimeError::BinaryLoadError` (`R0013`) in `RuntimeContext::load_binary_file`.

## Duplicate Symbol Detection & Content-Addressed Isolation

Before relocating a binary unit, `RuntimeContext::new` inspects its static variables, classes, and functions against `defined_statics`, `defined_classes`, and `defined_functions`. When two distinct modules define the same non-synthetic, non-generic symbol, the loader raises `RuntimeError::DuplicateSymbolDefinition` (`R0024`) identifying both conflicting modules.

Generic instantiations (symbols containing `<` and `>`), generic template descriptors listed in `export_manifest.generic_templates`, and module-synthetic or `<lambda_` symbols are excluded from cross-module collision checks. Forwarded or privately-bundled dependency symbols—entries carrying a foreign `<pkg>#<sha256_16>::` prefix, raw static aliases matching a forwarded hashed entry, or symbols prefixed by another loaded/declared dependency package (`pkg != normalized_pkg`)—are also skipped so sibling libraries that bundle a shared dependency (public or private) do not trigger false `R0024` collisions. For named packages (`!package_name.is_empty()`), the deduplication key is mangled with the module's 16-character SHA-256 prefix (`<pkg>#<sha256_16>::<symbol>`), allowing multiple incompatible versions or hashes of a dependency package to coexist in the same VM instance without colliding.

## Multi-Binary Relocation & Table Flattening

Each `BinaryProgram` is compiled with module-local indices starting at `0`. During `RuntimeContext::new`, the loader maintains running partition cursors (`current_static_offset`, `current_function_offset`, and `current_vtable_offset`) and records each unit's base offsets in `LoadedBinary`.

For classes, the loader enforces a per-module `MAX_TABLE_ID` safety cap of `65_536` on raw `vtable_id` and `itable` interface IDs before adding `vtable_offset` with `checked_add`. Every function slot inside `vtable`, every `itable` method list, and `destructor_id` is shifted by `func_offset`. After all binaries are processed, `RuntimeContext::new` verifies that `max_relocated_vtable_id` and `max_iface_id` do not exceed `131_072` (`R0013` on overflow) and materializes `vtable_lookup`, `flat_vtables`, and `flat_itables` for `O(1)` virtual and interface dispatch.

For functions, each `CompiledFunction` receives `static_base_offset = stat_offset`, and its instruction stream is rewritten in place:

1. **Static Slot Specialization:** `OpCode::GetStatic` and `OpCode::SetStatic` whose `imm32()` is less than `binary.static_space_size` are rewritten to `OpCode::GetStaticDirect` and `OpCode::SetStaticDirect` with `absolute_slot = stat_offset + inst.imm32()`.
2. **Function Target Relocation:** When `func_offset > 0`, `CallDirect`, `TailCallDirect`, and `PackClosure` have their `call_target()` shifted by `func_offset as u16`.
3. **Class & Interface ID Relocation:** When `vtable_offset > 0`, `AllocObject` (`src1`), `Instanceof` (`src2`), `CastCheck` with `flags == 0` (`src2`), `TupleInstanceof` (low 7 bits of `flags` when bit `0x80` is set), and `AllocArray` (`src2` or low 7 bits of `flags` when bit `0x80` is set) are shifted by `vtable_offset`. `CallInterface` packs the interface ID in the upper 8 bits of `call_target()` (`target >> 8`) and rejects relocated IDs exceeding `255` with `R0013`.

## Constant Interning & Post-Relocation Optimization Annotations

Following verification via [verify_program_with_classes](bytecode_verifier.md), `RuntimeContext::new` and `VirtualMachine::try_new` finalize runtime metadata for fast execution:

- **String Constant Interning:** Inside `VirtualMachine::try_new`, every `ConstantPoolValue::String` across all `loaded_binaries` is allocated on `VirtualHeap` with `BlockTag::String`, populated with its UTF-8 bytes, and pinned with `ref_count = MAX_REF_COUNT` so ARC never frees interned literals. `Int64` and `Float64` entries are cached directly as `Value::I64` and `Value::F64` in `const_pool_cache`.
- **POD & Acyclicity Tagging:** `RuntimeContext::new` computes `class_acyclic` via `compute_class_acyclicity` (so the cycle collector skips purple-buffer pushes for acyclic classes) and sets `FLAG_POD` on `AllocObject` instructions targeting plain-old-data classes.
- **Trivial Leaf & Scalar Loop Classification:** `classify_trivial_leaf` identifies 1- and 2-instruction pure scalar leaf functions (`ReturnValue` of a parameter, or `AddI32Imm`/`SubI32Imm`/`MulI32Imm` followed by `ReturnValue`) for frame-free fast-call evaluation. `mark_scalar_for_loops` tags unit-stride backward `ForLoopI32` loops (up to 24 instructions, pure ALU body, forward-only internal branches) with flag bit `0x10`.
- **Sentinel `Return` Insertion:** For any function whose last instruction is not a terminator (`Return`, `ReturnValue`, `Exit`, `Throw`, `Jump`, `Switch`) or that contains a branch targeting `instructions.len()`, the loader appends a sentinel `OpCode::Return` after verification while preserving `logical_inst_len` in `FunctionRuntimeMeta`.

> [!WARNING]
> Exceeding `MAX_INSTANCE_SIZE_BYTES` (64 MiB), `MAX_TABLE_ID` (`65_536`), the relocated table bound (`131_072`), or the 8-bit `CallInterface` interface ID limit (`255`) aborts loading immediately with `RuntimeError::BinaryLoadError` (`R0013`).

---

## References

### Uses / Redirects To
- [Loader Index](README.md) — Places binary deserialization and relocation as the first stage of the runtime loader pipeline.
- [Load-Time Dependency & Native Verification](dependency_verification.md) — Explains how `RuntimeContext::new` resolves and verifies additional `BinaryProgram` units before relocation begins.
- [Pre-Execution Bytecode Verifier](bytecode_verifier.md) — Audits the relocated `all_functions` and `all_classes` tables immediately before sentinel `Return` insertion.
- [SLXB Format](../../compilation/outputs/slxb_format.md) — Specifies the exact 7-section binary wire encoding decoded by `BinaryProgram::from_bytes`.
- [SLXB Symbols](../../compilation/outputs/slxb_symbols.md) — Specifies `<pkg>#<sha256_16>::<symbol>` mangling used for content-addressed symbol isolation.
- [Runtime Traps](../errors/runtime_traps.md) — Documents `R0013` (`BinaryLoadError`) and `R0024` (`DuplicateSymbolDefinition`).

### Used By / Referenced From
- [Loader Index](README.md) — Indexes this specification as Stage 1 of the loader pipeline.
- [Runtime Context](../embedding/runtime_context.md) — Documents the `RuntimeContext` fields (`loaded_binaries`, `all_functions`, `flat_vtables`, `function_meta`) populated by this loader.
