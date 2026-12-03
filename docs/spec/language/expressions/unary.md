# Unary Expressions

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Prefix logical/bitwise/numeric negation (`!`, `-`, `+`, `~`, `++`, `--`) and postfix `++` / `--`.

## 1. Syntax (EBNF)

```ebnf
unary_expr ::= ( "!" | "-" | "+" | "~" | "++" | "--" ) unary_expr | postfix_expr ( "++" | "--" ) ;
```

## 2. Example

```solix
int32 flipped = ~mask;
bool inverted = !is_empty;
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
