# Break Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Immediately terminates the nearest enclosing `for`, `while`, `do..while`, or `switch` statement after releasing inner block ARC references (`E0316` outside loop/switch).

## 1. Syntax (EBNF)

```ebnf
break_stmt ::= "break" ";" ;
```

## 2. Example

```solix
break;
```

---

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Sibling control-flow statements.
- [Control Flow Emitter](../../../compilation/pipeline/emitter/control_flow.md) — Break jump patching & scope drops.

### Used By / Referenced From
- [Control Flow Index](README.md) — Parent control-flow group.
- [Statements Index](../README.md) — Top-level statement tree.
