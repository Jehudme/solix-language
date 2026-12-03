# Explicit Cast Expression

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Explicit compile-time/runtime checked type conversion `cast(expr, TargetType)` for scalar widening/narrowing or class downcasting (traps on invalid runtime downcast).

## 1. Syntax (EBNF)

```ebnf
cast_expr ::= "cast" "(" expression "," type_annotation ")" ;
```

## 2. Example

```solix
int32 whole = cast(3.9, int32);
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
