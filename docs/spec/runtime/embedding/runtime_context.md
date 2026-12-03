# Coordinated Binary Context (`RuntimeContext`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/context.rs`](../../../../crates/solix-runtime/src/context.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`RuntimeContext` is the `#![forbid(unsafe_code)]` linking, verification, and symbol-resolution coordinator that transforms a [`RuntimeOptions`](runtime_options.md) configuration into an immutable, execution-ready program image for [`VirtualMachine`](virtual_machine.md). When `RuntimeContext::new` runs, it loads any disk `.slxb` files from `binary_paths`, resolves and SemVer-validates transitive package dependencies, detects duplicate symbol definitions across modules, relocates per-binary static slots, function IDs, and class/interface table indices into unified global tables, attaches native shared libraries, and executes Tier 1 AOT bytecode verification.

By performing all relocation, symbol hashing, acyclicity analysis, and bytecode verification up front in safe Rust, `RuntimeContext` establishes the soundness invariants required by the VM's unchecked fast interpreter and Cranelift JIT. Once `RuntimeContext::new` returns `Ok(context)`, the resulting `all_functions`, `function_meta`, `flat_vtables`, `flat_itables`, and `class_acyclic` arrays are indexed by flat `u32`/`usize` offsets with `O(1)` lookup cost and no runtime string hashing on hot paths.

> [!IMPORTANT]
> `RuntimeContext::new` enforces Tier 1 verification via [`verify_program_with_classes`](../loader/bytecode_verifier.md) before returning. Any malformed instruction, out-of-bounds register, invalid branch target, or oversized vtable/interface table (`MAX_TABLE_ID = 65_536` per binary, `131_072` relocated) aborts context creation with a `RuntimeError` before a `VirtualMachine` can be instantiated.

## Multi-Binary Loading & Dependency Verification

`RuntimeContext::new` begins by reading every path in `options.binary_paths` via `load_binary_file` and appending the deserialized `BinaryProgram` values to `options.binaries`. It then invokes `verify_and_resolve_runtime_dependencies(&mut options)`, which walks a breadth-first work queue of `export_manifest.dependencies` across all loaded binaries. Each dependency is checked for package name match, SemVer compatibility (`PackageVersion::is_compatible_with`), and—when `requirement.sha256` is non-empty and `verify_checksums` is enabled—exact 64-character SHA-256 digest equality. If a required dependency is missing and a `ModuleSolver` is configured, the context auto-mounts the resolved unit; otherwise it fails with [`R0023`](../errors/runtime_traps.md#r0023--dependencyerror) (`RuntimeError::DependencyError`), as detailed in [Dependency Verification](../loader/dependency_verification.md).

For each loaded binary, `RuntimeContext` computes the full lowercase SHA-256 digest (`LoadedBinary::sha256`) and derives a 16-character content-addressed prefix (`accepted_hash16_prefixes`). When `verify_checksums` is `false`, `RuntimeContext` also records compatible alias prefixes from dependency manifests so cross-package calls can still bind without exact hash matches.

## Symbol Deduplication & Global Relocation

Across all loaded binaries, `RuntimeContext` enforces global uniqueness for non-synthetic, non-generic static variables, classes, and functions. Using content-addressed mangling (`mangle_external_symbol` for package-owned symbols), it checks `defined_statics`, `defined_classes`, and `defined_functions`. If two distinct modules define the same symbol, `RuntimeContext::new` returns `RuntimeError::DuplicateSymbolDefinition` ([`R0024`](../errors/runtime_traps.md#r0024--duplicatesymboldefinition)).

Each binary is assigned contiguous slices of the global static partition (`static_base_offset`), global function table (`function_id_offset`), and class/interface table (`vtable_offset`). During relocation, `RuntimeContext` rewrites intra-module `GetStatic` and `SetStatic` instructions with in-bounds local slots into direct `GetStaticDirect` and `SetStaticDirect` instructions carrying the absolute global slot. When `func_offset > 0` or `vtable_offset > 0`, it also relocates `CallDirect`, `TailCallDirect`, `PackClosure`, `AllocObject`, `Instanceof`, `CastCheck`, `CallInterface`, `TupleInstanceof`, and `AllocArray` operands, failing with [`R0013`](../errors/runtime_traps.md#r0013--binaryloaderror) if a relocated `CallInterface` interface ID exceeds the 8-bit `255` opcode limit.

## Native Binding, Precomputed Metadata & AOT Passes

After flattening `all_classes` into `O(1)` lookup vectors (`vtable_lookup`, `flat_vtables`, `flat_itables`) and computing static acyclicity (`class_acyclic`) so acyclic classes skip purple-buffer insertion in the [Cycle Collector](../memory/cycle_collector.md), `RuntimeContext` builds `NativeRegistry::with_builtins()`. It registers host Rust callbacks from `options.native_functions`, validates SHA-256 checksums on `options.native_libraries` when `verify_checksums` is `true` (raising [`R0025`](../errors/runtime_traps.md#r0025--nativelibrarychecksummismatch) on mismatch), and loads each shared library via `SharedLibraryLoader` ([`R0022`](../errors/runtime_traps.md#r0022--sharedlibraryerror) on failure), retaining `Arc` handles in `shared_libraries`.

For every function in `all_functions`, `RuntimeContext` constructs a `FunctionRuntimeMeta` entry caching `binary_id`, resolved `native_fn: Option<NativeCallback>`, `num_registers`, `logical_inst_len`, `has_references`, `has_debug_symbols`, `jit_mode`, and `classify_trivial_leaf` classification (`0` = none, `1` = return parameter, `2` = `add_imm`, `3` = `sub_imm`, `4` = `mul_imm`). It annotates `AllocObject` instructions targeting POD classes with `FLAG_POD`, runs Tier 1 AOT bytecode verification, appends a sentinel `OpCode::Return` to functions whose control flow can reach `instructions.len()` so the fast loop omits per-instruction bounds checks, tags pure-scalar unit-stride `ForLoopI32` instructions (`0x10`), and computes `init_function_ids` in topological dependency post-order via `compute_topological_init_order`.

At runtime, embedders and VM subsystems query `RuntimeContext` through `get_function`, `get_function_by_symbol`, `get_class_by_vtable_id`, `is_class_acyclic`, `resolve_entry_function_id`, `resolve_static_slot`, `resolve_function_symbol`, `resolve_vtable_info`, and `get_constant_pool`. Quickening passes mutate instruction words in place through `patch_instruction`, which updates `all_functions[func_id].instructions[pc]` safely.

---

## References

### Uses / Redirects To
- [Embedding Index](README.md) — Parent embedding group outlining the configuration-context-VM pipeline.
- [Runtime Configuration (`RuntimeOptions`)](runtime_options.md) — Supplies the binaries, solver, native hooks, and checksum policy consumed by `RuntimeContext::new`.
- [Binary Loader](../loader/binary_loader.md) — Specifies the `.slxb` binary format and `LoadedBinary` metadata fields.
- [Dependency Verification](../loader/dependency_verification.md) — Details SemVer matching and SHA-256 dependency graph resolution.
- [Bytecode Verifier](../loader/bytecode_verifier.md) — Specifies the Tier 1 AOT verification pass executed at the end of `RuntimeContext::new`.
- [Static Initialization](../loader/static_initialization.md) — Details topological post-order `@init` scheduling (`init_function_ids`).
- [Entry Resolution](../loader/entry_resolution.md) — Specifies how `resolve_entry_function_id` resolves exact, package-qualified, and fallback entry symbols.

### Used By / Referenced From
- [Embedding Index](README.md) — Parent embedding group.
- [Virtual Machine Lifecycle (`VirtualMachine`)](virtual_machine.md) — Owns `RuntimeContext` and reads `func_code`, `function_meta`, `flat_vtables`, and `init_function_ids` during execution.
