# Dynamic Native Library Loader (`SharedLibraryLoader`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/native/ffi.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Extracts platform-matched shared libraries from `.slxp` `bin/<target_triple>/`, validates `native_library_checksums` (`R0025`), invokes optional `solix_register_natives`, and resolves `NativeRegistry` symbols (`R0022`).

## FFI Specification
* Extracts platform-matched shared libraries from `.slxp` `bin/<target_triple>/`, validates `native_library_checksums` (`R0025`), invokes optional `solix_register_natives`, and resolves `NativeRegistry` symbols (`R0022`).

---

## References

### Uses / Redirects To
- [FFI Index](README.md) — Parent FFI group.
- [Native Registry](../execution/native_registry.md) — Symbol resolution.
- [Runtime Traps](../errors/runtime_traps.md) — `R0015`, `R0022`, `R0025`.

### Used By / Referenced From
- [FFI Index](README.md) — Parent FFI group.
