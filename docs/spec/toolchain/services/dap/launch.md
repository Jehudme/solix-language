# Debuggee Compilation & Launch Pipeline (`server.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-dap/src/server.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Compiles target `.slx` or `.slxp` with `debug_symbols = true`, `jit_mode = JitMode::Off`, inferred root package metadata (`infer_root_package_from_sources`), and attaches `VmDebugHook`.

## DAP Contract
* Compiles target `.slx` or `.slxp` with `debug_symbols = true`, `jit_mode = JitMode::Off`, inferred root package metadata (`infer_root_package_from_sources`), and attaches `VmDebugHook`.

---

## References

### Uses / Redirects To
- [DAP Index](README.md) — Parent DAP subsystem.
- [Virtual Machine](../../../runtime/embedding/virtual_machine.md) — Underlying VM execution.

### Used By / Referenced From
- [DAP Index](README.md) — Parent DAP subsystem.
