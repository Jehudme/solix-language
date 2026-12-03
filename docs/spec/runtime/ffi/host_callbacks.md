# Native-to-Solix Host Callbacks

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/native/ffi.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Allows native extensions receiving `Value::FnPtr` callbacks to invoke Solix functions/lambdas safely via `VirtualMachine` re-entry, catching panics via `invoke_caught` (`R0015`).

## FFI Specification
* Allows native extensions receiving `Value::FnPtr` callbacks to invoke Solix functions/lambdas safely via `VirtualMachine` re-entry, catching panics via `invoke_caught` (`R0015`).

---

## References

### Uses / Redirects To
- [FFI Index](README.md) — Parent FFI group.
- [Native Registry](../execution/native_registry.md) — Symbol resolution.
- [Runtime Traps](../errors/runtime_traps.md) — `R0015`, `R0022`, `R0025`.

### Used By / Referenced From
- [FFI Index](README.md) — Parent FFI group.
