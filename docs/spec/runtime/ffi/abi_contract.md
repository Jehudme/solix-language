# C-ABI `SolixCValue` & `SolixVmContext` Contract

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/native/ffi.rs`](../../../../crates/solix-runtime/src/native/ffi.rs), [`crates/solix-ffi/src/context.rs`](../../../../crates/solix-ffi/src/context.rs), [`crates/solix-ffi/src/value.rs`](../../../../crates/solix-ffi/src/value.rs), [`ffi/c/include/solix_ffi.h`](../../../../ffi/c/include/solix_ffi.h) |
| **Last Verified** | `2026-12-14` |

## Summary

The C-ABI contract defines the binary-stable data structures exchanged across the boundary between the Solix `VirtualMachine` and dynamically loaded native shared libraries. Because the VM's internal `Value` representation uses compact 64-bit NaN-like tag masking and direct `VirtualHeap` offsets that may evolve across runtime releases, foreign code never touches raw VM stack slots or heap headers directly. Instead, every argument, return value, and error signal crosses the boundary inside a 16-byte `#[repr(C)]` `SolixCValue` struct, while all heap and object operations dispatch through a validated `SolixVmContext` function-pointer table.

Both `crates/solix-runtime/src/native/ffi.rs` and the official SDKs (`ffi/c/include/solix_ffi.h` and `crates/solix-ffi/`) enforce identical struct layouts, alignment, tag discriminators, `SOLIX_VM_CONTEXT_MAGIC`, `abi_version` (`SOLIX_FFI_ABI_VERSION`), and `struct_size` checks. Compile-time static assertions in `solix_ffi.h` (`_Static_assert` in C11 and `static_assert` in C++17) and automated parity tests in `crates/solix-ffi/tests/abi_parity_tests.rs` guarantee that `SolixCValue` and `SolixVmContext` match C and Rust 1-to-1 on every supported target architecture.

> [!IMPORTANT]
> Native callbacks receive `*mut c_void` as their first parameter. Callers must validate this pointer via `solix_vm_context_from_ptr` (C/C++) or `SolixVmContext::validate` (Rust) to verify alignment, non-null `vm_ptr`, `SOLIX_VM_CONTEXT_MAGIC`, `abi_version == SOLIX_FFI_ABI_VERSION`, and `struct_size >= sizeof(SolixVmContext)` before invoking any host helper. New host function pointers are strictly append-only at the end of `SolixVmContext`.

## Memory-Safety Boundary & Calling Convention

Every exported native function invoked by the runtime uses the `NativeCFunctionPtr` signature, declared in Rust as `unsafe extern "C-unwind" fn(vm_context: *mut c_void, args: *const SolixCValue, arg_count: u32, out_error: *mut SolixCValue) -> SolixCValue` and in C/C++ as `SolixNativeFunctionPtr`. While `crates/solix-runtime/src/native/mod.rs` enforces `#![deny(unsafe_op_in_unsafe_fn)]`, the `VirtualMachine` assumes that any loaded C-ABI function respects the pointer lifetimes of `vm_context`, `args`, and `out_error` for the duration of the call.

The `args` pointer references a contiguous, caller-owned slice of `arg_count` `SolixCValue` elements constructed on the host stack/heap for that invocation; native code must treat `args` as read-only and bounds-check `arg_count` before indexing. The `out_error` pointer references a host-allocated `SolixCValue` initialized to `TAG_NULL` prior to the call. Native functions must never retain `vm_context`, `args`, or `out_error` beyond returning, because `SolixVmContext` is stack-allocated inside `invoke_c_native` for a single call frame.

> [!CAUTION]
> Because `SolixVmContext` lives on the host stack during `invoke_c_native`, caching `vm_context` or `ctx->vm_ptr` in a global static or background thread and dereferencing it after the native function returns causes undefined behavior and use-after-free corruption.

## `SolixCValue` Binary Layout & Tag Semantics

`SolixCValue` is a 16-byte, 8-byte-aligned `#[repr(C)]` structure carrying a 32-bit type discriminator (`tag`), a 32-bit reserved field (`flags`, always `0` on construction), and a 64-bit `payload`. When converting from internal `Value` via `SolixCValue::from_value`, 32-bit signed integers are sign-extended to 64 bits (`(integer_value as i64) as u64`), `f64` values are stored via `to_bits()`, and `u32` heap addresses (`Value::Ref`) or function identifiers (`Value::FnPtr`) are zero-extended into the lower 32 bits of `payload`.

```text
 0                   4                   8                                  16
 +-------------------+-------------------+-----------------------------------+
 |   tag (u32)       |   flags (u32)     |          payload (u64)            |
 +-------------------+-------------------+-----------------------------------+
   offset 0            offset 4            offset 8
```

When converting back via `SolixCValue::to_value`, `tag == 0` maps to `Value::Null`, `tag == 1` maps to `Value::Bool(payload != 0)`, `tag == 2` truncates `payload as i32`, `tag == 3` casts `payload as i64`, `tag == 4` reconstructs `f64::from_bits(payload)`, `tag == 5` extracts `Value::Ref(payload as u32)`, `tag == 6` extracts `Value::FnPtr(payload as u32)`, and any unrecognized tag falls back safely to `Value::Null`. For additional detail on internal VM value encoding, see the [Value Model](../execution/value_model.md).

| Tag Constant (Rust / C) | Numeric Value | Payload Encoding | Mapped Runtime `Value` |
| :--- | :--- | :--- | :--- |
| `TAG_NULL` / `SOLIX_TAG_NULL` | `0` | `0` | `Value::Null` |
| `TAG_BOOL` / `SOLIX_TAG_BOOL` | `1` | `0` (`false`) or `1` (`true`) | `Value::Bool(payload != 0)` |
| `TAG_I32` / `SOLIX_TAG_I32` | `2` | Sign-extended `i32` in `u64` | `Value::I32(payload as i32)` |
| `TAG_I64` / `SOLIX_TAG_I64` | `3` | Two's-complement `i64` bits | `Value::I64(payload as i64)` |
| `TAG_F64` / `SOLIX_TAG_F64` | `4` | IEEE-754 `f64::to_bits()` | `Value::F64(f64::from_bits(payload))` |
| `TAG_REF` / `SOLIX_TAG_REF` | `5` | Zero-extended `u32` heap address | `Value::Ref(payload as u32)` |
| `TAG_FNPTR` / `SOLIX_TAG_FNPTR` | `6` | Zero-extended `u32` function ID | `Value::FnPtr(payload as u32)` |

Note that `is_null` in both `crates/solix-ffi/src/value.rs` and `solix_cvalue_is_null` in `solix_ffi.h` treats both `TAG_NULL` and `TAG_REF` with `payload == 0` as null, matching the VM's null-address convention where heap address `0` is never allocated.

## `SolixVmContext` Sentinel Validation & Table Layout

`SolixVmContext` is a `#[repr(C)]` vtable-like struct whose first two fields are `magic: u64` and `vm_ptr: *mut c_void`, followed by 25 `unsafe extern "C"` function pointers giving native plugins controlled access to guest strings, arrays, object fields, class descriptors, runtime metrics, and cycle collection. The `magic` field is always initialized by `invoke_c_native` to `SOLIX_VM_CONTEXT_MAGIC` (`0x534F_4C49_5856_4D43`, ASCII `"SOLIXVMC"`).

Inside the runtime's own exported `solix_vm_*` helpers, `resolve_vm(vm_context)` inspects the incoming pointer: if it is non-null, properly aligned for `SolixVmContext`, and its leading `u64` equals `SOLIX_VM_CONTEXT_MAGIC`, it extracts `(*context_pointer).vm_ptr`; otherwise it falls back to treating `vm_context` directly as a `*mut VirtualMachine` pointer (supporting direct host embedding calls). On the plugin side, `SolixVmContext::validate` and `solix_vm_context_from_ptr` require both `magic == SOLIX_VM_CONTEXT_MAGIC` and `!vm_ptr.is_null()`, returning `None` / `NULL` if either check fails.

## `SOLIX_ARRAY_TAG_*` Element Descriptors & Heap Layout

When native code allocates typed guest arrays via `alloc_array` (or reads array metadata via `read_bytes`), element types are identified by a 1-byte `type_tag` stored at offset `+7` of the `BlockTag::ArrayRef` header, while offset `+0..+4` stores the `u32` element length and byte `+4` stores `element_size` (defaulting to `8` bytes per slot for native-allocated arrays).

| Constant | Tag Value | Solix Element Type | Storage & Notes |
| :--- | :--- | :--- | :--- |
| `SOLIX_ARRAY_TAG_I8` | `1` | `int8[]` | Allocated by `alloc_byte_array`; `alloc_byte_array` sign-extends bytes into 8-byte slots |
| `SOLIX_ARRAY_TAG_I16` | `2` | `int16[]` | Signed 16-bit integer elements |
| `SOLIX_ARRAY_TAG_I32` | `3` | `int32[]` | Signed 32-bit integer elements |
| `SOLIX_ARRAY_TAG_I64` | `4` | `int64[]` | Signed 64-bit integer elements |
| `SOLIX_ARRAY_TAG_U8` | `5` | `uint8[]` | Unsigned 8-bit integer elements |
| `SOLIX_ARRAY_TAG_U16` | `6` | `uint16[]` | Unsigned 16-bit integer elements |
| `SOLIX_ARRAY_TAG_U32` | `7` | `uint32[]` | Unsigned 32-bit integer elements |
| `SOLIX_ARRAY_TAG_U64` | `8` | `uint64[]` | Unsigned 64-bit integer elements |
| `SOLIX_ARRAY_TAG_F32` | `9` | `float32[]` | `array_get_u64` / `array_set_u64` convert between `f32` and `f64` bit patterns |
| `SOLIX_ARRAY_TAG_F64` | `10` | `float64[]` | IEEE-754 64-bit floating-point elements |
| `SOLIX_ARRAY_TAG_BOOL` | `11` | `bool[]` | Boolean elements |
| `SOLIX_ARRAY_TAG_CHAR` | `12` | `char[]` | Unicode scalar values; `read_bytes` transcodes `element_size >= 4` slots to UTF-8 |
| `SOLIX_ARRAY_TAG_REF` | `13` | `string[]` / object `[]` | Guest heap `u32` reference addresses |

## Class VTable Lookup & Active-Frame `binary_id` Resolution

To instantiate Solix objects from native code via `solix_vm_alloc_object`, the plugin first resolves the target class's runtime `vtable_id` using `solix_vm_get_class_vtable_id(ctx, class_name)`. Because multi-binary programs can load dependencies that define classes with identical simple or qualified names, `solix_vm_get_class_vtable_id` prioritizes the currently executing binary before falling back to the global class table.

Specifically, it queries `vm_instance.current_frame()` to obtain `frame.binary_id` and searches `vm_instance.context.loaded_binaries[binary_id].classes` for an exact `class_descriptor.symbol == class_name` match or a `::{class_name}` suffix match. Only if no active frame exists or the active binary does not declare the requested class does it scan `vm_instance.context.all_classes`. If no match is found—or if `name_ptr` is null or invalid UTF-8—it returns `0`, which `solix_vm_alloc_object` rejects by returning `0`.

---

## References

### Uses / Redirects To
- [FFI Index](README.md) — Parent FFI specification index linking loader, callbacks, and language SDKs.
- [Value Model](../execution/value_model.md) — Internal 64-bit VM `Value` representation that `SolixCValue` marshals to and from.
- [Object Layout](../memory/object_layout.md) — `BlockTag::Object`, `BlockTag::String`, and `BlockTag::ArrayRef` heap header layouts accessed by `SolixVmContext`.
- [Native Registry](../execution/native_registry.md) — Symbol resolution rules used to bind native callbacks to bytecode call sites.
- [Runtime Traps](../errors/runtime_traps.md) — Documents `R0015`, `R0022`, and `R0025` traps raised on FFI failures.

### Used By / Referenced From
- [FFI Index](README.md) — Parent FFI group indexing this ABI contract.
- [C/C++ FFI SDK](c_sdk.md) — Exposes `SolixCValue`, `SolixVmContext`, and `SOLIX_ARRAY_TAG_*` in C11/C++17.
- [Rust FFI SDK](rust_sdk.md) — Mirrors `SolixCValue` and `SolixVmContext` in safe Rust wrappers.
- [Host Callbacks](host_callbacks.md) — Uses `SolixCValue` and `SolixVmContext` inside `invoke_c_native` boundaries.
