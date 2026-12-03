# C/C++ FFI SDK (`solix::ffi` / `solix_ffi.h`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`ffi/c/include/solix_ffi.h`](../../../../../ffi/c/include/solix_ffi.h), [`crates/solix-runtime/src/native/ffi.rs`](../../../../../crates/solix-runtime/src/native/ffi.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Single-header C11 / C++17 SDK exporting `SolixCValue`, `SolixVmContext`, helper constructors, and all 29 `solix_vm_*` runtime bridge helpers.

> [!IMPORTANT]
> C/C++ native libraries compile as shared libraries prefixed `__native_<name>` (or `lib__native_<name>`) and link via `ffi/c/CMakeLists.txt` (`solix::ffi`).

## Exported `solix_vm_*` Runtime Helpers (29)

| Helper Symbol | Contract |
| :--- | :--- |
| `solix_vm_context_from_ptr` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_read_bytes` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_alloc_string_len` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_alloc_string` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_read_string_alloc` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_alloc_chars` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_alloc_byte_array` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_alloc_array` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_array_len` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_array_get_u64` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_array_set_u64` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_get_class_vtable_id` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_alloc_object` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_get_field_i32` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_set_field_i32` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_read_field_u64` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_write_field_u64` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_get_field_i32_by_index` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_set_field_i32_by_index` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_get_field_i32_by_offset` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_set_field_i32_by_offset` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_read_field_u64_by_index` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_write_field_u64_by_index` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_read_field_u64_by_offset` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_write_field_u64_by_offset` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_get_metric` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_collect_cycles` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_set_cycle_threshold` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |
| `solix_vm_set_error` | Stable C-ABI vtable helper in `solix_ffi.h` & `native/ffi.rs` |

---

## References

### Uses / Redirects To
- [FFI Index](README.md) — Parent FFI architecture.
- [ABI Contract](abi_contract.md) — Underlying `#[repr(C)]` layouts.
- [Native Loader](native_loader.md) — Shared library initialization & symbol probe.

### Used By / Referenced From
- [FFI Index](README.md) — Parent FFI group.
- [Native C Guide](../../../guide/12_native_c.md) — Tutorial using `solix_ffi.h`.
- [FFI CI Runner](../../cicd/verification/ffi_runner.md) — Tests C/C++ FFI parity.
