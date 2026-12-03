# C-ABI `SolixCValue` & `SolixVmContext` Contract

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/native/ffi.rs, ffi/rust/src/context.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Defines `#[repr(C)]` `SolixCValue` tags (`TAG_NULL`, `TAG_I32`, `TAG_I64`, `TAG_F64`, `TAG_BOOL`, `TAG_FNPTR`, `TAG_REF`), `SOLIX_VM_CONTEXT_MAGIC` sentinel checks, `SOLIX_ARRAY_TAG_*` constants, and `solix_vm_get_class_vtable_id` active-frame `binary_id` lookup.

## FFI Specification
* Defines `#[repr(C)]` `SolixCValue` tags (`TAG_NULL`, `TAG_I32`, `TAG_I64`, `TAG_F64`, `TAG_BOOL`, `TAG_FNPTR`, `TAG_REF`), `SOLIX_VM_CONTEXT_MAGIC` sentinel checks, `SOLIX_ARRAY_TAG_*` constants, and `solix_vm_get_class_vtable_id` active-frame `binary_id` lookup.

---

## References

### Uses / Redirects To
- [FFI Index](README.md) — Parent FFI group.
- [Native Registry](../execution/native_registry.md) — Symbol resolution.
- [Runtime Traps](../errors/runtime_traps.md) — `R0015`, `R0022`, `R0025`.

### Used By / Referenced From
- [FFI Index](README.md) — Parent FFI group.
