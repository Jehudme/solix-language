# Generic Blueprint Monomorphizer (`monomorphizer.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/binder/monomorphizer.rs`](../../../../../crates/solix-compilation/src/phases/binder/monomorphizer.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The generic blueprint monomorphizer (`GenericBlueprintRegistry` in `crates/solix-compilation/src/phases/binder/monomorphizer.rs`) instantiates concrete class declarations and memory layouts from generic AST templates on demand during semantic binding. Rather than erasing generic type parameters into boxed heap pointers at runtime, Solix specializes each distinct combination of template and concrete type arguments at compile time so every instantiated class receives exact primitive field sizes, GC reference-field bitmaps, and a dedicated `vtable_id`.

Monomorphization operates lazily whenever the binder resolves a parameterized type reference. `GenericBlueprintRegistry::monomorphize_class` normalizes the template name, checks its cache of already-instantiated mangled symbols, enforces the compile-time recursion depth cap (`E0318`), validates type argument arity (`E0216`) and generic bounds (`E0297`), and synthesizes a concrete `ClassDeclaration` and `ClassLayout` with all generic parameters substituted.

> [!NOTE]
> For the surface `.slx` syntax of generic declarations and type parameter bounds, see [Generic Declaration](../../../language/statements/declarations/generic.md). Diagnostic definitions for `E0216`, `E0297`, and `E0318` are cataloged in [Binder Errors](../../diagnostics/binder_errors.md).

## Blueprint Registration & Name Mangling

During symbol discovery, every generic class declaration is recorded as a `GenericBlueprint` containing its `source_id`, `package_prefix`, unqualified `name`, `fully_qualified_name`, ordered `parameter_names`, and original `ClassDeclaration` AST. Calling `GenericBlueprintRegistry::register_blueprint` indexes the blueprint under its fully qualified name as well as both `::` and `.` separator variants so lookups succeed regardless of how the caller formatted the module path. Unqualified names are tracked in `simple_blueprints` unless two distinct namespaces declare a generic class with the same simple name, in which case the simple name is evicted to `ambiguous_simple_names` and callers must qualify the template.

Concrete specializations are keyed by `GenericBlueprintRegistry::mangle_name`, which formats `<base_name><ArgOne, ArgTwo>` by joining the display strings of each resolved `Type` with `", "`. Both the requested name and the blueprint's `fully_qualified_name` are checked against `instantiated_classes` (including `::` and `.` variants) before any new synthesis occurs, guaranteeing that repeated references to the same specialization reuse the exact same `SymbolId` and `ClassLayout`.

## On-Demand Specialization & Bounds Enforcement

When a specialization is not yet cached, `monomorphize_class` increments `current_instantiation_depth` and delegates to `monomorphize_class_inner`, decrementing the depth counter when the call returns. If `current_instantiation_depth` reaches `MAXIMUM_GENERIC_INSTANTIATION_DEPTH` (`64`), specialization aborts immediately with `BindingError::GenericInstantiationDepthExceeded` (`E0318`) to prevent unbounded recursive instantiations such as self-referential generic expansions from exhausting the compiler stack.

Inside `monomorphize_class_inner`, the registry resolves the blueprint (returning `BindingError::UndefinedSymbol` if missing) and compares `blueprint.parameter_names.len()` against `type_arguments.len()`. Any count mismatch emits `BindingError::GenericArityMismatch` (`E0216`). Next, the monomorphizer iterates over each `(generic_param, concrete_type)` pair and checks every bound annotation on the type parameter. Each bound annotation is resolved in the blueprint's defining `source_id` via `resolve_type_annotation`, and the concrete argument must either equal the bound type or satisfy `concrete_type.is_assignable_to(&bound_type, ...)`—where interface satisfaction is verified by inspecting `layout.itable_methods.contains_key(target_name)` for the concrete class layout. Any unsatisfied bound (excluding `Type::Error` recovery placeholders) appends `BindingError::GenericTypeConstraintViolation` (`E0297`), and all collected constraint errors are returned together before any AST cloning occurs.

> [!WARNING]
> Recursive generic types whose instantiation chain exceeds `64` nested levels fail compilation with `E0318` (`GenericInstantiationDepthExceeded`). Arity mismatches emit `E0216`, and unsatisfied interface or class bounds emit `E0297`.

## AST Substitution & Concrete Layout Synthesis

Once arity and bounds pass, the monomorphizer constructs a substitution map from each parameter name to its concrete `Type`, clones `blueprint.class_ast`, clears `generic_params`, and strips `Modifier::Extern` from the synthesized class and its method and constructor members so the concrete specialization is emitted locally. During Pass 3b and emitter lowering, per-instantiation types are preserved in `monomorphized_node_types` (without overwriting shared `node_types` entries for other instantiations), generic type strings are substituted recursively (including nested generics and `[]` array suffixes), and unspecialized generic class templates and static generic methods are skipped during emission (while unspecialized generic instance methods on non-generic classes, such as `ConditionVariable::wait<T>`, are still indexed and emitted so their `vtable` slots never remain `u32::MAX`). A new `SymbolEntry` with `Type::Class` is inserted into `SymbolTable` and registered across all mangled key variants in `instantiated_classes`.

A fresh `vtable_id` is allocated from `next_vtable_id`, and `ClassLayout` is populated starting at byte offset `8` (reserving the leading 8 bytes for the runtime object header and vtable pointer). Each `ClassMember::Field` has its type annotation resolved through `resolve_type_annotation_with_subs`. Primitive fields occupy `PrimitiveKind::byte_size()` bytes, enums occupy `4` bytes, and all other types occupy `8` bytes, with `current_field_offset` advancing by `field_size.max(4)` to preserve 4-byte or 8-byte alignment. Weak fields are recorded in `weak_field_offsets`, GC-managed reference fields (`is_gc_managed_reference_type()`) are recorded in `reference_field_offsets`, and each offset is tagged in `field_types` (`1`–`11` for primitives, `5` for enums, `12` for references/tuples, and `0` for `Void`) so downstream emission and escape analysis have exact layout metadata.

---

## References

### Uses / Redirects To
- [Optimizer Index](README.md) — Positions monomorphization alongside pre-emission AST and post-emission bytecode passes.
- [Binder Errors](../../diagnostics/binder_errors.md) — Documents diagnostic codes `E0216`, `E0297`, and `E0318` emitted during specialization.
- [Optimization Presets](../../project_config/optimization_presets.md) — Explains how optimization presets interact with downstream passes on monomorphized ASTs.

### Used By / Referenced From
- [Optimizer Index](README.md) — Indexes `monomorphizer.rs` as the generic specialization stage.
- [Generic Declaration](../../../language/statements/declarations/generic.md) — Defines the `.slx` generic class and bound syntax consumed by `GenericBlueprintRegistry`.
