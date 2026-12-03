# Package Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Declares the owning package namespace for every symbol in the file. Library and root packages are validated against `manifest.yaml` root package ownership (`E0321`, `E0326`).

> [!NOTE]
> Permitted Context: **Top of compilation unit (`package path.to.pkg;`)**

## 1. Syntax (EBNF)

```ebnf
package_stmt ::= "package" ident { ("." | "::") ident } ";" ;
```

## 2. Example

```solix
package my_app.core;
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Parent declarations group.
- [Static Type System](../../types.md) — Type annotations in declarations.
- [Manifest Schema](../../../compilation/project_config/manifest_schema.md) — Package name ownership rules.
- [Import Declaration](import.md) — Consuming package namespaces.
- [Binder Symbol Discovery](../../../compilation/pipeline/binder/symbol_discovery.md) — Registers module symbol paths.

### Used By / Referenced From
- [Declarations Index](README.md) — Parent declarations group.
- [Statements Index](../README.md) — Top-level statement hierarchy.
