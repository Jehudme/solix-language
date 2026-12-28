# C/C++ FFI SDK (`solix::ffi` / `solix_ffi.h`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`ffi/c/include/solix_ffi.h`](../../../../ffi/c/include/solix_ffi.h), [`ffi/c/CMakeLists.txt`](../../../../ffi/c/CMakeLists.txt), [`crates/solix-runtime/src/native/ffi.rs`](../../../../crates/solix-runtime/src/native/ffi.rs) |
| **Last Verified** | `2026-12-05` |

## Summary

The C/C++ FFI SDK (`SOLIX_FFI_VERSION` `"3.13.2"`) is a single-header C11 and C++17 interface library (`ffi/c/include/solix_ffi.h`) exposed via the CMake `INTERFACE` target `solix::ffi` (`solix_ffi`). It gives C and C++ native extensions binary-exact `SolixCValue` constructors and extractors, `SolixVmContext` sentinel validation, symbol-registration macros (`SOLIX_REGISTER_MODULE` and `SOLIX_EXPORT_NATIVES_BEGIN` / `SOLIX_EXPORT_NATIVE` / `SOLIX_EXPORT_NATIVES_END`), and 29 null-safe `static inline` `solix_vm_*` wrappers over the host runtime's C-ABI bridge.

Because `solix_ffi.h` wraps every `SolixVmContext` function pointer in a `static inline` helper that checks `ctx != NULL`, verifies `abi_version == SOLIX_FFI_ABI_VERSION` and `struct_size >= sizeof(SolixVmContext)` via `solix_vm_context_from_ptr`, and guards against zero guest addresses (`0`), C and C++ plugin authors avoid raw vtable indexing errors and unaligned layout bugs. At compile time, `solix_ffi.h` enforces `_Static_assert` (C11) or `static_assert` (C++17) invariants verifying `sizeof(SolixCValue) == 16` and exact byte offsets (`tag` at `0`, `flags` at `4`, `payload` at `8`), guaranteeing ABI parity with [ABI Contract](abi_contract.md), while `ffi/c/tests/test_c_ffi.c` verifies the `SolixVmContext` layout (`sizeof(uint64_t) * 2 + sizeof(void*) * 31`, including `abi_version`, `struct_size`, `is_stop_requested`, `is_fiber_mode`, `fiber_yield`, `fiber_sleep_ms`, and `run_blocking`).

> [!IMPORTANT]
> C/C++ native libraries compile as shared libraries prefixed `__native_<name>` (or `lib__native_<name>`) and link against `solix::ffi` via `ffi/c/CMakeLists.txt` so [Native Library Loader](native_loader.md) discovers them automatically under `bin/<target_triple>/`.

## CMake Target & Compiler Compliance

`ffi/c/CMakeLists.txt` defines `solix_ffi` as an `INTERFACE` library aliased as `solix::ffi` that exports `ffi/c/include` and defines `SOLIX_FFI_SDK_VERSION="3.13.2"`. When `SOLIX_FFI_BUILD_TESTS` is enabled (or when `solix_ffi` is the top-level CMake project), CTest compiles `tests/test_c_ffi.c` with strict C11 (`C_STANDARD 11`, `C_EXTENSIONS OFF`) and `tests/test_cpp_ffi.cpp` with strict C++17 (`CXX_STANDARD 17`, `CXX_EXTENSIONS OFF`), enforcing `-Wall -Wextra -Werror` (or `/W4 /WX` on MSVC).

For symbol visibility across platforms, `solix_ffi.h` defines `SOLIX_FFI_EXPORT` as `__declspec(dllexport)` on Windows (`_WIN32` / `__CYGWIN__`) and `__attribute__((visibility("default")))` on GCC and Clang, paired with `SOLIX_FFI_EXTERN_C` (`extern "C"` under C++) so exported entrypoints avoid C++ name mangling.

## `SolixCValue` Constructors, Extractors & Registration Macros

Plugin functions accept `(void* vm_context, const SolixCValue* arguments, uint32_t argument_count, SolixCValue* out_error)` (`SolixNativeFunctionPtr` / `NativeCFunctionPtr`) and construct or unpack 16-byte tagged values using inline helpers:

* **Constructors:** `solix_cvalue_null()`, `solix_cvalue_bool(bool)`, `solix_cvalue_i32(int32_t)` (sign-extended to 64 bits), `solix_cvalue_i64(int64_t)`, `solix_cvalue_f64(double)` (copied via `memcpy` to avoid strict-aliasing UB), `solix_cvalue_ref(uint32_t)`, and `solix_cvalue_fnptr(uint32_t)`.
* **Extractors & Predicates:** `solix_cvalue_is_null(SolixCValue)` (returns `true` for `SOLIX_TAG_NULL` or `SOLIX_TAG_REF` with `payload == 0`), `solix_cvalue_as_bool(SolixCValue)`, `solix_cvalue_as_i32(SolixCValue)`, `solix_cvalue_as_i64(SolixCValue)`, `solix_cvalue_as_f64(SolixCValue)`, `solix_cvalue_as_ref(SolixCValue)`, and `solix_cvalue_as_fnptr(SolixCValue)`.

To export symbols for [Native Library Loader](native_loader.md), plugins either declare a static `SolixNativeEntry[]` table and invoke `SOLIX_REGISTER_MODULE(table_array)` or use the imperative block macros `SOLIX_EXPORT_NATIVES_BEGIN()`, `SOLIX_EXPORT_NATIVE(symbol_name, fn_ptr)`, and `SOLIX_EXPORT_NATIVES_END()`. Both forms emit the `solix_register_natives(void* collector_context, SolixRegisterCallback register_callback)` entrypoint and guard against null host pointers before registering each `(symbol, function_pointer)` pair.

## Context Validation, String & Array `solix_vm_*` Helpers

Every native invocation begins by validating the opaque `vm_context` pointer with `solix_vm_context_from_ptr(raw_vm_context)`. This helper returns `NULL` if `raw_vm_context == NULL`, `ctx->magic != SOLIX_VM_CONTEXT_MAGIC` (`0x534F4C4958564D43`), or `ctx->vm_ptr == NULL`. Once validated, plugins read and allocate guest strings and arrays through the following helpers:

* **Guest Byte & String Access:** `solix_vm_read_bytes(ctx, source_address, out_buffer, capacity)` reads raw UTF-8 bytes from `BlockTag::String` via raw heap pointer copy (`SharedHeapBuffer::as_ptr`) or elements from array blocks (transcoding `char[]` Unicode scalar values where `type_tag == 12` and `element_size >= 4` into UTF-8) and returns the total byte length. `solix_vm_read_string_alloc(ctx, heap_address, out_length)` queries the length by passing `(NULL, 0)`, allocates a NUL-terminated buffer via `malloc(total_len + 1)`, and populates it; the caller owns the returned `char*` and must release it with `free()`.
* **String & Buffer Allocation:** `solix_vm_alloc_string_len(ctx, text, byte_count)` allocates a `BlockTag::String` on the guest ARC heap; `solix_vm_alloc_string(ctx, text)` computes `strlen(text)` (treating `NULL` as `""`) and delegates to `solix_vm_alloc_string_len`; `solix_vm_alloc_chars(ctx, text, char_count)` allocates a `BlockTag::ArrayPrimitive` `char[]` (`SOLIX_ARRAY_TAG_CHAR = 12`); and `solix_vm_alloc_byte_array(ctx, raw_bytes, byte_count)` allocates a compact `BlockTag::ArrayPrimitive` `int8[]` (`elem_size = 1`, `SOLIX_ARRAY_TAG_I8 = 1`) so primitive byte arrays bypass cycle-collector tracking and use 1 byte per element.
* **Typed Array Operations:** `solix_vm_alloc_array(ctx, element_count, type_tag)` allocates an `ArrayRef` using `SOLIX_ARRAY_TAG_*` constants (`1`..`13`). `solix_vm_array_len(ctx, array_address)` returns the element count (or string byte length). `solix_vm_array_get_u64(ctx, array_address, element_index)` and `solix_vm_array_set_u64(ctx, array_address, element_index, raw_value)` read and write 64-bit element slots (automatically normalizing `float32[]` where `type_tag == 9`).

## Object Allocation, Field Access & Runtime Control Helpers

To instantiate and mutate Solix class instances from C or C++, plugins resolve the runtime class VTable via `solix_vm_get_class_vtable_id(ctx, class_name)` (which searches the active frame's `binary_id` first before falling back to `all_classes`) and allocate the instance with `solix_vm_alloc_object(ctx, class_vtable_id, field_count)`. Object fields can then be read or written using explicit index, explicit byte-offset, or legacy polymorphic helpers.

> [!TIP]
> `solix_vm_get_field_i32` and `solix_vm_set_field_i32` strictly interpret their parameter as a 0-based `field_index` (delegating to `*_by_index`). `solix_vm_read_field_u64` and `solix_vm_write_field_u64` strictly interpret their parameter as a payload byte offset (delegating to `*_by_offset`). Prefer the explicit `*_by_index` and `*_by_offset` variants for clarity.

```c
/* Prefer explicit index vs. byte-offset helpers (fields start at +8 after the vtable_id header): */
int32_t field_by_idx = solix_vm_get_field_i32_by_index(ctx, obj_addr, 0U);    /* 0-based sorted field index */
int32_t field_by_off = solix_vm_get_field_i32_by_offset(ctx, obj_addr, 8U);   /* explicit payload byte offset */
solix_vm_set_field_i32_by_index(ctx, obj_addr, 9U, 42);                       /* safe for classes with >= 8 fields */
uint64_t wide_value  = solix_vm_read_field_u64_by_offset(ctx, obj_addr, 16U); /* explicit byte offset from payload */
solix_vm_write_field_u64_by_index(ctx, obj_addr, 10U, wide_value);            /* 0-based index, no threshold guess */
```

For runtime diagnostics, ARC cycle tuning, and exception propagation, `solix_ffi.h` exposes `solix_vm_get_metric(ctx, metric_id)` (evaluating VM metrics `0..=55`), `solix_vm_collect_cycles(ctx)` (triggering synchronous Bacon & Rajan cycle collection and returning reclaimed count), `solix_vm_set_cycle_threshold(ctx, threshold)` (clamped to `>= 1`), and `solix_vm_set_error(raw_vm_context, out_error, message)` (retaining/allocating a guest error string into `*out_error` with automatic host-side release on unwind, or falling back to `solix_cvalue_bool(false)` if heap allocation or context validation fails).

## End-to-End C11 Plugin & CMake Example

The following minimal C11 plugin (`greeter.c`) validates the VM context, reads a guest UTF-8 string into a heap-allocated C buffer, reports an error on invalid input, allocates a greeting string on the guest ARC heap, and exports its symbol table via `SOLIX_EXPORT_NATIVES_BEGIN`:

```c
#include <solix_ffi.h>
#include <stdio.h>

static SolixCValue native_greet(
    void* vm_context,
    const SolixCValue* arguments,
    uint32_t argument_count,
    SolixCValue* out_error
) {
    const SolixVmContext* ctx = solix_vm_context_from_ptr(vm_context);
    if (ctx == NULL || argument_count < 1U || arguments == NULL) {
        solix_vm_set_error(vm_context, out_error, "greet expects 1 string argument");
        return solix_cvalue_null();
    }
    size_t name_len = 0;
    char* guest_name = solix_vm_read_string_alloc(ctx, solix_cvalue_as_ref(arguments[0]), &name_len);
    if (guest_name == NULL) {
        solix_vm_set_error(vm_context, out_error, "invalid guest string reference");
        return solix_cvalue_null();
    }
    char greeting_buf[256];
    int written = snprintf(greeting_buf, sizeof(greeting_buf), "Hello, %.*s!", (int)name_len, guest_name);
    free(guest_name);
    uint32_t result_addr = solix_vm_alloc_string_len(ctx, greeting_buf, written > 0 ? (uint32_t)written : 0U);
    return solix_cvalue_ref(result_addr);
}

SOLIX_EXPORT_NATIVES_BEGIN()
    SOLIX_EXPORT_NATIVE("Greeter::greet", native_greet)
SOLIX_EXPORT_NATIVES_END()
```

Build the shared library with CMake by linking against `solix::ffi`:

```cmake
cmake_minimum_required(VERSION 3.20)
project(native_greeter LANGUAGES C)
add_subdirectory(path/to/solix/ffi/c solix_ffi_build)
add_library(__native_greeter SHARED greeter.c)
target_link_libraries(__native_greeter PRIVATE solix::ffi)
```

## Complete `solix_vm_*` Export & Helper Inventory (29)

All 29 `static inline` helpers declared in `ffi/c/include/solix_ffi.h` follow exact C11/C++17 prototypes:

| Helper Prototype | Kind | Contract Summary |
| :--- | :--- | :--- |
| `const SolixVmContext* solix_vm_context_from_ptr(void* raw_vm_context)` | Header Inline | Validates `magic == SOLIX_VM_CONTEXT_MAGIC` and non-null `vm_ptr`. |
| `uint32_t solix_vm_read_bytes(const SolixVmContext* ctx, uint32_t source_address, uint8_t* out_buffer, uint32_t capacity)` | Exported + Inline | Copies guest `String`, `char[]` (UTF-8 transcoded), or `int8[]` bytes into `out_buffer`. |
| `uint32_t solix_vm_alloc_string_len(const SolixVmContext* ctx, const char* text, uint32_t byte_count)` | Header Inline | Allocates a `BlockTag::String` of `byte_count` bytes on the guest ARC heap. |
| `uint32_t solix_vm_alloc_string(const SolixVmContext* ctx, const char* text)` | Exported + Inline | Allocates a `BlockTag::String` from a NUL-terminated C string (or `ptr, len` in Rust). |
| `char* solix_vm_read_string_alloc(const SolixVmContext* ctx, uint32_t heap_address, size_t* out_length)` | Header Inline | Heap-allocates a NUL-terminated C string via `malloc()`; caller must `free()`. |
| `uint32_t solix_vm_alloc_chars(const SolixVmContext* ctx, const char* text, uint32_t char_count)` | Exported + Inline | Allocates a `char[]` (`type_tag = 12`, `elem_size = 8`) from UTF-8 bytes. |
| `uint32_t solix_vm_alloc_byte_array(const SolixVmContext* ctx, const uint8_t* raw_bytes, uint32_t byte_count)` | Exported + Inline | Allocates a compact `int8[]` (`type_tag = 1`, `elem_size = 1`) from raw bytes. |
| `uint32_t solix_vm_alloc_array(const SolixVmContext* ctx, uint32_t element_count, uint8_t type_tag)` | Exported + Inline | Allocates an `ArrayRef` of `element_count` slots with `SOLIX_ARRAY_TAG_*`. |
| `uint32_t solix_vm_array_len(const SolixVmContext* ctx, uint32_t array_address)` | Exported + Inline | Returns element count of an `ArrayRef` or byte length of a `String`. |
| `uint64_t solix_vm_array_get_u64(const SolixVmContext* ctx, uint32_t array_address, uint32_t element_index)` | Exported + Inline | Reads an element at `element_index` as 64-bit bits (normalizing `float32[]`). |
| `void solix_vm_array_set_u64(const SolixVmContext* ctx, uint32_t array_address, uint32_t element_index, uint64_t raw_value)` | Exported + Inline | Writes 64-bit bits into an array element at `element_index`. |
| `uint32_t solix_vm_get_class_vtable_id(const SolixVmContext* ctx, const char* class_name)` | Exported + Inline | Resolves class `vtable_id` by qualified or simple name (active binary first). |
| `uint32_t solix_vm_alloc_object(const SolixVmContext* ctx, uint32_t class_vtable_id, uint32_t field_count)` | Exported + Inline | Allocates a `BlockTag::Object` with `class_vtable_id` and `field_count` slots. |
| `int32_t solix_vm_get_field_i32(const SolixVmContext* ctx, uint32_t object_address, uint32_t field_index)` | Exported + Inline | 32-bit signed field read by explicit 0-based `field_index` (delegates to `*_by_index`). |
| `void solix_vm_set_field_i32(const SolixVmContext* ctx, uint32_t object_address, uint32_t field_index, int32_t field_value)` | Exported + Inline | 32-bit signed field write by explicit 0-based `field_index` (delegates to `*_by_index`). |
| `uint64_t solix_vm_read_field_u64(const SolixVmContext* ctx, uint32_t object_address, uint32_t field_offset)` | Exported + Inline | 64-bit normalized field read by explicit `field_offset` (delegates to `*_by_offset`). |
| `void solix_vm_write_field_u64(const SolixVmContext* ctx, uint32_t object_address, uint32_t field_offset, uint64_t raw_value)` | Exported + Inline | 64-bit normalized field write by explicit `field_offset` (delegates to `*_by_offset`). |
| `int32_t solix_vm_get_field_i32_by_index(const SolixVmContext* ctx, uint32_t object_address, uint32_t field_index)` | Exported + Inline | Reads a 32-bit signed field by explicit 0-based `field_index`. |
| `void solix_vm_set_field_i32_by_index(const SolixVmContext* ctx, uint32_t object_address, uint32_t field_index, int32_t field_value)` | Exported + Inline | Writes a 32-bit signed field by explicit 0-based `field_index`. |
| `int32_t solix_vm_get_field_i32_by_offset(const SolixVmContext* ctx, uint32_t object_address, uint32_t byte_offset)` | Exported + Inline | Reads a 32-bit signed field by explicit `byte_offset`. |
| `void solix_vm_set_field_i32_by_offset(const SolixVmContext* ctx, uint32_t object_address, uint32_t byte_offset, int32_t field_value)` | Exported + Inline | Writes a 32-bit signed field by explicit `byte_offset`. |
| `uint64_t solix_vm_read_field_u64_by_index(const SolixVmContext* ctx, uint32_t object_address, uint32_t field_index)` | Exported + Inline | Reads a 64-bit (or width-normalized sub-64-bit) field by 0-based `field_index`. |
| `void solix_vm_write_field_u64_by_index(const SolixVmContext* ctx, uint32_t object_address, uint32_t field_index, uint64_t raw_value)` | Exported + Inline | Writes a 64-bit (or width-normalized sub-64-bit) field by 0-based `field_index`. |
| `uint64_t solix_vm_read_field_u64_by_offset(const SolixVmContext* ctx, uint32_t object_address, uint32_t byte_offset)` | Exported + Inline | Reads a 64-bit (or width-normalized sub-64-bit) field by `byte_offset`. |
| `void solix_vm_write_field_u64_by_offset(const SolixVmContext* ctx, uint32_t object_address, uint32_t byte_offset, uint64_t raw_value)` | Exported + Inline | Writes a 64-bit (or width-normalized sub-64-bit) field by `byte_offset`. |
| `uint64_t solix_vm_get_metric(const SolixVmContext* ctx, uint32_t metric_id)` | Exported + Inline | Evaluates a runtime execution or environment metric (`0..=55`). |
| `uint64_t solix_vm_collect_cycles(const SolixVmContext* ctx)` | Exported + Inline | Triggers synchronous Bacon & Rajan cycle collection and returns reclaimed count. |
| `void solix_vm_set_cycle_threshold(const SolixVmContext* ctx, uint32_t threshold)` | Exported + Inline | Sets the cycle collector candidate threshold (clamped to `>= 1`). |
| `bool solix_vm_is_stop_requested(const SolixVmContext* ctx)` | Exported | Returns `true` when the active Solix thread has a pending Stage 1 stop or Stage 2 abort request. |
| `int32_t solix_vm_is_fiber_mode(void* vm_context)` | Exported | Returns `1` when the active task is executing inside a `corosensei` stackful fiber, else `0`. |
| `void solix_vm_fiber_yield(void* vm_context)` | Exported | Cooperatively yields the active fiber back to its scheduler (or calls `thread::yield_now()` in OS mode). |
| `void solix_vm_fiber_sleep_ms(void* vm_context, uint64_t millis)` | Exported | Suspends the active fiber for `millis` ms (or sleeps the OS thread in OS mode). |
| `void solix_vm_run_blocking(const SolixVmContext* ctx, void (*work)(void* user_data), void* user_data)` | Exported + Inline | Runs a blocking OS call on the lazy worker pool while yielding the active fiber (inline with zero overhead in OS mode). `work` must not access `SolixVmContext` or VM heap memory. |
| `void solix_vm_set_error(void* raw_vm_context, SolixCValue* out_error, const char* message)` | Header Inline | Allocates a guest error string into `*out_error` (falls back to `false` bool tag). |

---

## References

### Uses / Redirects To
- [FFI Index](README.md): Parent FFI specification index.
- [Native Registry](../execution/native_registry.md): Resolves `solix.core` native built-ins, including generic-type-stripped monomorphized symbols via `NativeRegistry::resolve_symbol`.
- [ABI Contract](abi_contract.md): Specifies `SolixCValue`, `SolixVmContext`, and `SOLIX_ARRAY_TAG_*` layouts mirrored in `solix_ffi.h`.
- [Native Loader](native_loader.md): Discovers `__native_<name>` shared libraries and invokes `solix_register_natives`.
- [Host Callbacks](host_callbacks.md): Explains `out_error` propagation triggered by `solix_vm_set_error`.

### Used By / Referenced From
- [FFI Index](README.md): Parent FFI group indexing the C/C++ SDK.
- [Native C Guide](../../../guide/18_native_c.md): Step-by-step tutorial for building a C11/C++17 extension with `solix_ffi.h`.
- [FFI CI Runner](../../cicd/verification/ffi_runner.md): Executes C11 and C++17 `solix::ffi` test suites and `solix_vm_*` parity checks (aligned with `solix_ffi.h` `3.6.0`).
