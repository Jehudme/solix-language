# Static Partition & `@init` Layout (`static_layout.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/emitter/static_layout.rs`](../../../../../crates/solix-compilation/src/phases/emitter/static_layout.rs), [`crates/solix-compilation/src/phases/binder/binder.rs`](../../../../../crates/solix-compilation/src/phases/binder/binder.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Solix allocates all module-level globals and class `static` fields inside a contiguous per-binary static memory partition managed at runtime by `VirtualHeap` and populated before `main()` executes. During bytecode emission, [`static_layout.rs`](../../../../../crates/solix-compilation/src/phases/emitter/static_layout.rs) assigns each static symbol a deterministic, zero-based `u32` slot index via `StaticLayout` and synthesizes the module initializer function (`@init`, or `<pkg>::@init` when package-qualified) at function index `0`.

Because static field initializers may reference other static variables declared later in the same file or across separate compilation units, emitting initializers in source order would observe uninitialized zero/null slots. To guarantee deterministic initialization order, `BinderPhase` first validates that static initializer dependencies form a directed acyclic graph—rejecting cycles with diagnostic `E0319`—and `static_layout.rs` then topologically sorts `StaticVariableDecl` entries before emitting `OpCode::SetStatic` instructions into `@init`.

> [!NOTE]
> For how the runtime executes `@init` across dynamically and statically linked dependency graphs before entering `main()`, consult [Static Initialization](../../../runtime/loader/static_initialization.md) and [Virtual Heap](../../../runtime/memory/virtual_heap.md).

## `StaticLayout` Slot Allocation and Aliasing

`StaticLayout` maintains three fields: `symbol_to_slot: HashMap<String, u32>`, `static_symbols_map: Vec<(String, u32)>`, and `static_space_size: u32`. Calling `StaticLayout::assign_static` checks whether `symbol` already has an assigned slot; if not, it allocates the current `static_space_size`, increments `static_space_size` with `saturating_add(1)`, inserts the mapping into `symbol_to_slot`, and appends `(symbol, slot)` to `static_symbols_map` for serialization into the `.slxb` container.

`StaticLayout::lookup_slot` resolves a static symbol to its `Option<u32>` slot index during instruction emission (`OpCode::GetStatic` and `OpCode::SetStatic`). When a static field can be referenced under multiple names—such as an unqualified `Class::field` alongside its package-qualified `pkg::Class::field`, or a top-level module `static` referenced by its short name—`StaticLayout::alias_slot` registers the alias in `symbol_to_slot` pointing to the existing slot without adding duplicate entries to `static_symbols_map` or inflating `static_space_size`.

## Topological Ordering and `E0319` Cycle Detection

Each static variable or class `static` field collected for initialization is represented as a `StaticVariableDecl` containing `symbol: String`, `span: Span`, `initializer: Option<Expression>`, and `is_top_level: bool`. Before emission begins, `BinderPhase` in [`binder.rs`](../../../../../crates/solix-compilation/src/phases/binder/binder.rs) constructs a dependency graph among declared static fields and runs a depth-first cycle detector (`detect_static_dependency_cycle`). If any static field initializer transitively depends on itself, `BinderPhase` emits `BindingError::CyclicStaticFieldDependency` (`E0319`) carrying the formatted `cycle_path` (for example, `Config::alpha -> Config::beta -> Config::alpha`) and halts compilation.

> [!WARNING]
> Cyclic static field initialization (`E0319`) is a compile-time error in Solix. Unlike languages that leave cyclic statics partially zero-initialized, Solix rejects cyclic static initializer graphs during binding so `@init` always has a well-defined topological order.

Within `static_layout.rs`, `topologically_sort_static_variables` orders the validated `StaticVariableDecl` slice using Kahn's algorithm. It builds a `symbol_to_index` map keyed by both the full `variable.symbol` and its trailing `Class::field` suffix, walks each initializer expression with `collect_expr_symbol_references` (`Identifier`, `MemberAccess`, `Binary`, `Unary`, `Assignment`, `Ternary`, and `MethodCall` nodes) to extract referenced symbols, and populates `adjacency_list` and `in_degree` for every distinct dependency (`dep_index != index`). A `VecDeque` work queue drains zero-in-degree variables in declaration order and decrements dependent in-degrees until all reachable nodes are ordered.

## Module `@init` Synthesis

`synthesize_module_init` and `synthesize_module_init_with_options` construct a `CompiledFunction` named `@init` (or `qualify_with_package(prefix, "@init")` when `package_prefix` is non-empty) with zero parameters and a fresh `RegisterAllocator`. The function configures an `Emitter` with the module's `StaticLayout`, `node_types`, `sources`, `function_ids`, `class_layouts`, optional `package_prefix`, and optional [`ExternalSymbolMangler`](external_mangler.md).

For each declaration in the topologically sorted list that carries an `init_expr`, the synthesizer looks up its assigned `slot` via `layout.lookup_slot` (returning `EmissionError::SymbolNotFound` if missing), emits `init_expr` into `result_register`, and emits `Instruction::format_b(OpCode::SetStatic, 0, result_register, slot)`. Because `OpCode::SetStatic` retains reference-typed values inside the static partition, if `emitter.query_type(init_expr.span()).is_reference_type()` is `true` and `init_expr` is not an `Expression::Identifier` (meaning `result_register` holds an owned temporary rather than a borrowed identifier), the synthesizer emits `OpCode::DecRef` on `result_register` before freeing the temporary. Finally, `@init` appends `OpCode::Return` and records `allocator.peak_registers()` on `init_func.num_registers`.

## References

### Uses / Redirects To
- [Binder Diagnostics](../../diagnostics/binder_errors.md) — Documents `CyclicStaticFieldDependency` (`E0319`) emitted when static initializers form a dependency cycle.
- [External Mangler](external_mangler.md) — Supplies `<pkg>#<sha256_16>::` qualification when `@init` expressions reference external dependency types, functions, or statics.
- [Static Linker](static_linker.md) — Relocates dependency `static_space_size`, `static_symbols_map`, and dependency `@init` functions during static linking.
- [Runtime Static Initialization](../../../runtime/loader/static_initialization.md) — Specifies how the VM executes `@init` functions across dependency modules prior to `main()`.

### Used By / Referenced From
- [Bytecode Emitter Index](README.md) — Indexes static partition allocation and `@init` synthesis within the emitter subsystem.
- [Compilation Architecture](../../../../architecture/compilation.md) — Describes how `@init` at function ID `0` fits into the overall compilation pipeline.
- [SLXB Format](../../outputs/slxb_format.md) — Persists `static_space_size` and `static_symbols_map` in the binary container header.
