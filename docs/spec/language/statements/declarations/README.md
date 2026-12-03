# Declarations Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Index of all 14 module, type, member, operator, generic, and local variable declarations in Solix.

## Declaration Forms

| Declaration | Valid Context |
| :--- | :--- |
| [Package Declaration](package.md) | Top of compilation unit (`package path.to.pkg;`) |
| [Import Declaration](import.md) | Top of compilation unit after `package` |
| [Extern Import Declaration](extern_import.md) | Top of compilation unit (`extern import ...;`) |
| [Type Alias Declaration](alias.md) | Top-level compilation unit (`alias Name = Type;`) |
| [Class Declaration](class.md) | Top-level compilation unit (`public`, `internal`, `abstract`, `final`, `extern`) |
| [Interface Declaration](interface.md) | Top-level compilation unit (`public`, `internal`, `extern`) |
| [Enum Declaration](enum.md) | Top-level compilation unit (`public`, `internal`) |
| [Field Declaration](field.md) | Inside `class` body (`public`, `protected`, `private`, `internal`, `static`, `const`, `weak`, `extern`) |
| [Method & Function Declaration](method.md) | Top-level free functions or inside `class` / `interface` |
| [Local Variable Declaration](variable.md) | Inside any statement block (`[const] Type name [= expr];`) |
| [Constructor Declaration](constructor.md) | Inside `class` body (`public`, `protected`, `private`, `internal`, `inline`, `extern`) |
| [Destructor Declaration](destructor.md) | Inside `class` body (`~ClassName() { ... }`, zero modifiers allowed) |
| [Operator Overload Declaration](operator.md) | Inside `class` body (`public`, `inline`) |
| [Generic Type & Method Parameters](generic.md) | `<TypeParam1, TypeParam2>` on `class`, `interface`, `alias`, `method` |

---

## References

### Uses / Redirects To
- [Package Declaration](package.md) — Top of compilation unit (`package path.to.pkg;`)
- [Import Declaration](import.md) — Top of compilation unit after `package`
- [Extern Import Declaration](extern_import.md) — Top of compilation unit (`extern import ...;`)
- [Type Alias Declaration](alias.md) — Top-level compilation unit (`alias Name = Type;`)
- [Class Declaration](class.md) — Top-level compilation unit (`public`, `internal`, `abstract`, `final`, `extern`)
- [Interface Declaration](interface.md) — Top-level compilation unit (`public`, `internal`, `extern`)
- [Enum Declaration](enum.md) — Top-level compilation unit (`public`, `internal`)
- [Field Declaration](field.md) — Inside `class` body (`public`, `protected`, `private`, `internal`, `static`, `const`, `weak`, `extern`)
- [Method & Function Declaration](method.md) — Top-level free functions or inside `class` / `interface`
- [Local Variable Declaration](variable.md) — Inside any statement block (`[const] Type name [= expr];`)
- [Constructor Declaration](constructor.md) — Inside `class` body (`public`, `protected`, `private`, `internal`, `inline`, `extern`)
- [Destructor Declaration](destructor.md) — Inside `class` body (`~ClassName() { ... }`, zero modifiers allowed)
- [Operator Overload Declaration](operator.md) — Inside `class` body (`public`, `inline`)
- [Generic Type & Method Parameters](generic.md) — `<TypeParam1, TypeParam2>` on `class`, `interface`, `alias`, `method`

### Used By / Referenced From
- [Statements Index](../README.md) — Parent statements group.
- [Modifiers Index](../../modifiers/README.md) — Qualifiers applied to declarations.
