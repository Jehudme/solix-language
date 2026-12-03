# Rust FFI SDK (`solix-ffi`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `ffi/rust/src/lib.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Provides `#![forbid(unsafe_code)]`-friendly safe helpers over `SolixVmContext`, `SolixCValue`, `NativeRegistry`, checked array/field accessors, panic catching (`invoke_caught`), and `solix_export!` C-ABI export generation for Cargo `cdylib` plugins.

## FFI Specification
* Provides `#![forbid(unsafe_code)]`-friendly safe helpers over `SolixVmContext`, `SolixCValue`, `NativeRegistry`, checked array/field accessors, panic catching (`invoke_caught`), and `solix_export!` C-ABI export generation for Cargo `cdylib` plugins.

---

## References

### Uses / Redirects To
- [FFI Index](README.md) — Parent FFI group.
- [Native Registry](../execution/native_registry.md) — Symbol resolution.
- [Runtime Traps](../errors/runtime_traps.md) — `R0015`, `R0022`, `R0025`.

### Used By / Referenced From
- [FFI Index](README.md) — Parent FFI group.
- [Native Rust Guide](../../../guide/11_native_rust.md) — Tutorial using `solix-ffi`.
