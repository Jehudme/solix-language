# Declaration & Member Modifiers Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs), [`crates/solix-compilation/src/phases/binder/binder.rs`](../../../../crates/solix-compilation/src/phases/binder/binder.rs), [`crates/solix-common/src/bytecode/manifest.rs`](../../../../crates/solix-common/src/bytecode/manifest.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

Solix governs encapsulation, storage duration, immutability, polymorphic dispatch, optimizer inlining, ARC reference ownership, and foreign function linkage through a unified set of `14` reserved declaration and member modifier keywords. Modifiers appear in any order immediately preceding a declaration and obey two universal structural invariants: no modifier may be duplicated on the same declaration (`E0172`), and at most one access visibility modifier from `{public, protected, private, internal}` may appear on any declaration (`E0173`).

This uniform prefix model separates syntactic parsing from target-specific and pairwise semantic validation cleanly. Each declaration kind enforces an exact allowlist of permitted modifiers (emitting `E0196`–`E0200`, `E0174`, `E0175`, `E0130`, `E0185`, or `E0275`–`E0281` on invalid placement), while semantic hierarchy checking rejects contradictory pairwise combinations (`E0274`) and invalid ownership constraints such as `weak` on non-reference fields (`E0229`).

> [!IMPORTANT]
> Destructors (`~ClassName()`) permit **zero modifiers** (`E0130` `InvalidDestructorModifier` on any modifier), and module directives (`package`, `import`, `alias`) reject all modifiers (`E0185`) except the single `extern` prefix on [`extern import`](../statements/declarations/extern_import.md).

> [!NOTE]
> **Compiler & Runtime Lowering:** Modifier allowlist enforcement and cross-package visibility auditing are detailed in the [Parser Pipeline Stage](../../compilation/pipeline/parser.md), [Binder Type Hierarchy](../../compilation/pipeline/binder/type_hierarchy.md), and [Visibility Audit](../../compilation/pipeline/binder/visibility_audit.md). Static storage initialization, vtable dispatch, ARC weak-field nullification, AST inlining, and FFI dispatch are specified in [Static Layout](../../compilation/pipeline/emitter/static_layout.md), [Objects & VTables](../../runtime/execution/objects_and_vtables.md), [ARC Memory Management](../../runtime/memory/arc.md), and [Native Registry](../../runtime/execution/native_registry.md). For `manifest.yaml` dependency re-export visibility, see [Dependency Transitive Visibility](../../compilation/project_config/visibility_rules.md).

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

## Pairwise Modifier Compatibility & Conflict Matrix

The table below catalogs every universal modifier invariant, target-placement rejection, and forbidden pairwise combination enforced by the compiler:

| Combination / Placement | Allowed? | Diagnostic Code | Rule & Rationale |
| :--- | :--- | :--- | :--- |
| Duplicate modifier (e.g., `public public`, `static static`) | Forbidden | `E0172` | Every modifier keyword may appear at most once per declaration (`DuplicateModifierOnDeclaration`). |
| Any two visibility modifiers (`public` / `protected` / `private` / `internal`) | Forbidden | `E0173` / `E0273` | A declaration has exactly one access visibility level (`ConflictingVisibilityModifiers`). |
| `private` + `virtual` or `private` + `override` | Forbidden | `E0274` | Private methods are invisible to subclasses and cannot participate in virtual dispatch (`ConflictingModifierCombination`). |
| `private` + `abstract` | Forbidden | `E0274` | Abstract methods must be visible to subclasses so they can be overridden. |
| `static` + `virtual`, `static` + `override`, or `static` + `abstract` | Forbidden | `E0274` | Static methods bind to the class type, not an instance receiver, so they cannot dispatch dynamically. |
| `abstract` + `virtual`, `abstract` + `inline`, `abstract` + `native`, or `abstract` + `extern` | Forbidden | `E0274` | Abstract methods are already implicitly polymorphic and bodyless (`abstract` on `interface` also emits `E0274`). |
| `native` + `abstract`, `virtual`, `override`, `inline`, `extern`, or generic `<T>` | Forbidden | `E0274` | Native FFI methods bind directly to a monomorphic C-ABI host symbol without virtual dispatch or inlining. |
| `final` + `abstract` (class or method) | Contradictory (Avoid) | `E0217` + `E0235` / `E0265` + `E0267` | Not blocked by `E0274` directly, but renders a class both un-instantiable (`E0217`) and un-extensible (`E0235`), and an abstract method un-overridable (`E0267`) yet required (`E0265`). |
| `final` + `override` (method) | **Allowed** | — | Implements an inherited `virtual`/`abstract` slot while sealing it against deeper overrides (`E0267`). |
| `weak` + non-reference field (scalar primitive or `enum`) | Forbidden | `E0229` | Weak references track ARC heap targets only (`InvalidWeakModifier`). |
| `static` on free function | Forbidden | `E0174` | Package-level functions are already static (`StaticOnFreeFunction`). |
| Visibility modifier on standalone top-level field | Forbidden | `E0175` | Standalone top-level fields do not accept visibility qualifiers (`StandaloneFieldWithAccessModifier`). |
| Disallowed modifier on `class` / `interface` / `enum` / free function / `operator` | Forbidden | `E0196` / `E0197` / `E0198` / `E0199` / `E0200` | Enforces each declaration kind's exact parser modifier allowlist (`Invalid*Modifier`). |
| Any modifier on destructor (`~ClassName()`) or module statement | Forbidden | `E0130` / `E0185` | Destructors accept zero modifiers; module directives accept only `extern` on `extern import`. |
| Non-`const` modifier on local variable | Forbidden | `E0117` | Local variables permit only `const` (`ModifierOnLocalVariable`). |

---

## References

### Uses / Redirects To
- [Modifier `public`](public.md) — Specifies unrestricted cross-package access visibility and public API export semantics.
- [Modifier `private`](private.md) — Specifies declaring-class-only encapsulation and member access enforcement (`E0208`).
- [Modifier `protected`](protected.md) — Specifies declaring-class and `extends`-subclass member accessibility (`E0209`).
- [Modifier `internal`](internal.md) — Specifies package-scoped accessibility hidden from external library consumers.
- [Modifier `static`](static.md) — Specifies class-namespace binding, `::` scope resolution, static storage, and initialization ordering.
- [Modifier `const`](const.md) — Specifies compile-time constant expression validation (`E0287`) and immutable binding enforcement (`E0210`).
- [Modifier `virtual`](virtual.md) — Specifies polymorphic dispatch and subclass overridability in class hierarchies.
- [Modifier `override`](override.md) — Specifies checked subclass reimplementation of `virtual`, `abstract`, or interface-declared methods.
- [Modifier `abstract`](abstract.md) — Specifies non-instantiable base classes and bodyless polymorphic method contracts.
- [Modifier `final`](final.md) — Specifies non-extensible classes and non-overridable instance methods.
- [Modifier `inline`](inline.md) — Specifies function, method, constructor, and operator inlining hints.
- [Modifier `extern`](extern.md) — Specifies bodiless external declarations and `extern import` statements.
- [Modifier `weak`](weak.md) — Specifies non-owning ARC weak reference fields that break strong reference cycles.
- [Modifier `native`](native.md) — Specifies FFI-backed bodiless function and method bindings.
- [Declarations Index](../statements/declarations/README.md) — Catalogs all fourteen module, type, member, and local declaration forms that accept modifiers.
- [Binder Visibility Audit](../../compilation/pipeline/binder/visibility_audit.md) — Details compile-time member visibility checks and public-API private-dependency leak detection.

### Used By / Referenced From
- [Language Specs Index](../README.md) — Lists modifiers as one of the six primary normative subsections of the Solix language specification.
- [Language Architecture](../../../architecture/language.md) — Integrates the fourteen modifiers into the end-to-end Solix language design treatise.
- [Class Declaration](../statements/declarations/class.md) — Delegates class-level modifier rules (`public`, `internal`, `abstract`, `final`, `extern`) to this category.
- [Field Declaration](../statements/declarations/field.md) — Delegates class and top-level field qualifier semantics (`public`, `protected`, `private`, `internal`, `static`, `const`, `weak`, `extern`) to this category.
- [Method & Function Declaration](../statements/declarations/method.md) — Delegates method and free-function visibility, dispatch, and linkage modifier rules to this category.
- [Constructor Declaration](../statements/declarations/constructor.md) — Delegates constructor visibility, `inline`, and `extern` rules to this category.
