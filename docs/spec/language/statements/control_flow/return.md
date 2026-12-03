# Return Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Exits the active method/constructor/operator, releasing local ARC references and passing the optional return value to caller.

## 1. Syntax (EBNF)

```ebnf
return_stmt ::= "return" [ expression ] ";" ;
```

## 2. Example

```solix
return result_value;
```

---

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Sibling control-flow statements.
- [Method Declaration](../declarations/method.md) — Declared return type contract.
- [Call Frames](../../../runtime/execution/call_frames.md) — Return register handoff.

### Used By / Referenced From
- [Control Flow Index](README.md) — Parent control-flow group.
- [Statements Index](../README.md) — Top-level statement tree.
