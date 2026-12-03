# Do-While Loop Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Post-condition loop executing `body` at least once before evaluating `bool_expr`.

## 1. Syntax (EBNF)

```ebnf
do_while_stmt ::= "do" statement "while" "(" bool_expr ")" ";" ;
```

## 2. Example

```solix
do {
    attempts++;
} while (attempts < 3);
```

---

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Sibling control-flow statements.
- [While Statement](while.md) — Pre-condition counterpart.

### Used By / Referenced From
- [Control Flow Index](README.md) — Parent control-flow group.
- [Statements Index](../README.md) — Top-level statement tree.
