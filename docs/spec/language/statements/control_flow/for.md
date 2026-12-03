# For Loop Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Counter/condition loop `(init; cond; update) body`; unit-stride integer loops enable fast `ForLoopI32` superinstruction optimization.

## 1. Syntax (EBNF)

```ebnf
for_stmt ::= "for" "(" [ init_stmt ] ";" [ bool_expr ] ";" [ update_expr ] ")" statement ;
```

## 2. Example

```solix
for (int32 idx = 0; idx < 10; idx++) {
    sum += idx;
}
```

---

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Sibling control-flow statements.
- [Break Statement](break.md) — Early loop termination.
- [Continue Statement](continue.md) — Skip to loop step/update.
- [Control Flow Emitter](../../../compilation/pipeline/emitter/control_flow.md) — `ForLoopI32` lowering.

### Used By / Referenced From
- [Control Flow Index](README.md) — Parent control-flow group.
- [Statements Index](../README.md) — Top-level statement tree.
