# Source Breakpoint Resolution (`state.rs`, `controller.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-dap/src/controller.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Maps source line/column breakpoints onto bytecode `SourceMapEntry` PC offsets, handling `continue`, `next` (stepOver), `stepIn`, `stepOut`, and `pause`.

## DAP Contract
* Maps source line/column breakpoints onto bytecode `SourceMapEntry` PC offsets, handling `continue`, `next` (stepOver), `stepIn`, `stepOut`, and `pause`.

---

## References

### Uses / Redirects To
- [DAP Index](README.md) — Parent DAP subsystem.
- [Virtual Machine](../../../runtime/embedding/virtual_machine.md) — Underlying VM execution.

### Used By / Referenced From
- [DAP Index](README.md) — Parent DAP subsystem.
