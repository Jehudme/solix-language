# Catch Clause

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Intercepts thrown exceptions matching the parameter class type (or base `Exception`), binding the instance inside the catch scope.

## 1. Syntax (EBNF)

```ebnf
catch_clause ::= "catch" "(" type_annotation ident ")" block ;
```

## 2. Example

```solix
catch (IOException io_err) {
    Console::println(io_err.message);
}
```

---

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Sibling control-flow statements.
- [Try Statement](try.md) — Enclosing guarded block.
- [Throw Statement](throw.md) — Exception origin.

### Used By / Referenced From
- [Control Flow Index](README.md) — Parent control-flow group.
- [Statements Index](../README.md) — Top-level statement tree.
