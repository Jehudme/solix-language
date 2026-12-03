# Zero-Cost Exception Handler Tables (`exceptions.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/emitter/exceptions.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Builds `[try_start, try_end) -> handler_pc` sorted `ExceptionHandlerEntry` records pairing typed `catch` filters and guaranteed `finally` blocks without runtime try-entry overhead.

## Emission Contract
* Builds `[try_start, try_end) -> handler_pc` sorted `ExceptionHandlerEntry` records pairing typed `catch` filters and guaranteed `finally` blocks without runtime try-entry overhead.

---

## References

### Uses / Redirects To
- [Emitter Index](README.md) — Parent emitter group.
- [SLXB Format](../../outputs/slxb_format.md) — Serialized binary output.
- [Runtime VM ISA](../../../runtime/execution/isa.md) — Target VM instructions.

### Used By / Referenced From
- [Emitter Index](README.md) — Parent emitter group.
