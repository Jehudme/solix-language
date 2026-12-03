# Threads, Stack Frames, Scopes & Variables (`state.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-dap/src/state.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Exposes VM call stacks via `inspect_frame_locals`, object fields via `inspect_object_fields`, and arrays via `inspect_array_elements` inside structured variable references.

## DAP Contract
* Exposes VM call stacks via `inspect_frame_locals`, object fields via `inspect_object_fields`, and arrays via `inspect_array_elements` inside structured variable references.

---

## References

### Uses / Redirects To
- [DAP Index](README.md) — Parent DAP subsystem.
- [Virtual Machine](../../../runtime/embedding/virtual_machine.md) — Underlying VM execution.

### Used By / Referenced From
- [DAP Index](README.md) — Parent DAP subsystem.
