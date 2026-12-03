# Instanceof Expression

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Evaluates at runtime (`bool`) whether an object reference implements `TargetType` interface or inherits from `TargetType` class.

## 1. Syntax (EBNF)

```ebnf
instanceof_expr ::= relational_expr "instanceof" type_annotation ;
```

## 2. Example

```solix
bool is_str_err = caught_err instanceof FormatException;
```

---

## References

### Uses / Redirects To
- [Expressions Index](README.md) — Sibling expression forms.
- [Static Type System](../types.md) — Expression type checking rules.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Expression type verification.

### Used By / Referenced From
- [Expressions Index](README.md) — Parent expressions group.
- [Expression Statement](../statements/expression_statement.md) — Evaluated inside statement blocks.
