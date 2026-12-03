# Default Value Expression

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Produces the canonical zero/null default value for any type annotation (`default(int32)` -> `0`, `default(string)` -> `null`).

## 1. Syntax (EBNF)

```ebnf
default_expr ::= "default" "(" type_annotation ")" ;
```

## 2. Example

```solix
int32 initial_val = default(int32);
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
