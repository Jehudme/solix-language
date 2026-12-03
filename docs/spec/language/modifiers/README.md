# Declaration & Member Modifiers Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-common/src/bytecode/manifest.rs`](../../../../../crates/solix-common/src/bytecode/manifest.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Index of all 14 declaration, member visibility, inheritance, storage, ownership, optimization, and FFI modifiers in Solix.

> [!WARNING]
> Destructors (`~ClassName()`) permit **zero modifiers** (`validate_modifiers(&[], "destructor")`), and at most one visibility modifier (`public`, `protected`, `private`, `internal`) may appear on any single declaration.

## Modifiers Matrix

| Modifier | Category | Permitted Targets |
| :--- | :--- | :--- |
| [`public`](public.md) | Access Visibility | Free functions, classes, interfaces, enums, fields, methods, constructors, operators |
| [`private`](private.md) | Access Visibility | Class fields, methods, constructors |
| [`protected`](protected.md) | Access Visibility | Class fields, methods, constructors |
| [`internal`](internal.md) | Access Visibility | Free functions, classes, interfaces, enums, fields, methods, constructors |
| [`static`](static.md) | Lifetime & Dispatch | Fields, methods |
| [`const`](const.md) | Immutability | Class fields, local variable declarations |
| [`virtual`](virtual.md) | Dynamic Dispatch | Instance methods |
| [`override`](override.md) | Dynamic Dispatch | Instance methods |
| [`abstract`](abstract.md) | Inheritance Contract | Classes, class methods (bodyless) |
| [`final`](final.md) | Inheritance Lock | Classes, instance methods |
| [`inline`](inline.md) | Optimizer Hint | Free functions, methods, constructors, operators |
| [`extern`](extern.md) | External Linkage | Top-level `extern import`, classes, interfaces, fields, methods, constructors |
| [`weak`](weak.md) | ARC Ownership | Class instance fields |
| [`native`](native.md) | FFI Bridge | Free functions, class methods (bodyless `;`) |

---

## References

### Uses / Redirects To
- [Modifier `public`](public.md) — Access Visibility
- [Modifier `private`](private.md) — Access Visibility
- [Modifier `protected`](protected.md) — Access Visibility
- [Modifier `internal`](internal.md) — Access Visibility
- [Modifier `static`](static.md) — Lifetime & Dispatch
- [Modifier `const`](const.md) — Immutability
- [Modifier `virtual`](virtual.md) — Dynamic Dispatch
- [Modifier `override`](override.md) — Dynamic Dispatch
- [Modifier `abstract`](abstract.md) — Inheritance Contract
- [Modifier `final`](final.md) — Inheritance Lock
- [Modifier `inline`](inline.md) — Optimizer Hint
- [Modifier `extern`](extern.md) — External Linkage
- [Modifier `weak`](weak.md) — ARC Ownership
- [Modifier `native`](native.md) — FFI Bridge
- [Declarations Index](../statements/declarations/README.md) — Declarations accepting modifiers.
- [Binder Visibility Audit](../../compilation/pipeline/binder/visibility_audit.md) — Compile-time visibility verification.

### Used By / Referenced From
- [Language Specs Index](../README.md) — Parent index.
- [Class Declaration](../statements/declarations/class.md) — Class modifiers.
- [Field Declaration](../statements/declarations/field.md) — Field modifiers.
- [Method Declaration](../statements/declarations/method.md) — Method modifiers.
- [Constructor Declaration](../statements/declarations/constructor.md) — Constructor modifiers.
