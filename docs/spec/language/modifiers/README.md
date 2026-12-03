# Declaration & Member Modifiers Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs), [`crates/solix-compilation/src/phases/binder/binder.rs`](../../../../crates/solix-compilation/src/phases/binder/binder.rs), [`crates/solix-common/src/bytecode/manifest.rs`](../../../../crates/solix-common/src/bytecode/manifest.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Solix governs encapsulation, storage duration, mutability, virtual dispatch, optimizer inlining, automatic reference counting ownership, and foreign function linkage through a unified set of fourteen declaration and member modifier keywords. Rather than scattering ad-hoc attribute syntax across different declaration kinds, the [lexical grammar](../lexical.md) reserves all fourteen modifier keywords globally and allows the [parser pipeline](../../compilation/pipeline/parser.md) to greedily collect a prefix modifier sequence before dispatching on the concrete declaration construct—whether a top-level type, package function, class field, constructor, method, operator overload, or local constant binding.

This uniform prefix model separates syntactic parsing from target-specific validation cleanly. During parsing, `validate_modifiers` enforces two universal structural invariants across every declaration: no modifier keyword may be duplicated on a single declaration (`E0172`), and at most one access visibility qualifier from `{public, protected, private, internal}` may appear on any item (`E0173`). Target-specific allowlists then filter invalid combinations immediately during parsing—such as rejecting `static` on free functions (`E0174`), any modifier on destructors (`E0130`), or access modifiers on standalone top-level fields (`E0175`)—while cross-modifier semantic interactions and inheritance rules are verified during [symbol discovery](../../compilation/pipeline/binder/symbol_discovery.md), [type hierarchy construction](../../compilation/pipeline/binder/type_hierarchy.md), and [type checking](../../compilation/pipeline/binder/type_checking.md).

> [!IMPORTANT]
> Destructors (`~ClassName()`) permit **zero modifiers** (`validate_modifiers(&[], "destructor")`), rejecting any modifier keyword at parse time with `E0130` (`InvalidDestructorModifier`), and module directives (`package`, `import`, `alias`) reject all modifiers (`E0185`) except the single `extern` prefix on [`extern import`](../statements/declarations/extern_import.md).

As declarations progress from the semantic binder to bytecode emission and runtime execution, each modifier family lowers into a distinct execution contract. Visibility qualifiers control both compile-time member access checks (`E0208`, `E0209`), library dependency-leak auditing (`E0328`), and whether symbols appear in exported `.slxb` API headers and `ExportManifest` tables as `DeclarationModifier` entries. Storage and immutability qualifiers (`static`, `const`) determine whether bindings occupy per-program `VirtualHeap` static partition slots initialized in `@init` via `SetStatic` or remain immutable compile-time checked bindings (`E0210`, `E0287`). Dispatch, ownership, and linkage qualifiers (`virtual`, `override`, `abstract`, `final`, `weak`, `inline`, `native`, `extern`) drive VTable slot layout, ARC strong-versus-weak reference fields, AST inlining, and native FFI dispatch.

> [!NOTE]
> For package-level dependency re-export rules in `manifest.yaml` (distinct from Solix source declaration modifiers), consult [Dependency Transitive Visibility](../../compilation/project_config/visibility_rules.md) and the [Visibility & Package Leak Audit](../../compilation/pipeline/binder/visibility_audit.md).

## Modifiers Matrix

| Modifier | Category | Permitted Targets |
| :--- | :--- | :--- |
| [`public`](public.md) | Access Visibility | Free functions, classes, interfaces, enums, fields, methods, constructors, operators |
| [`private`](private.md) | Access Visibility | Class fields, methods, constructors |
| [`protected`](protected.md) | Access Visibility | Class fields, methods, constructors |
| [`internal`](internal.md) | Access Visibility | Free functions, classes, interfaces, enums, fields, methods, constructors |
| [`static`](static.md) | Lifetime & Dispatch | Fields (class and top-level), class methods |
| [`const`](const.md) | Immutability | Fields (class and top-level), local variable declarations |
| [`virtual`](virtual.md) | Dynamic Dispatch | Instance class methods |
| [`override`](override.md) | Dynamic Dispatch | Instance class methods |
| [`abstract`](abstract.md) | Inheritance Contract | Classes, bodyless instance class methods |
| [`final`](final.md) | Inheritance Lock | Classes, instance class methods |
| [`inline`](inline.md) | Optimizer Hint | Free functions, class methods, constructors, operators |
| [`extern`](extern.md) | External Linkage | Top-level `extern import`, classes, interfaces, fields, methods, constructors |
| [`weak`](weak.md) | ARC Ownership | Class instance fields of reference type |
| [`native`](native.md) | FFI Bridge | Free functions, bodyless class methods (`;`) |

---

## References

### Uses / Redirects To
- [Modifier `public`](public.md) — Specifies unrestricted cross-package access visibility and public `.slxb` API export semantics.
- [Modifier `private`](private.md) — Specifies declaring-class-only encapsulation, member access enforcement (`E0208`), and header omission.
- [Modifier `protected`](protected.md) — Specifies declaring-class and `extends`-subclass member accessibility (`E0209`) and inheritance exposure.
- [Modifier `internal`](internal.md) — Specifies package-scoped accessibility and suppression from external library `ExportManifest` headers.
- [Modifier `static`](static.md) — Specifies class-namespace binding, `::` scope resolution, static partition storage, and `@init` ordering.
- [Modifier `const`](const.md) — Specifies compile-time constant expression validation (`E0287`) and immutable binding enforcement (`E0210`).
- [Modifier `virtual`](virtual.md) — Specifies polymorphic VTable slot allocation and dynamic method dispatch in class hierarchies.
- [Modifier `override`](override.md) — Specifies checked subclass reimplementation of `virtual`, `abstract`, or interface-declared methods.
- [Modifier `abstract`](abstract.md) — Specifies non-instantiable base classes and bodyless polymorphic method contracts.
- [Modifier `final`](final.md) — Specifies non-extensible classes and non-overridable instance methods.
- [Modifier `inline`](inline.md) — Specifies AST-level function, method, constructor, and operator inlining hints and body export rules.
- [Modifier `extern`](extern.md) — Specifies bodiless external declarations, `extern import` statements, and dynamic symbol mangling.
- [Modifier `weak`](weak.md) — Specifies non-owning ARC weak reference fields that break strong reference cycles.
- [Modifier `native`](native.md) — Specifies FFI-backed bodiless function and method bindings resolved through the VM native registry.
- [Declarations Index](../statements/declarations/README.md) — Catalogs all fourteen module, type, member, and local declaration forms that accept modifiers.
- [Binder Visibility Audit](../../compilation/pipeline/binder/visibility_audit.md) — Details compile-time member visibility checks and public-API private-dependency leak detection.

### Used By / Referenced From
- [Language Specs Index](../README.md) — Lists modifiers as one of the six primary normative subsections of the Solix language specification.
- [Language Architecture](../../../architecture/language.md) — Integrates the fourteen modifiers into the end-to-end Solix language design treatise.
- [Class Declaration](../statements/declarations/class.md) — Delegates class-level modifier rules (`public`, `internal`, `abstract`, `final`, `extern`) to this category.
- [Field Declaration](../statements/declarations/field.md) — Delegates class and top-level field qualifier semantics (`public`, `protected`, `private`, `internal`, `static`, `const`, `weak`, `extern`) to this category.
- [Method & Function Declaration](../statements/declarations/method.md) — Delegates method and free-function visibility, dispatch, and linkage modifier rules to this category.
- [Constructor Declaration](../statements/declarations/constructor.md) — Delegates constructor visibility, `inline`, and `extern` rules to this category.
