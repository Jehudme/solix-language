# Pass 2: Inheritance & Type Hierarchy Verification

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs) |
| **Last Verified** | `2026-12-07` |

## Summary

Pass 2 (`execute_pass2_type_hierarchy`) resolves the inheritance and interface conformance graph across all declarations registered in Pass 1, validates member modifiers and signatures, and constructs runtime memory layouts and dispatch tables. Executing this pass globally before any method body is type-checked ensures that superclass fields, virtual method slots, and interface contracts are completely known before expressions are analyzed.

Because Solix enforces single-inheritance classes with multiple-interface implementation, Pass 2 must verify that `extends` targets are non-`final` classes (`E0205`, `E0235`), `implements` targets are interfaces (`E0237`), and neither hierarchy contains cycles (`E0204`, `E0323`). Once the graph is proven acyclic, Pass 2 performs a topological traversal over classes so every derived class inherits its parent's exact field byte offsets and `vtable` slot indices before appending its own members.

> [!NOTE]
> The exact `ClassLayout` struct fields, 8-byte header offset rule, ARC reference tracking, and `vtable`/`itable` slot mechanics populated during Pass 2 are specified in [Class Layout](layout.md).

## Phase Ordering Within Pass 2

Pass 2 executes in deterministic sub-stages across `source_asts`. In the first sub-stage, it iterates over all top-level `Interface`, `Method` (free functions), `Field` (global variables), `Enum`, and `Class` declarations. For interfaces, it validates that `native` (`E0278`) and `abstract` (`E0274`) are not applied to the interface itself, checks that all `super_interfaces` resolve to `Type::Interface` (`E0237`), assigns sequential `vtable_id` values and `ClassLayout::method_slots` indices to interface methods, and validates parameter and return types (`E0254` for `void` parameters, `E0255` for unknown types, `E0275` for invalid interface method modifiers). For free functions, global fields, and enums, Pass 2 validates modifiers, resolves types (updating each `SymbolEntry::symbol_type` in `SymbolTable` so imported class/enum types on top-level fields and free functions are resolved before Pass 3), and evaluates integer constant initializers for enum variants (`E0246`, `E0245`).

For each `Class` declaration, the first sub-stage resolves `super_class` if present. If `super_class` resolves to a `Type::Class` marked `Modifier::Final`, Pass 2 emits `BindingError::CannotInheritFromFinalClass` (`E0235`); if it resolves to an interface, enum, or non-class type, it emits `BindingError::InvalidBaseClass` (`E0205`); if unresolved, it emits `UndefinedSymbol` (`E0201`). Valid class-to-superclass edges are recorded in `class_inheritance_edges`.

## Cycle Detection and Topological Layout Traversal

In the second sub-stage, Pass 2 walks `class_inheritance_edges` to detect cyclic class inheritance. If a class transitively reaches itself or a previously visited node in the chain, Pass 2 emits `BindingError::CyclicInheritance` (`E0204`) and removes the cyclic edge so layout generation can proceed without infinite recursion. A parallel breadth-first traversal over `interface_by_name` checks `super_interfaces` chains and emits `BindingError::CyclicInterfaceInheritance` (`E0323`) when an interface transitively extends itself.

> [!IMPORTANT]
> Superclass layouts must always be computed before subclass layouts. Pass 2 orders all classes topologically from base to derived so every subclass clones its parent's `field_offsets`, `reference_field_offsets`, `weak_field_offsets`, `vtable_methods`, `method_slots`, `itable_methods`, and `field_types`, starting its own `current_field_offset` at `super_layout.instance_size_bytes`.

## Method Override, Abstract, and Interface Conformance Rules

While populating each class's members in topological order (using precomputed inheritance depths per class), Pass 2 enforces Solix's virtual dispatch and override invariants. A method declared `abstract` inside a non-`abstract` class triggers `BindingError::AbstractMethodInNonAbstractClass` (`E0264`). When a method carries `Modifier::Override`, Pass 2 searches ancestor classes via `find_base_method`: if no ancestor defines that method, it emits `BindingError::OverrideWithoutBaseMethod` (`E0282`). If the base method is `final`, it emits `BindingError::FinalMethodOverridden` (`E0267`). If the base method is neither `virtual`, `abstract`, nor an implementation of an interface method on the base class, it emits `BindingError::OverrideNonVirtualMethod` (`E0283`). Parameter and return signatures are compared with `types_match_unwrapping_aliases`; any mismatch emits `BindingError::MethodOverrideMismatch` (`E0207`). Conversely, omitting `override` on a non-static, non-private method that matches a `virtual` base method also emits `E0207`.

After processing class methods, constructors, destructors, operators, and nested types (resolved under package-qualified `{fqn}::{nested_name}` first, with explicit enum `slot_index` checked via `u32::try_from`), Pass 2 validates every interface listed in the class's `implements` clause (including transitive `super_interfaces`). For each required interface method, Pass 2 looks up the matching slot in `class_layout.method_slots` and records the concrete method `SymbolId` in `class_layout.itable_methods` under both the qualified and simple interface names; 0-method marker interfaces leave `itable_methods` empty rather than copying the class vtable. If a concrete (non-`abstract`) class lacks an implementation for any interface method, Pass 2 emits `BindingError::UnimplementedInterfaceMethod` (`E0206`), and if it inherits an unimplemented `abstract` method in `vtable_methods`, Pass 2 emits `BindingError::NonAbstractClassMissingAbstractImpl` (`E0265`).

---

## References

### Uses / Redirects To
- [Binder Index](README.md) — Parent overview of the semantic binder pipeline.
- [Symbol Discovery](symbol_discovery.md) — Produces the `SymbolTable` entries consumed by Pass 2.
- [Type Resolver](type_resolver.md) — Lowers superclass, interface, field, and method `TypeAnnotation`s during Pass 2.
- [Class Layout](layout.md) — Specifies the `ClassLayout` struct and byte-offset/vtable invariants populated by Pass 2.
- [Binder Errors](../../diagnostics/binder_errors.md) — Documents all `E0204`, `E0205`, `E0206`, `E0207`, `E0235`, `E0237`, `E0264`, `E0267`, `E0282`, `E0283`, and `E0323` diagnostics.

### Used By / Referenced From
- [Binder Index](README.md) — Invokes `execute_pass2_type_hierarchy` as the second semantic pass inside `bind_context`.
- [Type Checking](type_checking.md) — Queries Pass 2 `layouts`, `vtable_methods`, and `parent_symbol` links during expression and call checking.
