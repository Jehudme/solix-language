# Table-Driven Zero-Cost Exception Unwinding

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/exceptions/unwinder.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Searches `ExceptionHandlerEntry` PC intervals along active call frames on `throw`, matches typed `catch` vtables, executes every `finally` block in order, drops intermediate frame ARC locals & destructors, and surfaces uncaught exceptions (`R0014`).

## Memory Contract
* Searches `ExceptionHandlerEntry` PC intervals along active call frames on `throw`, matches typed `catch` vtables, executes every `finally` block in order, drops intermediate frame ARC locals & destructors, and surfaces uncaught exceptions (`R0014`).

---

## References

### Uses / Redirects To
- [Memory Index](README.md) — Parent memory group.
- [Runtime Traps](../errors/runtime_traps.md) — Memory & unwinding traps.
- [Throw Statement](../../language/statements/control_flow/throw.md) — Initiates stack unwinding.

### Used By / Referenced From
- [Memory Index](README.md) — Parent memory group.
