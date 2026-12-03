# Block Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Lexical scope `{ stmt* }` releasing local ARC reference registers on exit (normal fallthrough, `return`, `break`, `continue`, or `throw`).

## 1. Syntax (EBNF)

```ebnf
block ::= "{" { statement } "}" ;
```

## 2. Example

```solix
{
    int32 temp_val = 5;
}
```

---

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Sibling control-flow statements.
- [Variable Declaration](../declarations/variable.md) — Scoped local register lifetimes.
- [ARC Memory Model](../../../runtime/memory/arc.md) — Scope-exit reference releases.

### Used By / Referenced From
- [Control Flow Index](README.md) — Parent control-flow group.
- [Statements Index](../README.md) — Top-level statement tree.
