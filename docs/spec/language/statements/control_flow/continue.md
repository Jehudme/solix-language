# Continue Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Jumps directly to the next iteration condition/step of the nearest enclosing loop (`E0317` outside loop).

## 1. Syntax (EBNF)

```ebnf
continue_stmt ::= "continue" ";" ;
```

## 2. Example

```solix
continue;
```

---

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Sibling control-flow statements.
- [Control Flow Emitter](../../../compilation/pipeline/emitter/control_flow.md) — Continue jump patching & scope drops.

### Used By / Referenced From
- [Control Flow Index](README.md) — Parent control-flow group.
- [Statements Index](../README.md) — Top-level statement tree.
