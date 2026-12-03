# Else Branch Clause

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Optional fallback clause paired with `if`; executes strictly when the preceding `if` predicate evaluates `false`.

## 1. Syntax (EBNF)

```ebnf
else_clause ::= "else" ( block | if_stmt | statement ) ;
```

## 2. Example

```solix
if (ready) {
    start();
} else {
    wait_turn();
}
```

---

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Sibling control-flow statements.
- [If Statement](if.md) — Required preceding conditional.

### Used By / Referenced From
- [Control Flow Index](README.md) — Parent control-flow group.
- [Statements Index](../README.md) — Top-level statement tree.
