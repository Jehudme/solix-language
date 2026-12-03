# If Branch Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Evaluates a strict `bool` condition and executes `then_block` when true; optionally chains `else` or `else if`.

## 1. Syntax (EBNF)

```ebnf
if_stmt ::= "if" "(" bool_expr ")" statement [ "else" statement ] ;
```

## 2. Example

```solix
if (score > 10) {
    passed = true;
}
```

---

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Sibling control-flow statements.
- [Else Clause](else.md) — Alternative fallback branch.
- [Control Flow Emitter](../../../compilation/pipeline/emitter/control_flow.md) — Conditional jump emission.

### Used By / Referenced From
- [Control Flow Index](README.md) — Parent control-flow group.
- [Statements Index](../README.md) — Top-level statement tree.
