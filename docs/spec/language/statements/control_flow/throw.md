# Throw Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Raises an exception object onto the VM exception unwinder, walking exception handler tables (`try`/`catch`/`finally`) and dropping active ARC locals.

## 1. Syntax (EBNF)

```ebnf
throw_stmt ::= "throw" expression ";" ;
```

## 2. Example

```solix
throw new Exception("invalid state");
```

---

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Sibling control-flow statements.
- [Try Statement](try.md) — Structured exception handling.
- [Exception Tables Emitter](../../../compilation/pipeline/emitter/exception_tables.md) — Try-catch table emission.
- [Runtime Unwinding](../../../runtime/memory/unwinding.md) — Stack & ARC unwinding.

### Used By / Referenced From
- [Control Flow Index](README.md) — Parent control-flow group.
- [Statements Index](../README.md) — Top-level statement tree.
