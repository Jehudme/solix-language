# While Loop Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Pre-condition loop executing `body` repeatedly while `bool_expr` evaluates `true`.

## 1. Syntax (EBNF)

```ebnf
while_stmt ::= "while" "(" bool_expr ")" statement ;
```

## 2. Example

```solix
while (running) {
    tick();
}
```

---

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Sibling control-flow statements.
- [Break Statement](break.md) — Exit loop.
- [Continue Statement](continue.md) — Re-evaluate condition.

### Used By / Referenced From
- [Control Flow Index](README.md) — Parent control-flow group.
- [Statements Index](../README.md) — Top-level statement tree.
