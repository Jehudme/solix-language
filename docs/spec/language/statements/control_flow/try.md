# Try Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Establishes a guarded region paired with one or more typed `catch` handlers and/or a deterministic `finally` cleanup block.

## 1. Syntax (EBNF)

```ebnf
try_stmt ::= "try" block { catch_clause } [ finally_clause ] ;
```

## 2. Example

```solix
try {
    risky_call();
} catch (Exception err) {
    handle(err);
} finally {
    cleanup();
}
```

---

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Sibling control-flow statements.
- [Catch Clause](catch.md) — Typed exception interception.
- [Finally Clause](finally.md) — Guaranteed cleanup handler.
- [Solixlib Exceptions](../../../solixlib/core/exceptions.md) — Standard exception hierarchy.

### Used By / Referenced From
- [Control Flow Index](README.md) — Parent control-flow group.
- [Statements Index](../README.md) — Top-level statement tree.
