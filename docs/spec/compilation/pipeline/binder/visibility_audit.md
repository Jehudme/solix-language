# Visibility & Package Leak Audit

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/binder/binder.rs`](../../../../../crates/solix-compilation/src/phases/binder/binder.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The Visibility & Package Leak Audit enforces two complementary encapsulation boundaries across Solix programs: intra-compilation member access control during [Type Checking](type_checking.md) (Pass 3), and cross-package API boundary auditing for `TargetKind::Library` builds inside [`bind_context`](../../../../../crates/solix-compilation/src/phases/binder/binder.rs). Together, these checks guarantee that `private` and `protected` class members cannot be accessed outside their permitted scopes (`E0208`, `E0209`) and that compiled libraries never expose types from `private` dependencies in their public ABI (`E0328`).

Without a library leak audit, a package could import a `private` dependency (one whose manifest entry has `is_public_reexport == false`) and return or accept one of that dependency's classes in a `public` method signature. Downstream consumers of the library would then encounter unresolvable or inaccessible types at their own compile time. By rejecting private dependency type leaks during library compilation, Solix preserves clean package encapsulation across `.slxp` distribution boundaries.

> [!NOTE]
> Language-level modifier syntax and semantics for `public`, `protected`, `private`, and `internal` are defined in [Modifiers Index](../../../language/modifiers/README.md). This specification documents how the binder enforces those rules at compile time.

## Member Access Control (`E0208`, `E0209`)

During Pass 3 (`TypeCheckingVisitor`), every resolved member access on a class or enum inspects the target `SymbolEntry`'s visibility modifiers. When `child_entry.is_private()` is true, `TypeCheckingVisitor` verifies that `self.current_class == Some(current_class_id)`—meaning the access originates inside the exact declaring class. Any access from outside that class (including subclasses) emits `BindingError::PrivateAccessViolation` (`E0208`).

When `child_entry.is_protected()` is true, `TypeCheckingVisitor` checks `self.is_subclass_or_same(curr, current_class_id)` for `self.current_class == Some(curr)`. If the access occurs outside a class or in an unrelated class that does not inherit from `current_class_id`, Pass 3 emits `BindingError::ProtectedAccessViolation` (`E0209`).

## `TargetKind::Library` Private Dependency Leak Audit (`E0328`)

Immediately after Pass 3 and static field cycle validation complete in `bind_context`, the driver invokes `validate_library_public_api_visibility`. This audit returns early unless `context.options.target_kind == solix_common::TargetKind::Library` and `context.visible_packages` contains at least one entry with `!entry.is_public_reexport`. It collects all such non-reexported packages into `private_packages`, normalizing `.` to `::` while retaining the display package name for diagnostics.

> [!IMPORTANT]
> The leak audit inspects only local (non-external) source files (`!context.is_external_source(source_id)`), checking every surface where a type can cross the library's public boundary.

Specifically, `validate_library_public_api_visibility` traverses:
1. Top-level `alias` target types (`program_ast.aliases`).
2. `public` top-level functions (`Declaration::Method`)—checking generic parameter bounds, return types, and parameter types.
3. `public` or `const` top-level fields (`Declaration::Field`).
4. `public` interfaces (`Declaration::Interface`)—checking `super_interfaces` and all interface method signatures.
5. `public` classes (`Declaration::Class`, including nested `public` classes and interfaces via `inspect_class_for_private_leak`)—checking generic parameter bounds, `super_class`, `interfaces`, and every `public` or `protected` field, method, constructor parameter, and operator overload.

For each `TypeAnnotation` encountered in those positions, `inspect_type_annotation_for_private_leak` recurses into `Generic` bases and arguments, `Array` elements, `Tuple` elements, and `FunctionPointer` signatures. At each `TypeAnnotation::Named`, it resolves the symbol in `symbol_table`, looks up `sym_entry.source_id` in `context.external_source_packages`, and checks whether `owner_pkg` matches or is a sub-namespace (`starts_with("{priv_norm}::")`) of any entry in `private_packages`. When a match is found, it emits `BindingError::PrivateDependencyTypeLeak` (`E0328`) naming `member_name`, `referenced_package`, and `type_name`.

---

## References

### Uses / Redirects To
- [Binder Index](README.md) — Parent overview of the semantic binder subsystem.
- [Type Checking](type_checking.md) — Enforces `E0208` and `E0209` member access checks during Pass 3 traversal.
- [Modifiers Index](../../../language/modifiers/README.md) — Defines `public`, `protected`, `private`, and `internal` visibility modifiers.
- [Binder Errors](../../diagnostics/binder_errors.md) — Documents `E0208`, `E0209`, `E0327`, and `E0328` diagnostics.

### Used By / Referenced From
- [Binder Index](README.md) — Executes `validate_library_public_api_visibility` inside `bind_context` after Pass 3.
