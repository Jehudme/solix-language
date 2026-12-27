# Rust FFI SDK (`solix-ffi`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-ffi/Cargo.toml`](../../../../crates/solix-ffi/Cargo.toml), [`crates/solix-ffi/src/lib.rs`](../../../../crates/solix-ffi/src/lib.rs), [`crates/solix-ffi/src/context.rs`](../../../../crates/solix-ffi/src/context.rs), [`crates/solix-ffi/src/registry.rs`](../../../../crates/solix-ffi/src/registry.rs), [`crates/solix-ffi/src/value.rs`](../../../../crates/solix-ffi/src/value.rs) |
| **Last Verified** | `2026-12-14` |

## Summary

The `solix-ffi` crate (`version = "3.13.2"`, `edition = "2024"`, zero external Cargo dependencies) is the official Rust SDK for authoring `cdylib` native extensions that integrate with the Solix `VirtualMachine`. Rather than forcing plugin authors to hand-write `#[repr(C)]` vtable structs, raw `std::panic::catch_unwind` shims, or manual `CString` conversions, `solix-ffi` provides binary-matched `SolixCValue` and `SolixVmContext` wrappers alongside the `solix_export!` macro.

Inside the crate, `crates/solix-ffi/src/value.rs` enforces `#![forbid(unsafe_code)]`, while `crates/solix-ffi/src/context.rs` and `crates/solix-ffi/src/registry.rs` isolate all raw pointer dereferences behind documented `# Safety` contracts. When a Rust plugin exports symbols with `solix_export!`, the macro generates `solix_register_natives` and wraps every registered callback in an `extern "C-unwind"` trampoline calling `invoke_caught`, ensuring that any Rust panic is caught cleanly and marshaled into `*out_error` as a guest `String` rather than unwinding across C frames.

> [!NOTE]
> For a step-by-step walkthrough of configuring a Cargo `cdylib` crate with `solix-ffi` and packaging it into a `.slxp` bundle, see the [Native Rust Guide](../../../guide/17_native_rust.md).

## `SolixCValue` & Safe Value Marshaling (`crates/solix-ffi/src/value.rs`)

Because `crates/solix-ffi/src/value.rs` is compiled under `#![forbid(unsafe_code)]`, all value construction and extraction methods are pure safe Rust. `SolixCValue` mirrors the 16-byte `#[repr(C)]` layout defined in [ABI Contract](abi_contract.md), exporting tag constants `TAG_NULL` (`0`), `TAG_BOOL` (`1`), `TAG_I32` (`2`), `TAG_I64` (`3`), `TAG_F64` (`4`), `TAG_REF` (`5`), and `TAG_FNPTR` (`6`).

Plugins construct return values using `const fn` constructors (`SolixCValue::null`, `from_bool`, `from_i32`, `from_i64`, `from_f64`, `from_ref`, `from_fn_ptr`) and unpack incoming arguments using `as_bool`, `as_i32`, `as_i64`, `as_f64`, `as_ref`, `as_fn_ptr`, and `is_null`. Note that `as_bool` verifies `self.tag == TAG_BOOL && self.payload != 0`, and `is_null` returns `true` for both `TAG_NULL` and `TAG_REF` with `payload == 0`.

## `SolixVmContext` Validation & Heap Accessors (`crates/solix-ffi/src/context.rs`)

To interact with guest strings, arrays, objects, or runtime metrics, a plugin validates the raw `*mut c_void` pointer passed to its callback by calling `unsafe { SolixVmContext::validate(vm_context) }`. `validate` checks that `raw_context` is non-null, properly aligned for `SolixVmContext`, has `magic == SOLIX_VM_CONTEXT_MAGIC` (`0x534F_4C49_5856_4D43`), matches `abi_version == SOLIX_FFI_ABI_VERSION` (`1`) with `struct_size >= size_of::<SolixVmContext>()`, and carries a non-null `vm_ptr`.

Once validated, `&SolixVmContext` exposes Rust-ergonomic `unsafe` methods over all 25 host function pointers:

* **Strings & Bytes:** `read_string(heap_address)` allocates a 1024-byte stack `Vec<u8>` buffer, resizes automatically if `read_bytes` reports a larger length, and decodes UTF-8 via `String::from_utf8(buffer).ok()`. `alloc_string(text)` allocates a `BlockTag::String` from `&str`. `read_bytes(heap_address, destination_buffer)` copies raw bytes into a `&mut [u8]` slice.
* **Arrays:** `alloc_chars(&str)`, `alloc_byte_array(&[u8])`, and `alloc_array(element_count, type_tag)` (using `SOLIX_ARRAY_TAG_*` constants `1..=13`) allocate guest `ArrayRef` objects; `array_len`, `array_get_u64`, and `array_set_u64` query length and read/write 64-bit element slots.
* **Objects & Fields:** `get_class_vtable_id(&str)` converts the class name to a `CString` (returning `0` on interior NUL bytes) and resolves its `vtable_id`; `alloc_object(class_vtable_id, field_count)` allocates an instance. Field accessors mirror the full C SDK surface: legacy `get_field_i32` / `set_field_i32` / `read_field_u64` / `write_field_u64`, plus explicit `*_by_index` and `*_by_offset` variants.
* **Metrics, Cycles & Errors:** `get_vm_metric(metric_id)`, `collect_cycles()`, and `set_cycle_threshold(threshold)` control diagnostics and Bacon & Rajan cycle collection, while `set_error(out_error, message)` allocates a guest error string into `*out_error` (falling back to `SolixCValue::from_bool(false)` if allocation returns `0`).

## `NativeRegistry`, `invoke_caught` & `solix_export!` (`crates/solix-ffi/src/registry.rs`)

`solix-ffi` provides two mechanisms for safe symbol export and panic containment:

1. **`invoke_caught`:** Executes a closure `FnOnce() -> SolixCValue` inside `std::panic::catch_unwind(std::panic::AssertUnwindSafe(callback_body))`. If the closure panics, `report_panic_error` downcasts `&str` or `String` payloads, formats `"native plugin panicked: {panic_detail}"`, writes the error via `SolixVmContext::set_error` (or `SolixCValue::from_bool(false)` if `vm_context` does not validate), and returns `SolixCValue::null()`.
2. **`NativeRegistry` & `solix_export!`:** `NativeRegistry::from_raw(collector_context, register_callback)` validates that both host pointers are non-null, and `NativeRegistry::register(symbol_name, function_pointer)` converts `symbol_name` to a `CString` (ignoring symbols with interior NUL bytes) before invoking the host's `RegisterNativeCallback`.

The `solix_export!` macro automates both steps. Given `"Class::method" => rust_fn` pairs, it emits `#[unsafe(no_mangle)] pub unsafe extern "C" fn solix_register_natives(...)`, constructs a `NativeRegistry` via `from_raw`, and for each entry generates a dedicated `unsafe extern "C-unwind" fn __solix_export_trampoline(...)` that delegates to `invoke_caught` before registering the trampoline symbol.

```rust
use solix_ffi::{SolixCValue, solix_export};

pub unsafe extern "C-unwind" fn fast_add(
    _context: *mut std::ffi::c_void,
    arguments: *const SolixCValue,
    count: u32,
    _error: *mut SolixCValue,
) -> SolixCValue {
    if count < 2 || arguments.is_null() {
        return SolixCValue::null();
    }
    let first_operand = unsafe { (*arguments.add(0)).as_i32() };
    let second_operand = unsafe { (*arguments.add(1)).as_i32() };
    SolixCValue::from_i32(first_operand + second_operand)
}

solix_export! {
    "MathBridge::fast_add" => fast_add,
}
```

> [!CAUTION]
> Inside functions exported via `solix_export!`, always bounds-check `count` and verify `!arguments.is_null()` before pointer arithmetic (`arguments.add(index)`), because `invoke_caught` only catches Rust panics—out-of-bounds raw pointer reads remain undefined behavior.

---

## References

### Uses / Redirects To
- [FFI Index](README.md) — Parent FFI specification index.
- [ABI Contract](abi_contract.md) — Defines the 16-byte `SolixCValue` and `SolixVmContext` layouts mirrored by `solix-ffi`.
- [Native Loader](native_loader.md) — Probes and invokes the `solix_register_natives` symbol generated by `solix_export!`.
- [Host Callbacks](host_callbacks.md) — Documents how `invoke_caught` and `invoke_c_native` cooperate to raise `R0015` traps.
- [Native Registry](../execution/native_registry.md) — Runtime symbol table that stores functions registered by `solix_register_natives`.
- [Runtime Traps](../errors/runtime_traps.md) — Documents `R0015` (`NativeFunctionError`) triggered by `invoke_caught` and `set_error`.

### Used By / Referenced From
- [FFI Index](README.md) — Parent FFI group indexing the Rust SDK.
- [Native Rust Guide](../../../guide/17_native_rust.md) — Developer tutorial for building Rust `cdylib` plugins with `solix-ffi`.
