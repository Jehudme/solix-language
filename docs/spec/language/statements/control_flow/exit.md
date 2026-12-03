# Exit Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Halts VM execution immediately (`exit(code);`), terminating call frames and propagating the integer exit code to the host or OS.

## 1. Syntax (EBNF)

```ebnf
exit_stmt ::= "exit" "(" int32_expr ")" ";" ;
```

## 2. Example

```solix
exit(0);
```

---

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Sibling control-flow statements.
- [Runtime VM ISA](../../../runtime/execution/isa.md) — `OpCode::Exit` instruction semantics.

### Used By / Referenced From
- [Control Flow Index](README.md) — Parent control-flow group.
- [Statements Index](../README.md) — Top-level statement tree.
