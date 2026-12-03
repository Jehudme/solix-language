# Function & Method Call Expression

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Invokes free functions, instance methods, static methods, generic calls (`fn<Type>(args)`), closures, or function pointers.

## 1. Syntax (EBNF)

```ebnf
call_expr ::= postfix_expr [ "<" type_list ">" ] "(" [ arg_list ] ")" ;
```

## 2. Example

```solix
Console::println("hello");
list.add<int32>(42);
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
