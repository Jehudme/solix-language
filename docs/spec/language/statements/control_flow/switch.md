# Switch Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Multi-way constant branch over `case <const>:` labels and optional `default:` fallback (`E0322` when non-constant case values appear).

## 1. Syntax (EBNF)

```ebnf
switch_stmt ::= "switch" "(" expr ")" "{" { "case" const_expr ":" { stmt } } [ "default" ":" { stmt } ] "}" ;
```

## 2. Example

```solix
switch (mode) {
    case 1: return 10;
    default: return 0;
}
```

---

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Sibling control-flow statements.
- [Enum Declaration](../declarations/enum.md) — Enum constants in `case` branches.
- [Break Statement](break.md) — Terminating switch fallthrough.
- [Binder Errors](../../../compilation/diagnostics/binder_errors.md) — `E0322` switch diagnostics.

### Used By / Referenced From
- [Control Flow Index](README.md) — Parent control-flow group.
- [Statements Index](../README.md) — Top-level statement tree.
