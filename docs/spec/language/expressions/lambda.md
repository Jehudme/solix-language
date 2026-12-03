# Lambda & Closure Expression

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Anonymous inline callable `[captures](params) => expr_or_block` or `(params) => expr`; zero-capture lambdas encode as allocation-free `Value::FnPtr`.

## 1. Syntax (EBNF)

```ebnf
lambda_expr ::= [ "[" ident_list "]" ] "(" [ param_list ] ")" [ ":" type_annotation ] ( "=>" ( block | expr ) | block ) ;
```

## 2. Example

```solix
int32 factor = 2;
int32(*scale)(int32) = [factor](int32 input_val) => input_val * factor;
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
