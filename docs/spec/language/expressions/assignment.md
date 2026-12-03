# Assignment Expressions

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Right-associative value store to mutable local/field/array targets (`=`, `+=`, `-=`, `*=`, `/=`, `%=`); rejected on `const` targets.

## 1. Syntax (EBNF)

```ebnf
assign_expr ::= lvalue ( "=" | "+=" | "-=" | "*=" | "/=" | "%=" ) expression ;
```

## 2. Example

```solix
counter += step_size;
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
