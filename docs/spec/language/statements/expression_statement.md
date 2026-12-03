# Expression Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/mod.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/mod.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Executes any expression followed by a semicolon (`;`), discarding its result while preserving side effects.

> [!WARNING]
> Top-level bare expression statements outside functions/methods are forbidden; side-effect-free standalone expressions inside blocks are rejected with `E0324`.

## 1. Grammar & Semantics

```ebnf
expression_stmt ::= expression ";" ;
```

* Evaluated inside method, constructor, destructor, operator, or lambda blocks. Common forms are assignments (`total += 1;`), calls (`Console::println("ok");`), and prefix/postfix updates (`index++;`).

## 2. Example

```solix
int32 total_items = 0;
total_items += 1;
```

---

## References

### Uses / Redirects To
- [Call Expression](../expressions/call.md) — Method/function invocation statements.
- [Assignment Expression](../expressions/assignment.md) — Variable/field assignment statements.
- [Unary Expression](../expressions/unary.md) — Increment/decrement side effects.
- [Binder Errors](../../compilation/diagnostics/binder_errors.md) — `E0324` useless expression statement.

### Used By / Referenced From
- [Statements Index](README.md) — Parent group.
- [Block Statement](control_flow/block.md) — Statement container.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Type & side-effect validation.
