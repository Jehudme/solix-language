# Type Alias Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Defines a compile-time synonym (optionally generic) for an existing concrete or parameterized type; aliases are resolved transparently during binding and exported via `api_export`.

> [!NOTE]
> Permitted Context: **Top-level compilation unit (`alias Name = Type;`)**

## 1. Syntax (EBNF)

```ebnf
alias_decl ::= "alias" qualified_ident [ "<" ident_list ">" ] "=" type_annotation ";" ;
```

## 2. Example

```solix
alias IntList = solix::collections::List<int32>;
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Parent declarations group.
- [Static Type System](../../types.md) — Type annotations in declarations.
- [Static Type System](../../types.md) — Target type annotations.
- [API Export](../../../compilation/pipeline/emitter/api_export.md) — Preserves public aliases in `.slxast`.

### Used By / Referenced From
- [Declarations Index](README.md) — Parent declarations group.
- [Statements Index](../README.md) — Top-level statement hierarchy.
