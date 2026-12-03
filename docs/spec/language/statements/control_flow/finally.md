# Finally Clause

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Executes deterministically on normal `try` exit, `catch` completion, `return`, `break`, `continue`, or uncaught exception propagation.

## 1. Syntax (EBNF)

```ebnf
finally_clause ::= "finally" block ;
```

## 2. Example

```solix
finally {
    stream.close();
}
```

---

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Sibling control-flow statements.
- [Try Statement](try.md) — Enclosing guarded block.
- [Runtime Unwinding](../../../runtime/memory/unwinding.md) — Guaranteed finally invocation.

### Used By / Referenced From
- [Control Flow Index](README.md) — Parent control-flow group.
- [Statements Index](../README.md) — Top-level statement tree.
