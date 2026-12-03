# DAP Server & Message Transport (`server.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-dap/src/server.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Implements JSON Content-Length DAP message framing over `--stdio` or TCP `--port`, dispatching `initialize`, `launch`, `configurationDone`, `disconnect`, and `terminate`.

## DAP Contract
* Implements JSON Content-Length DAP message framing over `--stdio` or TCP `--port`, dispatching `initialize`, `launch`, `configurationDone`, `disconnect`, and `terminate`.

---

## References

### Uses / Redirects To
- [DAP Index](README.md) — Parent DAP subsystem.
- [Virtual Machine](../../../runtime/embedding/virtual_machine.md) — Underlying VM execution.

### Used By / Referenced From
- [DAP Index](README.md) — Parent DAP subsystem.
