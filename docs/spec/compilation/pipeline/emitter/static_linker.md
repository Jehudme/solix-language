# Static Dependency Bundling (`reachability.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/emitter/reachability.rs`](../../../../../crates/solix-compilation/src/phases/emitter/reachability.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Solix supports dual-mode linking (`LinkMode::Dynamic` vs `LinkMode::Static`, configured via `static: true` in `manifest.yaml` or `--link static`). When dynamic linking is active, [`apply_reachability_and_static_linking`](../../../../../crates/solix-compilation/src/phases/emitter/reachability.rs) returns immediately without modifying the `BinaryProgram`, leaving `OpCode::CallExtern`, `OpCode::AllocObjectExtern`, and external static references to be resolved by the runtime loader. When `is_static_mode` is `true`, `StaticLinker` performs whole-program call-graph reachability analysis, imports all reachable dependency functions, classes, static slots, constant-pool entries, and source-file metadata directly into the target `BinaryProgram`, rewrites external opcodes into local direct instructions, and prunes dead code.

In addition to eliminating external `.slxb` runtime dependencies for standalone executables, `StaticLinker` compacts all surviving class, interface, and tuple `vtable_id` values into dense 1-based indices via `compact_program_vtables`. This compaction guarantees that merged multi-package binaries continue to fit within the compact bitfield limits of `OpCode::CallInterface` (8-bit interface ID `<= 255`) and `OpCode::TupleInstanceof` (7-bit type-tag `<= 127`).

> [!NOTE]
> For how `LinkMode::Static` clears `ExportManifest::dependencies` during final container assembly and how the runtime loader executes standalone vs dynamically linked binaries, consult [API Export](api_export.md) and the [Binary Loader Specification](../../../runtime/loader/binary_loader.md).

## Root Seeding and Reachability Discovery

`StaticLinker::seed_roots` determines the starting set of reachable functions based on whether the target binary has an executable entrypoint (`has_executable_entry`):

- **Executable Targets:** If `entry_point_id` is present and within `local_function_count`, that function index is enqueued; otherwise, local functions matching `entry_point_symbol` are enqueued. In addition, every local function whose symbol satisfies `is_initializer_or_entry_root` (`@init`, `<init`, `<module_init>`, `main`, or `::main`) is enqueued as a root.
- **Library Targets:** When `program.target_kind()` is `TargetKind::Library` or no executable entrypoint exists, `seed_roots` enqueues all `0..local_function_count` functions so public library exports remain intact (even when the library carries an `@EntryPoint` for downstream consumers) while still importing and rewriting any statically linked dependency targets they reference.

`StaticLinker::discover_reachable` then runs a breadth-first traversal over `work_queue`, inspecting every instruction in each reachable function:

- Local `OpCode::CallDirect` and `OpCode::LoadFnPtr` instructions enqueue their target function indices, while `OpCode::AllocObject`, `OpCode::Instanceof`, `OpCode::CastCheck`, `OpCode::TupleInstanceof`, `OpCode::AllocArray` (with reference-type flag `0x80`), and `OpCode::CallInterface` enqueue all methods, base classes, and interface `itable` implementations belonging to the referenced `vtable_id` via `enqueue_class_methods`.
- `OpCode::CallExtern` instructions resolve the constant-pool symbol—honoring `<pkg>#<sha256_16>::` hash prefixes via `find_hash_matched_dep` before falling back to normalized name/arity matching—import the target dependency function into `program.functions` via `import_dep_function`, and record the `(func_idx, inst_pc) -> imported_func_idx` mapping in `call_extern_rewrites`.
- `OpCode::AllocObjectExtern` instructions resolve and import the target dependency `CompiledClass` via `import_dep_class` (deduplicating canonical `solix::core::*` classes and interfaces by normalized symbol name only when `instance_size` and `field_types` match, backfilling any `u32::MAX` stub `vtable`/`itable` slots or missing `destructor_id` from the dependency's compiled implementation, and preserving SHA-256 digest isolation for versioned third-party package classes), enqueue its methods and constructors, and record the new `vtable_id` in `alloc_extern_rewrites`.
- `OpCode::GetStaticGlobal` and `OpCode::SetStaticGlobal` instructions locate the owning dependency via `find_dep_static_owner` and call `ensure_dep_static_space`, which extends `program.static_space_size`, relocates `static_symbols_map` entries (adding both raw and `<pkg>#<sha256_16>::` mangled aliases), and imports the dependency's `@init` / `<module_init>` initializers so relocated static globals are initialized at startup.

Whenever a dependency function is imported by `import_dep_function`, its instructions are relocated in place: constant-pool operands (`LoadConst`, `LoadString`, `CallExtern`, `AllocObjectExtern`, `GetStaticGlobal`, `SetStaticGlobal`) are copied into `program.constant_pool` via `relocate_constant`, local `CallDirect`/`LoadFnPtr` targets are recursively imported and remapped, `AllocObject`/`Instanceof`/`CastCheck`/`AllocArray` `vtable_id` operands are remapped through `import_dep_class`, `GetStatic`/`SetStatic` slots are shifted by `ensure_dep_static_space(dep_idx)`, and `source_map` file IDs are shifted by `ensure_dep_source_offset(dep_idx)`.

## Instruction Rewriting, Pruning, and VTable Compaction

Once `work_queue` drains, `StaticLinker::rewrite_external_instructions` converts every recorded external call and allocation site in-place: `OpCode::CallExtern` becomes `OpCode::CallDirect` targeting the imported function index, `OpCode::AllocObjectExtern` becomes `OpCode::AllocObject` encoding the resolved `vtable_id` in `src1`, `instance_size` in `src2`, and `FLAG_POD` when `class_item.is_pod()` is `true`, and `OpCode::AllocArray` sites recorded in `extern_array_elem_symbols` (resolving consumer-monomorphized dependency generics against `program.classes` by stripped symbol before falling back to `dependency_programs`) are patched with the resolved `vtable_id`.

`StaticLinker::prune_and_remap` then removes all unreachable functions from `program.functions`, constructs an `old_idx -> new_idx` remap table, and updates `entry_point_id`, every `CallDirect` and `LoadFnPtr` instruction, and every `vtable` / `itable` method index across `program.classes`.

Finally, `compact_program_vtables` collects all `vtable_id`, `base_vtable_id`, and `itable` interface IDs referenced across `program.classes` and live bytecode instructions. To prevent 7-bit and 8-bit opcode field overflows when merging large dependency graphs, it assigns dense 1-based IDs in strict priority order: `TupleInstanceof` class IDs first (must fit in `0x7F` = `127`), `CallInterface` interface IDs second (must fit in `u8::MAX` = `255`), and all remaining concrete class IDs last (must fit in `u16`).

> [!WARNING]
> If the number of distinct tuple types exceeds `127`, distinct interface IDs exceeds `255`, or total compacted class IDs exceeds `65,535`, `compact_program_vtables` aborts linking with `EmissionError::ContainerSerializationFailed` (`E0308`).

## References

### Uses / Redirects To
- [External Mangler](external_mangler.md) — Produces `<pkg>#<sha256_16>::` operands that `StaticLinker` matches against dependency SHA-256 digests.
- [Static Layout](static_layout.md) — Defines the `static_space_size` and `static_symbols_map` layout that `ensure_dep_static_space` relocates across statically linked dependencies.
- [API Export](api_export.md) — Explains how `LinkMode::Static` clears `ExportManifest::dependencies` after static bundling.
- [Emission Errors](../../diagnostics/emission_errors.md) — Documents `ContainerSerializationFailed` (`E0308`) raised when compacted VTable or interface IDs exceed opcode bit limits.
- [Runtime VM ISA](../../../runtime/execution/isa.md) — Specifies the instruction encodings for `CallExtern`, `CallDirect`, `AllocObjectExtern`, `AllocObject`, `CallInterface`, and `TupleInstanceof`.

### Used By / Referenced From
- [Bytecode Emitter Index](README.md) — Indexes static dependency bundling and dead-code elimination within the emitter subsystem.
- [Compilation Architecture](../../../../architecture/compilation.md) — Describes dual-mode `LinkMode::Static` vs `LinkMode::Dynamic` linking in the compiler architecture.
