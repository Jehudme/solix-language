# Runtime Virtual Machine Architecture

| Field | Value |
| :--- | :--- |
| **Tier** | Architecture |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/`](../../crates/solix-runtime/src/), [`crates/solix-common/src/bytecode/`](../../crates/solix-common/src/bytecode/), [`ffi/c/`](../../ffi/c/), [`ffi/rust/`](../../ffi/rust/) |
| **Last Verified** | `2026-12-12` |

## Summary

The Runtime Architecture executes compiled `.slxb` bytecode modules and `.slxp` distributable package archives on a 64-bit register virtual machine engineered around three core properties: ahead-of-time container and bytecode safety, deterministic reference-count reclamation with bounded stop-the-world cycle collection, and predictable native throughput across both interpreted and JIT-compiled execution paths. Sitting downstream of the [Compilation Architecture](compilation.md) and embedded directly by the [Toolchain Architecture](toolchain.md) (`run`, `test`, and `dap`) as well as external Rust host applications, `solix-runtime` transforms verified binary dependency graphs into a relocated multi-module execution image backed by a byte-addressed virtual heap, table-driven exception unwinding, and a stable C-ABI plugin interface.

A strict crate- and module-level trust boundary isolates unsafe machine operations from metadata processing. Container formats and symbol utilities in [`crates/solix-common/src/bytecode/`](../../crates/solix-common/src/bytecode/), plus loading, dependency checking, bytecode verification, `VirtualHeap`, reference counting, cycle detection, unwinding, object layout, value conversion, and debugger modules in [`crates/solix-runtime/src/`](../../crates/solix-runtime/src/), forbid unsafe code. The fixed-address `SharedHeapBuffer` is an explicit storage-boundary exception: it confines `UnsafeCell`, raw pointer access, and the `Send`/`Sync` safety invariants to `memory/shared_buffer.rs`, which denies unsafe operations inside unsafe functions. The interpreter, Cranelift `0.138` JIT engine, and C-ABI dynamic library bridge likewise use explicit unsafe blocks around operations justified by verified bytecode and runtime invariants.

During execution, the virtual machine pairs fixed 8-byte little-endian instruction words (`Format A`, `Format B`, `Format C`, and `Format Call`) with 32-byte `CallFrame` activation records that slide across a unified `register_stack` without copying top-of-frame arguments. Symbolic calls (`CallSymbol`, `CallExtern`, `AllocObjectExtern`) and monomorphic virtual dispatches (`CallVirtual`) quicken dynamically in-place into direct indexed opcodes backed by per-site inline caches, while eligible pure or loop-bearing functions escalate lazily or eagerly into native `x86_64` or `aarch64` machine code via Cranelift `0.138` (`JitMode::{Off, Tiered, Eager}`) with inline bump allocation and inline ARC fast paths bridged through `JitContext`.

Heap safety combines immediate deterministic Automatic Reference Counting (ARC) with a bounded synchronous Bacon-Rajan cycle collector. Every dynamic payload inside `VirtualHeap` sits immediately behind an 8-byte `BlockHeader` encoding block tag, cycle color, and 26-bit strong reference count, firing user-defined `~ClassName()` destructors and iterative `release_worklist` cascades the instant strong ownership reaches zero, validating `weak` references by generation token, and reclaiming unreachable reference cycles within configurable candidate thresholds and microsecond budgets. All subsystem specifications live under the [Runtime VM Specifications Index](../spec/runtime/README.md).

```mermaid
flowchart TD
    Host["Host Embedder / Toolchain Runner"] --> Opts["RuntimeOptions & Container Extraction"]
    Opts --> Context["RuntimeContext (SHA-256 Check, Relocation & Verifier)"]
    Context --> VM["VirtualMachine (@init Post-Order & Entry Validation)"]
    VM --> Fast["Fast Interpreter (run_fast_trap + Quickening)"]
    VM --> Jit["Cranelift 0.138 JIT (Tiered / Eager)"]
    Fast <--> Jit
    Fast --> Heap["VirtualHeap (8B BlockHeader + ARC + Cycle Collector)"]
    Jit --> Heap
    Fast --> Unwind["Table-Driven Exception Unwinder"]
    Fast --> Ffi["NativeRegistry & C/Rust FFI Bridge"]
    Jit --> Ffi
```

> [!IMPORTANT]
> Performance-critical VM dispatch, the fixed-address shared-heap storage boundary, Cranelift codegen, and C-ABI FFI leaves compile under `#![deny(unsafe_op_in_unsafe_fn)]`. Container parsers, dependency checks, the bytecode verifier, `VirtualHeap`, ARC reclamation, and exception unwinding remain under `#![forbid(unsafe_code)]`.

---

## Memory-Safety Boundary and Crate Isolation

Rather than scattering unchecked pointer indexing throughout runtime subsystems or accepting per-instruction runtime bounds checks on every register read, the Solix VM establishes an asymmetric proof boundary. External byte streams, symbol maps, register indices, jump targets, static slots, object layouts, and heap addresses are validated before they reach execution or shared-storage leaves. The shared-buffer leaf performs its own bounds checks and confines raw memory operations behind the fixed-capacity heap's allocation and synchronization invariants.

At the container and bytecode layer, [`crates/solix-common/src/lib.rs`](../../crates/solix-common/src/lib.rs) and every file in [`crates/solix-common/src/bytecode/`](../../crates/solix-common/src/bytecode/) enforce `#![forbid(unsafe_code)]`, ensuring `BinaryProgram::from_bytes` and `SlxpPackage::extract_and_load` cannot incur out-of-bounds reads, integer overflow allocation bombs, or path traversal escapes. Inside [`crates/solix-runtime/src/`](../../crates/solix-runtime/src/), `#![forbid(unsafe_code)]` governs [`options.rs`](../../crates/solix-runtime/src/options.rs), [`context.rs`](../../crates/solix-runtime/src/context.rs), [`verifier.rs`](../../crates/solix-runtime/src/verifier.rs), [`frame/call_frame.rs`](../../crates/solix-runtime/src/frame/call_frame.rs), [`value/model.rs`](../../crates/solix-runtime/src/value/model.rs), [`value/conversions.rs`](../../crates/solix-runtime/src/value/conversions.rs), [`objects/`](../../crates/solix-runtime/src/objects/mod.rs), [`exceptions/`](../../crates/solix-runtime/src/exceptions/mod.rs), the memory allocator and collector modules outside the `shared_buffer.rs` boundary, [`native/builtins.rs`](../../crates/solix-runtime/src/native/builtins.rs), and [`vm/debug.rs`](../../crates/solix-runtime/src/vm/debug.rs). In the Rust FFI SDK, [`ffi/rust/src/value.rs`](../../ffi/rust/src/value.rs) likewise enforces `#![forbid(unsafe_code)]` over `SolixCValue` layout and conversion methods.

The execution, shared-storage, and FFI modules—[`vm/mod.rs`](../../crates/solix-runtime/src/vm/mod.rs), [`vm/engine.rs`](../../crates/solix-runtime/src/vm/engine.rs), [`vm/fast.rs`](../../crates/solix-runtime/src/vm/fast.rs), [`vm/jit/mod.rs`](../../crates/solix-runtime/src/vm/jit/mod.rs), [`vm/jit/compiler.rs`](../../crates/solix-runtime/src/vm/jit/compiler.rs), [`memory/shared_buffer.rs`](../../crates/solix-runtime/src/memory/shared_buffer.rs), [`native/mod.rs`](../../crates/solix-runtime/src/native/mod.rs), [`native/registry.rs`](../../crates/solix-runtime/src/native/registry.rs), and [`native/ffi.rs`](../../crates/solix-runtime/src/native/ffi.rs)—compile under `#![deny(unsafe_op_in_unsafe_fn)]`. Every `unsafe` block inside these modules is anchored to an explicit `// SAFETY:` invariant: `reg_base.add(index)` relies on `verifier.rs` proving `index < num_registers` and `push_frame_window` resizing `register_stack`; shared-buffer pointers rely on fixed allocation, bounds checks, and worker range ownership/synchronization; and C-ABI callbacks validate `SOLIX_VM_CONTEXT_MAGIC` while wrapping foreign invocations inside `std::panic::catch_unwind`.

> [!CAUTION]
> Enabling `--no-verify` (`RuntimeOptions::verify_checksums = false`) disables cryptographic SHA-256 verification for dependency binaries and native shared libraries, and loading native extensions executes host machine code directly inside the VM process. Never enable `--no-verify` or load untrusted shared libraries in security-sensitive deployments.

---

## Container Loading, Verification, Relocation, and Initialization

Before guest code executes, the [Runtime Loader Pipeline](../spec/runtime/loader/README.md) transforms serialized binaries and package archives into a relocated, verified `RuntimeContext`. Every stage operates deterministically over pure safe Rust data structures and surfaces structural defects through `RuntimeError` traps before the VM frame stack initializes.

### `.slxb` Deserialization and `.slxp` Package Extraction

The [Binary Container Loader](../spec/runtime/loader/binary_loader.md) decodes standalone `.slxb` modules through `BinaryProgram::from_bytes` in [`binary.rs`](../../crates/solix-common/src/bytecode/binary.rs). Using its bounds-checked `ByteReader`, the loader computes a single-pass 64-character lowercase `content_sha256` digest over the raw input slice, validates the `SLXB` magic bytes and container version (`1.0` or `1.1`), parses header flags (`FLAG_KIND_LIBRARY`, `FLAG_HAS_EXPORT_AST`), guards pre-allocations against truncated streams (`checked_capacity` and `MAX_INSTANCE_SIZE_BYTES = 64 MiB`), and decodes the static symbol table, `ConstantPool`, `CompiledClass` tables, `CompiledFunction` chunks, `ExportManifest`, and optional `SLXAST01` AST bytes (`R0013` on malformed containers).

When executing packaged distributions (`.slxp`, `.slxarc`, or `.slxpac`), `SlxpPackage::extract_and_load` in [`project.rs`](../../crates/solix-common/src/project.rs) validates ZIP header consistency, enforces ZIP-Slip entry path sanitization, verifies host platform compatibility, and writes extracted bytecode, resources, and host-matched shared libraries from `bin/<target_triple>/` into an extraction cache tracked by `.slxp_meta_<prefix>.bin` sidecar fingerprints (file size and nanosecond mtime). Subsequent runs validate cached binaries and native checksums directly from the sidecar without re-inflating the archive. For container packaging formats produced during compilation, see [SLXB Binary Format](../spec/compilation/outputs/slxb_format.md) and [SLXP Package Container](../spec/compilation/bundling/slxp_container.md).

### Dependency SHA-256 Verification and `--no-verify` Aliasing

Once binaries are decoded, `RuntimeContext::new` runs [Load-Time Dependency & Native Verification](../spec/runtime/loader/dependency_verification.md) via `verify_and_resolve_runtime_dependencies`. Walking a breadth-first work queue over every loaded binary's `export_manifest.dependencies`, the verifier matches each required package against preloaded binaries by normalized package name, SemVer compatibility, and exact 64-character SHA-256 hash. Unloaded dependencies are resolved dynamically when an optional `Arc<dyn ModuleSolver>` is configured via `resolve_by_sha256`, which recursively queues transitive dependencies and attaches any companion shared libraries. Missing packages, SemVer mismatches, or SHA-256 discrepancies immediately fail with `R0023` (`DependencyError`).

Native shared libraries listed in `options.native_libraries` undergo parallel validation before `dlopen` / `LoadLibrary` loading. Unlisted support libraries residing alongside native plugins in target-triple directories are filtered out so transitive C/C++ support dependencies do not trigger spurious plugin probes. When `verify_checksums` is enabled, each native library is hashed with `sha256_file` and compared against `native_library_checksums`, aborting on mismatch with `R0025` (`NativeLibraryChecksumMismatch`). When `--no-verify` (`verify_checksums = false`) is active, checksum rejections are bypassed and compatible loaded dependencies register their requested 16-character SHA-256 prefixes in `LoadedBinary::accepted_hash16_prefixes` so content-addressed external calls continue resolving during local iteration.

### Multi-Binary Relocation and Content-Addressed Symbol Deduplication

`RuntimeContext::new` then merges all primary and secondary binaries into a single flat index space. Each binary is assigned contiguous `static_base_offset`, `function_id_offset`, and `vtable_offset` partitions. Non-synthetic, non-generic static variables, classes, and functions are deduplicated via content-addressed keys (`<pkg>#<sha256_16>::<symbol>`) defined in [`symbols.rs`](../../crates/solix-common/src/bytecode/symbols.rs), permitting distinct hashed versions of a package to coexist cleanly while rejecting conflicting definitions of the same package identity across distinct modules with `R0024` (`DuplicateSymbolDefinition`).

During relocation, intra-binary `GetStatic` and `SetStatic` instructions targeting slots `< binary.static_space_size` are rewritten in-place to `GetStaticDirect` and `SetStaticDirect` using global slot indices. Intra-binary `CallDirect`, `TailCallDirect`, and `PackClosure` targets shift by `function_id_offset`, while `AllocObject`, `Instanceof`, `CastCheck`, `CallInterface`, `TupleInstanceof`, and object-typed `AllocArray` instructions shift by `vtable_offset`, enforcing `MAX_TABLE_ID` (`65_536` per binary, `131_072` relocated). The loader constructs `O(1)` lookup vectors (`flat_vtables`, `flat_itables`, `vtable_lookup`), computes static `class_acyclic` metadata via `compute_class_acyclicity`, populates `NativeRegistry` with builtins and loaded native shared libraries, pre-classifies each function's `FunctionRuntimeMeta` (`trivial_leaf_kind`, `native_fn`, `has_references`, `has_debug_symbols`), and annotates POD `AllocObject` instructions with `FLAG_POD`.

### Pre-Execution Bytecode Verifier (`verifier.rs`)

Every relocated function is audited in pure safe Rust by the [Pre-Execution Bytecode Verifier](../spec/runtime/loader/bytecode_verifier.md) (`verify_program_with_classes` in [`verifier.rs`](../../crates/solix-runtime/src/verifier.rs)). For every `ExceptionHandlerEntry`, the verifier proves `try_start_pc <= try_end_pc <= instruction_count`, `handler_pc < instruction_count`, optional `finally_pc < instruction_count`, `catch_reg < num_registers`, and `try_ref_regs` entries within `num_registers`. Across every instruction word, it validates opcode decoding via `OpCode::from_u8`, register indices `< num_registers`, call/closure windows within `num_registers`, branch targets inside `0..=instruction_count`, constant-pool indices against the owning binary's `ConstantPool`, static slots `< total_static_space`, `AllocObject` vtable IDs and minimum object sizes (`>= 8` and `>= instance_size`), `GetField`/`SetField` byte offsets (`>= 8`, 4-byte aligned, within `max_instance_size`), virtual/interface table bounds, and tuple counts within `MAX_TUPLE_ELEMENTS` (`4096`).

Any verification failure rejects the binary cleanly with `R0013` (`BinaryLoadError`). Once verification succeeds, `RuntimeContext` appends a sentinel `OpCode::Return` when `needs_sentinel_return` detects a control-flow path that can reach `instructions.len()`, eliminating per-instruction PC bounds checks in non-stepping `run_fast_trap`, and tags verified pure-scalar unit-stride backward `ForLoopI32` loops with flag bit `0x10`.

### Post-Order `@init` Initialization and Entrypoint Validation

Constructing a ready VM via `VirtualMachine::new_initialized` runs [Topological `@init` Static Initialization](../spec/runtime/loader/static_initialization.md) before any user entrypoint can inspect static globals. `compute_topological_init_order` runs a cycle-guarded depth-first post-order traversal (`visit_init_binary_post_order`) over each binary's manifest dependencies so all dependency `@init` initializers finish before caller modules run theirs; `VirtualMachine::initialize_statics` invokes those functions once and latches `statics_initialized = true`.

For execution startup, [Entrypoint Discovery & Signature Validation](../spec/runtime/loader/entry_resolution.md) resolves `--entry` overrides, baked `entry_point_id` / `entry_point_symbol` headers, or fallback `main` symbols (`R0008` `EntryPointNotFound` if absent). Prior to invocation, `validate_cli_entry_point` enforces `public` visibility, `int32` or `void` return type, and either `()` or a single CLI array parameter (`string[]`, `char[]`, or `char[][]`), trapping with `R0020` (`InvalidEntryPointSignature`) on invalid signatures and packing host CLI arguments into a heap `ArrayRef` (`type_tag = 13`) of UTF-8 `String` blocks.

---

## 64-Bit Register ISA, Value Model, Call Frames, and VTables

The execution architecture specified under [VM Execution & JIT](../spec/runtime/execution/README.md) replaces operand-stack push/pop traffic with uniform 64-bit register instructions, dual register/heap value encodings, sliding 32-byte call frames, and `O(1)` flat dispatch tables.

### Fixed 8-Byte Instruction Encoding and Superinstructions

Every bytecode operation in [`instruction.rs`](../../crates/solix-common/src/bytecode/instruction.rs) and [`opcodes.rs`](../../crates/solix-common/src/bytecode/opcodes.rs) is a `#[repr(transparent)]` `Instruction(pub u64)` decoded via the zero-allocation `const fn OpCode::from_raw_u8` across 139 active opcodes (`0x00`–`0xEE`). Four fixed-width layouts pack operands cleanly along 8- and 16-bit boundaries:

```text
Format A (3-Register ALU / Field / Array):
 63            48 47            32 31            16 15     8 7      0
+----------------+----------------+----------------+--------+--------+
|    Src2 (16)   |    Src1 (16)   |    Dst (16)    | Flags  | Opcode |
+----------------+----------------+----------------+--------+--------+

Format B (Register + 32-Bit Immediate / Constant / Static):
 63                            32 31            16 15     8 7      0
+--------------------------------+----------------+--------+--------+
|         Imm32 / Index          |    Dst (16)    | Flags  | Opcode |
+--------------------------------+----------------+--------+--------+

Format C (Branch with Signed 32-Bit PC Offset):
 63                            32 31            16 15     8 7      0
+--------------------------------+----------------+--------+--------+
|     Signed PC Offset (i32)     |  CondReg (16)  | Flags  | Opcode |
+--------------------------------+----------------+--------+--------+

Format Call (Windowed Call / Closure Pack):
 63      56 55            40 39            24 23            8 7      0
+----------+----------------+----------------+---------------+--------+
| ArgCount |  ArgBase (16)  |  TargetId (16) |   Dst (16)    | Opcode |
+----------+----------------+----------------+---------------+--------+
```

Bits `8..16` carry compiler-verified semantic flags (`FLAG_WEAK = 0x01`, `FLAG_POD = 0x02`, `FLAG_MOVE = 0x80`, plus `ForLoopI32` loop flags `0x80` step register, `0x40` inclusive `<=`, `0x20` array-fill, `0x10` scalar-loop) so hot handlers avoid extra metadata lookups. High-frequency superinstructions in `0xD0`–`0xEE` fuse immediate arithmetic (`AddI32Imm`, `SubI32Imm`, `MulI32Imm`, `ModI32Imm`, `AddI64Imm`, `AddF64Imm`, `SubF64Imm`, `MulF64Imm`), multiply-accumulate (`MulAddF64`, `AddBandI32`), compare-and-branch (`JumpIfLtI32`..`JumpIfLteI64`, `JumpIfI32Imm`), fused array-check branches (`GetArrayJumpIfFalse`, `GetArrayJumpIfTrue`), typed field accessors (`GetFieldI32`, `GetFieldF64`, `SetFieldI32`, `SetFieldF64`), `TailCallDirect`, `ForLoopI32`, and quickened `CallVirtualDirect`. See the [64-Bit Register VM ISA Specification](../spec/runtime/execution/isa.md) for the complete opcode table.

### Tagged and Unboxed Value Encodings

The [Runtime `Value` Representation](../spec/runtime/execution/value_model.md) bridges ergonomic Rust dispatch with compact heap storage and unboxed JIT SSA registers. Inside `register_stack` and `static_slots`, `Value` (`Null`, `Bool(bool)`, `I32(i32)`, `I64(i64)`, `F64(f64)`, `Ref(u32)`, `FnPtr(u32)`) provides direct enum pattern matching alongside `#[cold] #[inline(never)]` slow-path extractors (`as_i32`, `as_i64`, `as_f64`, `as_ref`, `as_bool`, `as_fn_ptr`) that enforce widening/narrowing semantics or emit `TypeMismatch` (`R0017`).

When serialized into untyped heap object reference fields or reference arrays, `Value::to_raw_u64` packs values into a 64-bit NaN-boxed representation carved out of IEEE-754 quiet NaN space (`CANONICAL_NAN = 0x7FF8_0000_0000_0000`, `TAG_FNPTR = 0x7FFB_0000_0000_0000`, `TAG_NULL = 0x7FFC_0000_0000_0000`, `TAG_BOOL = 0x7FFD_0000_0000_0000`, `TAG_I32 = 0x7FFE_0000_0000_0000`, `TAG_REF = 0x7FFF_0000_0000_0000`, `TAG_MASK = 0xFFFF_0000_0000_0000`). Any 32-bit-range `I64` compacts under `TAG_I32`, while finite `F64` numbers and full 64-bit `I64` payloads occupy raw 64-bit words. Heterogeneous `Tuple` and `Closure` capture slots store 16-byte `(tag_id, payload)` pairs (`to_tagged_parts` / `from_tagged_parts`) matching `SolixCValue`, whereas typed primitive fields, static heap mirror slots (`to_primitive_u64`), and Cranelift SSA registers (`RegType::{I32, I64, F64, Ref}`) operate on raw unboxed values.

### Sliding 32-Byte `CallFrame` Register Windows

Every active invocation lives in a `#[repr(C)]` 32-byte `CallFrame` (asserted at compile time on 64-bit targets in [`call_frame.rs`](../../crates/solix-runtime/src/frame/call_frame.rs)), backed by a matching 32-byte `FunctionCodeSpan` descriptor in `VirtualMachine::func_code`:

```text
CallFrame (32 bytes, #[repr(C)], target_pointer_width = 64):
 0x00..0x04  function_id: u32              (Global index in RuntimeContext.all_functions)
 0x04..0x08  pc: u32                       (Current bytecode PC)
 0x08..0x0C  register_base: u32            (Base index inside VirtualMachine.register_stack)
 0x0C..0x10  register_count: u32           (Frame register window capacity)
 0x10..0x18  inst_ptr: *const Instruction  (Cached instruction slice pointer for zero-lookup returns)
 0x18..0x1C  active_closure: Option<NonZeroU32> (Heap Closure address for UnpackCaptures)
 0x1C..0x1E  binary_id: u16                (Owning binary index for ConstantPool access)
 0x1E..0x20  caller_dst: u16               (Caller destination register index)
```

In `push_frame_window`, described in [Call Frame ABI (`CallFrame`)](../spec/runtime/execution/call_frames.md), the VM slides the register window in-place whenever the caller places arguments at the top of its frame (`caller_arg_start + arg_count >= caller_frame_end`), setting `new_reg_base = caller_arg_start` with zero memory movement. Otherwise it allocates the callee window at `caller_frame_end` and copies the 1, 2, or `arg_count` arguments upward, clearing non-argument `reference_registers` to `Value::Null` so residual stack slots never confuse ARC cleanup. Stateless lambdas pack directly into `Value::FnPtr(func_id)` with zero heap allocation, whereas capturing closures allocate a `BlockTag::Closure` environment attached via `active_closure`. Call recursion beyond `max_call_stack_depth` (default `65_536`) traps deterministically with `StackOverflow` (`R0002`).

### Heap Object Headers, VTables, and Interface ITables

As specified in [Object VTables & Interface ITables](../spec/runtime/execution/objects_and_vtables.md), every class instance starts with a 4-byte `vtable_id` inside its 8-byte payload header (`OBJECT_HEADER_PAYLOAD_SIZE = 8`), followed by fields at aligned offsets `>= 8`; arrays use an 8-byte header (`len: u32`, `elem_size` at `+4`, `type_tag` at `+7`); and tuples and closures use 8-byte headers preceding 16-byte tagged element/capture slots. Virtual calls (`CallVirtual`) resolve methods in `O(1)` via `flat_vtables[vtable_id][slot]`, while interface calls (`CallInterface`, packing `(iface_id << 8) | slot`) index `flat_itables[vtable_id][iface_id][slot]` with fallback to `resolve_interface_method`. Dynamic `Instanceof`, `TupleInstanceof`, and `CastCheck` (`R0006` `InvalidCast`) traverse single-inheritance `base_vtable_id` chains and `itable` lists via `is_instance_of`, while `SetArray` validates object-array covariance against `R0027` (`ArrayStoreMismatch`).

---

## Fast Interpreter Dispatch, Quickening, Builtins, and Cranelift JIT

Instruction dispatch inside [`crates/solix-runtime/src/vm/fast.rs`](../../crates/solix-runtime/src/vm/fast.rs) and [`crates/solix-runtime/src/vm/jit/`](../../crates/solix-runtime/src/vm/jit/) forms an adaptive multi-tier engine that begins at zero-warmup interpreter speed and escalates hot or loop-bearing functions into native machine code without changing observable traps or ARC semantics.

```mermaid
flowchart LR
    Call["Call Site / Entrypoint"] --> Leaf{"Trivial Leaf?"}
    Leaf -- Yes --> InlineEval["Frame-Free Leaf Eval"]
    Leaf -- No --> JitCheck{"JitMode & Eligible?\n(<=4 args, no try/catch)"}
    JitCheck -- "Hot / Eager" --> Clif["Cranelift 0.138 Machine Code"]
    JitCheck -- "Cold / Off / Unsupported" --> FastLoop["run_fast_trap<SINGLE_STEP, TRACK_METRICS>"]
    FastLoop -- "First Symbol / Extern / Virtual Hit" --> Quicken["In-Place Quickening & MonomorphicCallSite"]
    Quicken --> FastLoop
    Clif -- "Alloc / Slow Call / Trap / Poly Virtual" --> Bridge["JitContext C-ABI Helpers (solix_rt_*)"]
    Bridge --> FastLoop
```

### Fast Interpreter Loop (`run_fast_trap`) and Loop Accelerators

The [Fast-Path Interpreter Loop (`run_fast_trap`)](../spec/runtime/execution/interpreter.md) compiles `run_fast_trap<const SINGLE_STEP: bool, const TRACK_METRICS: bool>` into specialized monomorphized loops (`<true, true>` for step/debug, `<false, true>` for telemetry, `<false, false>` for minimum-overhead execution). Across iterations, `inst_ptr`, `pc`, `reg_base`, `current_binary_id`, `current_static_base`, and `local_inst_count` stay resident in CPU registers, flushing `local_inst_count` only when crossing into native calls, `Throw`, or loop exit. All error returns use `VmTrap(Box<RuntimeError>)` built inside `#[cold] #[inline(never)]` functions so normal register paths remain compact.

Hot-path arithmetic and control flow eliminate common bottlenecks directly in the dispatch loop: `ModI32Imm` uses bitmasks for positive powers of two and a compile-time 1024-entry `MOD_MAGIC_TABLE` for `idiv`-free constant modulo (`0 < divisor < 1024`); 1- and 2-instruction `trivial_leaf_kind` functions evaluate inline without pushing a `CallFrame`; pure-scalar `TailCallDirect` reuses the active `CallFrame` in-place; and `ForLoopI32` invokes `try_complete_special_for_loop` to run verified `META_BOOL_1B`/`META_I32_4B`/`META_F64_8B` array fills (`try_complete_array_fill_loop`) or pure-scalar loop bodies (`try_complete_scalar_for_loop`) across all remaining iterations in one native pass.

### Dynamic Bytecode Quickening and Monomorphic Inline Caches

To eliminate repeated string hashing and table lookups, the interpreter performs [Inline Call & Field Quickening](../spec/runtime/execution/quickening.md) via `VirtualMachine::patch_instruction`, mutating the instruction in `context.all_functions`, refreshing `func_code[id].inst_ptr`, and incrementing `quickened_instructions_count`. On first resolution, `CallSymbol` rewrites to `CallNativeDirect`—strictly guarded on `meta.native_fn.is_some()`—or rewrites to `CallDirect` for Solix functions; `CallExtern` resolves cross-binary symbols via `resolve_function_symbol` and quickens to `CallDirect`; and `AllocObjectExtern` resolves `resolve_vtable_info` and quickens to `AllocObject` with `FLAG_POD` preserved.

Virtual dispatch sites quicken optimistically with guarded fallback. On first hit, `CallVirtual` writes `(expected_vtable_id, original_slot, target_func_id)` into `monomorphic_call_caches[func_id][pc]` (`MonomorphicCallSite`) and rewrites the instruction to `CallVirtualDirect`. Subsequent executions perform one cached `expected_vtable_id == vtable_id` check and branch straight into the callee; if a polymorphic receiver misses that guard, `CallVirtualDirect` immediately de-quickens back to `CallVirtual` with polymorphic bit `0x8000` (`site.original_slot | 0x8000`), preventing quickening thrash permanently at that site.

### Built-in Intrinsics and `NativeRegistry` Resolution

Host callbacks bind through [VM Built-in Intrinsics](../spec/runtime/execution/builtins.md) (`builtins.rs`) and the [Native Symbol Registry (`NativeRegistry`)](../spec/runtime/execution/native_registry.md) (`registry.rs`). `register_all_builtins` populates `print`, `println`, `Console::print`, `Console::println`, `assert` (raising `R0018`), `clock`/`now`, and `__builtin_str_concat`, routing output through `OutputSink` when attached by a host or debug adapter. `NativeRegistry::resolve_symbol` resolves both `NativeCallback::Rust` and `NativeCallback::CAbi` handlers in deterministic precedence: exact symbol, stripped signature/arity, hash-stripped name (`strip_hashed_symbol_prefixes`), `::`-to-`_` mangled name, two-segment `Class::method` / `Class_method` tail, and—when `allow_unqualified_fallback` is enabled or the symbol is unqualified—simple function name.

> [!TIP]
> On `x86_64` and `aarch64` non-Wasm targets built with the default `jit` feature, hot loops and eligible leaf/numeric functions compile automatically via Cranelift `0.138` while preserving exact interpreter trap and ARC behavior.

### Optional Cranelift `0.138` JIT Engine

Target-gated under `#[cfg(all(feature = "jit", any(target_arch = "x86_64", target_arch = "aarch64"), not(target_family = "wasm")))]`, the Cranelift `0.138` JIT engine is specified across [JIT Compilation Eligibility & Modes](../spec/runtime/execution/jit/eligibility.md), [Cranelift `0.138` IR Translation & Optimizations](../spec/runtime/execution/jit/codegen.md), and the [JIT Slow-Path C-ABI Bridge (`JitContext`)](../spec/runtime/execution/jit/slow_path_bridge.md). Each function carries a compiled `JitMode` (`Off`, `Tiered`, or `Eager`), overridable globally via `RuntimeOptions::jit_mode` (`effective_jit_mode`), and dispatches lock-free across worker threads via `JitSharedTable`. Under `JitMode::Tiered`, loop-bearing functions compile after `2` calls (`<= 256` instructions) or `10` calls (`> 256` instructions) within a bounded `2ms`/`16ms` compile budget unless `--jit-strict` is enabled, and non-loop functions compile once they reach `call_count >= 50` (scaled for large or slow-op functions, while small `<= 16`-instruction loop-free wrappers dominated by native/extern calls stay interpreted); `JitMode::Eager` compiles immediately on first invocation; and `JitMode::Off` stays inside `fast.rs` (enforced during DAP debugging). Before lowering, `ensure_compiled` and `infer_signature_and_types` verify eligibility: non-native, `param_count <= 21` (`MAX_JIT_CALL_ARGS`), and unambiguous SSA `RegType::{I32, I64, F64, Ref}` inference over `VarTable`, marking ineligible functions `JitCompileState::Unsupported`.

Eligible functions lower through Cranelift `0.138` `FunctionBuilder` (`opt_level = "speed_and_size"` in `Tiered` or `"speed"` in `Eager`, `MemFlagsData::new()`, `BlockArg`, explicit `*_imm_s`/`*_imm_u`). The compiler emits hardware `sqrt` (`fsqrt`) for `Math::sqrt`, applies `signed_div_magic_i32` for `ModI32Imm`, converts self-recursive `TailCallDirect` calls into parameter reassignments plus a branch to `body_entry_block`, hoists `JitContext.heap_ptr` when `!function_can_reallocate_heap`, eliminates redundant block-local null checks and `heap_ptr` reloads via `BlockOptState` (`non_null_mask: u128`), emits inline bump allocation in `AllocObject` and `AllocArray`, emits inline `IncRef`/`DecRef` paths (including lock-free `atomic_cas` for multithreaded acyclic tags `ArrayPrimitive`, `ObjectPod`, and `String`), and guards quickened monomorphic virtual calls against `MonomorphicCallSite`. Whenever JIT code hits an exception, allocation overflow, cycle-candidate push, complex array/field store, or interpreted callee, it crosses the `#[repr(C)]` `JitContext` ABI (`heap_ptr`, `heap_len`, `vm_ptr`, `static_size`, `bump_cursor`, `bump_limit`, `jit_alloc_count`, `jit_alloc_bytes`, `has_trap`, `cycle_collector_enabled`, `pending_trap`) into the registered `solix_rt_*` C helpers (including the stack-buffered `solix_rt_call_native_fast` trampoline for `CallNativeDirect` and cached native `CallExtern` sites), commits bump allocation deltas via `VirtualHeap::commit_jit_bump`, and updates `VmTelemetry` (`jit_compiled_functions`, `jit_compile_time_ns`).

---

## VirtualHeap, Deterministic ARC, Cycle Collection, and Exception Unwinding

Solix guarantees predictable memory reclamation and deterministic `~ClassName()` destructor timing by combining a partitioned byte-addressed heap with immediate ARC release, generation-checked weak slots, bounded cycle reclamation, and table-driven stack unwinding.

### Partitioned `VirtualHeap` and Segregated Free-List Reclamation

Specified in [Virtual Heap (`VirtualHeap`)](../spec/runtime/memory/virtual_heap.md) and [Segregated Free-List Deallocator & Leak Audit](../spec/runtime/memory/deallocator.md), `VirtualHeap` manages a fixed-capacity `SharedHeapBuffer` partitioned into static slots `[0..static_size)` and a dynamic arena `[static_size..static_size + dynamic_capacity)` capped at `RuntimeOptions::heap_size` (`DEFAULT_HEAP_SIZE = 64 MiB`, trapping with `OutOfMemory` `R0001`). Worker heaps share the fixed-address backing allocation and use disjoint TLAB ranges (carving slabs from `free_list` on slow-path refill); writes do not obtain aliased mutable slices, and `RuntimeOptions::track_metrics` defaults to `false` to avoid dispatch-loop overhead. Freed small blocks (`<= 256` bytes, 8-byte aligned) enter 32 intrusive `quick_lists` (`[u32; 32]`) for lock-free `O(1)` reuse when `weak_or_unsplit_count == 0`, while larger blocks and exhausted TLAB ranges route through `FreeListManager` (32 `BTreeSet`-backed power-of-two size-class bins, an `O(1)` `non_empty_bins: u32` bitmask, `MIN_SPLIT_FRAGMENT = 16`, and a `free_by_offset: BTreeMap<usize, usize>` supporting bidirectional left/right neighbor coalescing). At shutdown, `verify_clean_memory` flushes quick-lists and unused TLAB space, verifying `active_live_objects == 0` and single-block coalescing (`R0019` `MemoryLeak`).

Every dynamic block is 8-byte aligned (`ALIGNMENT = 8`) behind an 8-byte `BlockHeader` (`HEADER_SIZE = 8`) defined in [8-Byte `BlockHeader` & Object Memory Layout](../spec/runtime/memory/object_layout.md):

```text
VirtualHeap & 8-Byte BlockHeader Layout:
+-------------------------------+--------------------------------------------------+
| Static Region [0..static_size)| Dynamic Arena [static_size .. +dynamic_capacity) |
| (8B per global static slot)   | [BlockHeader (8B) | Payload (8B-aligned) ...]     |
+-------------------------------+--------------------------------------------------+

BlockHeader (8 bytes immediately preceding payload_addr):
 Bytes 0..4 (u32 LE): size (requested payload bytes or element count)
 Bytes 4..8 (u32 LE): tag_and_ref
  31    28 27  26 25                                                0
 +--------+------+----------------------------------------------------+
 |BlockTag|Color |                ref_count (26 bits)                 |
 | (4 bit)|(2bit)|        MAX_REF_COUNT = 0x03FF_FFFF (immortal)      |
 +--------+------+----------------------------------------------------+
```

The 4-bit `BlockTag` discriminates `Raw` (`0x00`), `Object` (`0x01`), `ArrayU8`..`ArrayF64` (`0x02`..`0x05`), `ArrayRef` (`0x06`), `Tuple` (`0x07`), `Closure` (`0x08`), `String` (`0x09`), `ObjectPod` (`0x0A`), and `ArrayPrimitive` (`0x0B`), while `GcColor` tracks `Black` (`0`), `Gray` (`1`), `White` (`2`), and `Purple` (`3`). Constant-pool strings interned at VM startup carry `ref_count = MAX_REF_COUNT` (`0x03FF_FFFF`), making them immortal to `IncRef`/`DecRef` operations.

### Deterministic ARC, Destructor Cascades, and Generation-Checked `weak` Fields

Under [Deterministic Automatic Reference Counting (ARC)](../spec/runtime/memory/arc.md) (`arc.rs`, `engine.rs`, `fast.rs`), `IncRef` and `DecRef` update `BlockHeader.ref_count` synchronously on assignments and scope exits, while optimizer-emitted `FLAG_MOVE` (`0x80`) transfers ownership out of registers without retain/release pairs. Non-owning `weak` fields (`FLAG_WEAK = 0x01`) never increment strong counts; instead, `SetField` records `(owner_addr, field_addr, target_addr)` inside `VirtualHeap`'s lazily allocated `WeakTracker` (`next_generation`, `live_targets`, `slot_generations`, `slots_by_owner`). When any block is freed via `deallocate`, `force_deallocate`, or `deallocate_pod_fast`, `invalidate_weak_on_free_cold` invalidates its target generation and owned weak slots so future weak reads fail `validate_weak_slot`, rewrite the slot to `Value::TAG_NULL`, and return `Value::Null`.

```mermaid
stateDiagram-v2
    [*] --> LiveStrong: "AllocObject / AllocArray (rc=1, Black)"
    LiveStrong --> LiveStrong: "inc_ref (rc + 1) / FLAG_MOVE transfer"
    LiveStrong --> PurpleSuspect: "dec_ref -> rc > 0 & cyclic class"
    PurpleSuspect --> LiveStrong: "Cycle Scan finds external refs (ScanBlack)"
    PurpleSuspect --> ReclaimBatch: "Cycle Scan rc == 0 (CollectWhite)"
    LiveStrong --> ZeroRef: "dec_ref -> rc == 0"
    ZeroRef --> QuickOrFreeList: "ObjectPod (deallocate_pod_fast)"
    ZeroRef --> DestructorCascade: "Object / ArrayRef / Tuple / Closure"
    ReclaimBatch --> DestructorCascade: "Shield batch -> ~ClassName()"
    DestructorCascade --> QuickOrFreeList: "release_worklist iterative free"
```

When a strong reference count reaches `0`, `ObjectPod` instances reclaim immediately via `deallocate_pod_fast`. Non-POD objects execute any user-defined `~ClassName()` destructor (`destructor_id`) inside `active_destructors: HashSet<u32>` (preventing recursive destruction loops), then iteratively push owned child references onto `VirtualMachine::release_worklist`—eliminating host Rust call-stack overflow even when dropping arbitrarily deep recursive structures.

### Bounded Bacon-Rajan Cycle Collection and `E0341` Configuration

To collect cyclic graphs without non-deterministic tracing pauses, the [Synchronous Bacon-Rajan Cycle Collector](../spec/runtime/memory/cycle_collector.md) (`cycle_collector.rs`) tracks cycle-capable objects (`can_contain_references(tag)`) whose strong count decrements to a non-zero value. Pre-computed `class_acyclic` metadata skips acyclic classes entirely so non-cyclic graphs pay zero buffering cost. When a candidate is painted `GcColor::Purple` and `purple_buffer.len() >= cycle_threshold` (default `1024`), or when guest code invokes `Vm::collect_cycles()`, `collect_cycles_deferred` runs three iterative worklist phases (`MarkGray`, `Scan` / `ScanBlack`, `CollectWhite`), obeying any `cycle_budget_us` time slice (emitting `[W0340]` and deferring remaining roots if exceeded). If any reclaimed cycle object defines `~ClassName()`, `VirtualMachine::collect_cycles` shields the batch via `active_destructors` and `ref_count = 1`, restores trial-decremented external reference counts so destructors can safely inspect surviving objects, executes all cycle destructors, releases external children, and sweeps the cycle with `force_deallocate`. Passing `--cycle-threshold 0` or invalid cycle parameters on `solix run` / `solix test` fails upfront with [`E0341`](../spec/runtime/errors/cycle_config.md).

### Table-Driven Zero-Cost Exception Unwinding

Normal execution incurs zero overhead for `try`/`catch`/`finally` blocks under [Table-Driven Zero-Cost Exception Unwinding](../spec/runtime/memory/unwinding.md) (`exceptions/unwinder.rs` and `execute_throw` in `fast.rs`). When `OpCode::Throw` executes, null throws synthesize `NullReferenceException` when present or trap with `R0005`, and `execute_throw` secures an owned in-flight exception reference (clearing `exc_reg` when owned, or retaining via `inc_ref` when borrowed from a parameter). Walking `call_frames` upward, the unwinder matches `cur_pc = frame.pc - 1` against `ExceptionHandlerEntry` intervals (`try_start_pc <= cur_pc < try_end_pc`), picking the innermost enclosing span and prioritizing typed `catch` handlers over catch-all `finally` handlers at equal span widths. Type matching inspects `String`/`AssertionError` tags and class/interface subtyping via `is_instance_of`. Upon match, `execute_throw` releases all live ARC locals in `handler.try_ref_regs` (preserving `catch_reg` and the active exception), stores `exc_val` into `catch_reg`, and jumps to `handler.handler_pc`; unmatched frames release every `reference_registers` slot, pop their `CallFrame`, and continue unwinding up to `target_depth` or stack exhaustion (`R0014` `UserException`).

```solix
package runtime.lifecycle;

import solix.core.IllegalArgumentException;
import solix.io.Console;

public class ResourceNode {
    public string label;
    public weak ResourceNode parent_ref;

    public ResourceNode(string node_label) {
        this.label = node_label;
    }

    ~ResourceNode() {
        Console::println("Destroyed: " + this.label);
    }
}

public class Main {
    public static int32 main() {
        ResourceNode root_node = new ResourceNode("root");
        try {
            ResourceNode child_node = new ResourceNode("child");
            child_node.parent_ref = root_node;
            if (child_node.parent_ref != null) {
                throw new IllegalArgumentException("forced unwind");
            }
        } catch (IllegalArgumentException error) {
            Console::println("Handled: " + error.message);
        } finally {
            Console::println("Finally ran.");
        }
        return 0;
    }
}
```

> [!TIP]
> For additional user-facing patterns covering deterministic ARC lifetimes, `weak` fields, and structured `try`/`catch`/`finally` error handling, consult the [Memory & ARC Guide](../guide/07_memory_and_arc.md) and [Error Handling Guide](../guide/08_error_handling.md).

---

## Runtime Traps (`R0000`–`R0027`), Host Embedding, and Native FFI Contracts

The external contracts exposed by `solix-runtime` ensure that host applications, debuggers, and cross-language native extensions interact with the VM over stable, audited interfaces.

### Deterministic Trap Semantics (`R0000`–`R0027`) and `VmDebugHook`

Every abnormal runtime failure maps deterministically to one of the active variants of `RuntimeErrorCode` (`R0000`–`R0027`, with `R0009`, `R0011`, and `R0021` retired) cataloged in [Runtime Trap Codes (`R0000`–`R0027`)](../spec/runtime/errors/runtime_traps.md). Clean completion yields `R0000` (`Success`), whereas non-zero `exit(code)` calls return `code` directly from `VirtualMachine::execute()`. Loader and dependency gates produce `R0013` (`BinaryLoadError`), `R0022` (`SharedLibraryError`), `R0023` (`DependencyError`), `R0024` (`DuplicateSymbolDefinition`), and `R0025` (`NativeLibraryChecksumMismatch`); symbol and entrypoint resolution produce `R0007` (`FunctionNotFound`), `R0008` (`EntryPointNotFound`), and `R0020` (`InvalidEntryPointSignature`); opcode and static layout validation produce `R0010` (`InvalidOpCode`) and `R0012` (`InvalidStaticOffset`); execution safety checks produce `R0001` (`OutOfMemory`), `R0002` (`StackOverflow`), `R0003` (`DivideByZero`), `R0004` (`IndexOutOfBounds`), `R0005` (`NullReferenceAccess`), `R0006` (`InvalidCast`), `R0017` (`TypeMismatch`), `R0018` (`AssertionFailed`), `R0026` (`InvalidOperand`), and `R0027` (`ArrayStoreMismatch`); and policy, native, exception, and shutdown checks produce `R0014` (`UserException`), `R0015` (`NativeFunctionError`), `R0016` (`SecurityViolation` under `sandboxed`), and `R0019` (`MemoryLeak`). Under interactive debugging, `VirtualMachine::run_debug` dispatches through `VmDebugHook` (`DebugSignal::{Continue, Pause, Terminate}`) on functions with debug metadata and exposes `inspect_frame_locals`, `inspect_object_fields`, `inspect_array_elements`, `mutate_register`, and `mutate_object_field`.

### Host Embedding Lifecycle (`RuntimeOptions`, `RuntimeContext`, `VirtualMachine`)

Host Rust applications embed the runtime through the three-stage API documented under [Host VM Embedding](../spec/runtime/embedding/README.md). [Runtime Configuration (`RuntimeOptions`)](../spec/runtime/embedding/runtime_options.md) configures binaries, shared libraries, `heap_size` (`64 MiB`), `max_call_stack_depth` (`65_536`), `safe_mode`, `jit_mode`, `track_metrics`, `sandboxed`, `cycle_collector`, `cycle_threshold`, `cycle_budget_us`, `verify_checksums`, `solver`, `container_*` attributes, custom host `native_functions`, and `OutputSink`. Constructing [Coordinated Binary Context (`RuntimeContext`)](../spec/runtime/embedding/runtime_context.md) executes container decoding, SHA-256 verification, symbol relocation, native binding, and AOT bytecode verification. Instantiating [Virtual Machine Lifecycle (`VirtualMachine`)](../spec/runtime/embedding/virtual_machine.md) via `VirtualMachine::try_new` or `VirtualMachine::new_initialized` interns constant-pool strings on `VirtualHeap` and runs `@init` once; hosts then execute `execute()`/`run()` (which runs idempotent `shutdown()` at completion to release static references, drain deferred cycles, and flush TLABs before returning), call arbitrary public functions repeatedly across persistent heap and static state via `invoke_entry()`, read `VmTelemetry` or `get_metric_by_id(0..=64)`, audit heap cleanliness via `verify_clean_memory()`, and finalize via idempotent `shutdown()` / `Drop`.

### Stable C-ABI Contracts (`SolixCValue`, `SolixVmContext`, `solix_vm_*`, and `solix-ffi`)

Native shared library plugins bind to the VM through the [C-ABI `SolixCValue` & `SolixVmContext` Contract](../spec/runtime/ffi/abi_contract.md) implemented across [`native/ffi.rs`](../../crates/solix-runtime/src/native/ffi.rs), [`ffi/c/include/solix_ffi.h`](../../ffi/c/include/solix_ffi.h), and [`ffi/rust/src/`](../../ffi/rust/src/lib.rs):

```text
SolixCValue (16 bytes, #[repr(C)]):
 0x00..0x04  tag: u32      (0=NULL, 1=BOOL, 2=I32, 3=I64, 4=F64, 5=REF, 6=FNPTR)
 0x04..0x08  flags: u32    (Reserved alignment/padding flags)
 0x08..0x10  payload: u64  (Scalar bits or u32 VirtualHeap address / FnPtr ID)

SolixVmContext (#[repr(C)] Host Accessor Table):
 0x00..0x08  magic: u64    (SOLIX_VM_CONTEXT_MAGIC = 0x534F_4C49_5856_4D43 "SOLIXVMC")
 0x08..0x10  vm_ptr: *mut c_void (Opaque VirtualMachine pointer)
 0x10..      27 function pointer slots -> solix_vm_* runtime bridges
```

Every native function conforms to `extern "C-unwind"` taking `(vm_context, arguments, argument_count, out_error)` and returning `SolixCValue`. Through `SolixVmContext`, native extensions read and allocate UTF-8 `String`, `char[]`, `int8[]`, and typed `ArrayRef` blocks (`SOLIX_ARRAY_TAG_I8 = 1` through `SOLIX_ARRAY_TAG_REF = 13`), look up class `vtable_id`s via `solix_vm_get_class_vtable_id` (searching the active `CallFrame`'s `binary_id` first before scanning `all_classes`), allocate objects, read/write 32-bit and 64-bit fields unambiguously via both `*_by_index` and `*_by_offset`, sample `get_vm_metric(0..=55)`, and trigger or tune cycle collection (`collect_cycles`, `set_cycle_threshold`).

The [Dynamic Native Library Loader (`SharedLibraryLoader`)](../spec/runtime/ffi/native_loader.md) validates host platform extensions (`.so`, `.dylib`, `.dll`), opens shared libraries via `libloading`, invokes optional `solix_register_natives` registration hooks, and probes mangled C symbol candidates. Every call in `invoke_c_native` executes inside `std::panic::catch_unwind` (`R0015` on panic) and converts non-null `out_error` payloads back into `RuntimeError::NativeFunctionError`. Extension authors target either the single-header [C/C++ FFI SDK (`solix::ffi` / `solix_ffi.h`)](../spec/runtime/ffi/c_sdk.md) (`SOLIX_REGISTER_MODULE`, `SOLIX_EXPORT_NATIVES_BEGIN`, and all 29 `solix_vm_*` inline helpers including `solix_vm_context_from_ptr`, `solix_vm_alloc_string_len`, `solix_vm_read_string_alloc`, and `solix_vm_set_error`) or the [Rust FFI SDK (`solix-ffi`)](../spec/runtime/ffi/rust_sdk.md) (`SolixVmContext::validate`, `invoke_caught`, and `solix_export!`), while plugins receiving `Value::FnPtr` values coordinate re-entrant [Native-to-Solix Host Callbacks](../spec/runtime/ffi/host_callbacks.md) under the same `SolixCValue` ABI. Step-by-step extension workflows are covered in the [Native Rust Guide](../guide/11_native_rust.md) and [Native C Guide](../guide/12_native_c.md).

---

### STW Safepoint Protocol & Detached Thread Lifecycle

Stop-the-world (STW) cycle collection coordinates with running, blocked, and detached guest threads through `ThreadManager`:

- **Dekker-safe blocked transitions & pure-extern parking:** Blocking transitions (`Thread::join`, `Thread::join_timeout`, `Thread::sleep`, `ThreadManager::stop_and_wait`, and `Mutex`/`ConditionVariable` waits) enter `Waiting` or `Sleeping` via `VmThreadHandle::enter_blocked_state` and return to `Running` via `VmThreadHandle::resume_from_blocked` using `SeqCst` atomic ordering on `state` and `safepoint_flags` (matching `SeqCst` in `begin_stw_pause`), ensuring no waking thread can bypass an active `BIT_STW_PAUSE` without parking. Pure C-ABI native calls (`in_native_call && !in_vm_callback`) are treated as safely parked for STW, and `Mutex` write-lock retries hold `WriterWaiterGuard` across `20ms` `WAIT_SLICE` sleeps to avoid spurious waiter broadcasts.
- **Detached running threads:** Dropping a detached `Thread` handle (`Thread::native_destructor_cleanup`) while the worker is still executing sets `handle_dropped = true` and leaves the `VmThreadHandle` registered in `ThreadManager` until `VirtualMachine::finalize_worker_thread` observes termination and cleans up the entry.
- **Bounded thread-local quick-lists:** Each per-thread `VirtualHeap::quick_lists` bin (8B..256B) is capped at `MAX_QUICK_LIST_PER_BIN = 64` entries; exceeding the cap flushes half the bin back to the shared `FreeListManager` so consumer-only threads cannot hoard freed blocks and starve producers into `OutOfMemory`.

---

## References

### Uses / Redirects To
- [Runtime VM Specifications Index](../spec/runtime/README.md) — Top-level specification catalog organizing loader, execution/JIT, memory, FFI, embedding, and error contracts.
- [Runtime Loader Index](../spec/runtime/loader/README.md) — Subsystem index covering [binary loading](../spec/runtime/loader/binary_loader.md), [dependency & native verification](../spec/runtime/loader/dependency_verification.md), [bytecode verification](../spec/runtime/loader/bytecode_verifier.md), [topological `@init`](../spec/runtime/loader/static_initialization.md), and [entrypoint signature validation](../spec/runtime/loader/entry_resolution.md).
- [VM Execution & JIT Index](../spec/runtime/execution/README.md) — Subsystem index covering the [64-bit ISA](../spec/runtime/execution/isa.md), [value model](../spec/runtime/execution/value_model.md), [32-byte call frames](../spec/runtime/execution/call_frames.md), [vtables/itables](../spec/runtime/execution/objects_and_vtables.md), [fast interpreter loop](../spec/runtime/execution/interpreter.md), [inline quickening](../spec/runtime/execution/quickening.md), [builtins](../spec/runtime/execution/builtins.md), [native symbol registry](../spec/runtime/execution/native_registry.md), and the [Cranelift `0.138` JIT engine](../spec/runtime/execution/jit/README.md) ([eligibility](../spec/runtime/execution/jit/eligibility.md), [codegen](../spec/runtime/execution/jit/codegen.md), [slow-path bridge](../spec/runtime/execution/jit/slow_path_bridge.md)).
- [Memory & ARC Management Index](../spec/runtime/memory/README.md) — Subsystem index specifying [`VirtualHeap`](../spec/runtime/memory/virtual_heap.md), [`BlockHeader` layout](../spec/runtime/memory/object_layout.md), [deterministic ARC](../spec/runtime/memory/arc.md), [free-list coalescing](../spec/runtime/memory/deallocator.md), [Bacon-Rajan cycle collection](../spec/runtime/memory/cycle_collector.md), and [exception unwinding](../spec/runtime/memory/unwinding.md).
- [Native FFI Interoperability Index](../spec/runtime/ffi/README.md) — Subsystem index defining the [C-ABI contract](../spec/runtime/ffi/abi_contract.md), [shared library loader](../spec/runtime/ffi/native_loader.md), [host callbacks](../spec/runtime/ffi/host_callbacks.md), [C/C++ FFI SDK](../spec/runtime/ffi/c_sdk.md), and [Rust FFI SDK](../spec/runtime/ffi/rust_sdk.md).
- [Host VM Embedding Index](../spec/runtime/embedding/README.md) — Subsystem index specifying [`RuntimeOptions`](../spec/runtime/embedding/runtime_options.md), [`RuntimeContext`](../spec/runtime/embedding/runtime_context.md), and [`VirtualMachine`](../spec/runtime/embedding/virtual_machine.md).
- [Runtime Errors & Traps Index](../spec/runtime/errors/README.md) — Catalog of all [`R0000`–`R0027` traps](../spec/runtime/errors/runtime_traps.md) and the [`E0341` cycle-collector config error](../spec/runtime/errors/cycle_config.md).
- [Compilation Architecture](compilation.md) — Produces `.slxb` containers, `.slxp` archives, ARC instructions, and exception handler tables consumed by the runtime.

### Used By / Referenced From
- [Solix Domain Architectures](README.md) — Top-level architecture hub linking all six Solix subsystems.
- [Language Architecture](language.md) — Relies on the runtime for `Value` semantics, virtual dispatch, `~ClassName()` destruction, `weak` references, and `throw` unwinding.
- [Toolchain Architecture](toolchain.md) — Invokes `RuntimeOptions`, `RuntimeContext`, `VirtualMachine`, and `VmDebugHook` through `run`, `test`, and `dap`.
- [Solixlib Architecture](solixlib.md) — Binds standard library `native` declarations against `solixlib_native` and exposes runtime controls in [`solix::system::Vm`](../spec/solixlib/system/vm.md).
- [Toolchain Run Command](../spec/toolchain/commands/run.md) — Configures heap, JIT mode, `--no-verify`, and cycle collector parameters for VM execution.
- [DAP Launch Controller](../spec/toolchain/services/dap/launch.md) — Attaches `VmDebugHook` and forces interpreted debugging mode on `VirtualMachine`.
- [Benchmarks Index](../spec/cicd/benchmarks/README.md) — Measures VM interpreter and Cranelift JIT throughput across benchmark suites.
- [Memory & ARC Guide](../guide/07_memory_and_arc.md) — Developer tutorial demonstrating deterministic ARC destructors and `weak` fields.
- [Error Handling Guide](../guide/08_error_handling.md) — Developer tutorial demonstrating typed exception catching and `finally` unwinding.
- [Native Rust Guide](../guide/11_native_rust.md) — Developer tutorial authoring `solix-ffi` native Rust plugins.
- [Native C Guide](../guide/12_native_c.md) — Developer tutorial authoring `solix::ffi` (`solix_ffi.h`) native C plugins.
