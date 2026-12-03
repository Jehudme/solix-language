# Assert Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Evaluates a `bool` predicate at runtime (`assert(cond)` or `assert(cond, message)`); traps with `RuntimeErrorCode::AssertionFailed` (`R0007`) if `false`.

## 1. Syntax (EBNF)

```ebnf
assert_stmt ::= "assert" "(" bool_expr [ "," string_expr ] ")" ";" ;
```

## 2. Example

```solix
assert(balance >= 0, "balance must stay non-negative");
```

---

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Sibling control-flow statements.
- [Runtime Traps](../../../runtime/errors/runtime_traps.md) — `R0007` assertion failure trap.

### Used By / Referenced From
- [Control Flow Index](README.md) — Parent control-flow group.
- [Statements Index](../README.md) — Top-level statement tree.
