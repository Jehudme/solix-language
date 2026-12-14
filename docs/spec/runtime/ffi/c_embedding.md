# C/C++ Embedding Library (`embed/c` / `solix_embed.h`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`embed/c/include/solix_embed.h`](../../../../embed/c/include/solix_embed.h), [`embed/c/src/lib.rs`](../../../../embed/c/src/lib.rs), [`embed/c/CMakeLists.txt`](../../../../embed/c/CMakeLists.txt) |
| **Last Verified** | `2026-12-14` |

## Summary

The `embed/c` (`solix-embed`) crate builds a C-ABI `cdylib` and `staticlib` (`libsolix`) paired with the single header [`embed/c/include/solix_embed.h`](../../../../embed/c/include/solix_embed.h), enabling host applications in C11, C++17, Python, Zig, or C# to compile and execute Solix code in-process without spawning the CLI binary.

All host-facing handles are opaque (`SolixCompiler*`, `SolixVm*`), and every `extern "C"` entrypoint wraps its execution in `std::panic::catch_unwind(AssertUnwindSafe(...))`, converting any unexpected Rust panic into `SOLIX_EMBED_ERR_PANIC` (`4`) rather than unwinding across the C ABI boundary.

## Opaque Handles & ABI Versioning

- **Version Query:** `solix_embed_abi_version()` returns `SOLIX_EMBED_ABI_VERSION` (`1`).
- **`SolixVmOptions`:** Initialized with `solix_vm_options_default()`, carrying `abi_version`, `struct_size`, `heap_size` (`0` = default 64 MiB), `jit_mode` (`0` = off, `1` = tiered, `2` = eager), `cycle_collector` (`0` = off, `1` = on), and optional `entry_point`. `solix_vm_new` rejects mismatched `abi_version` or undersized `struct_size`.
- **Compiler Lifecycle:**
  - `solix_compiler_new()` / `solix_compiler_free(compiler)`
  - `solix_compiler_compile_source(compiler, source_name, source_code, out_bytes, out_len)` compiles source text into a `.slxb` byte buffer (released via `solix_free_buffer(ptr, len)`).
  - `solix_compiler_last_error(compiler)` returns diagnostic text on `SOLIX_EMBED_ERR_COMPILE`.
- **VM Lifecycle & Host Callbacks:**
  - `solix_vm_new(options, err_buf, err_cap)` / `solix_vm_free(vm)`
  - `solix_vm_register_native(vm, symbol, callback)` registers `SolixNativeFunctionPtr` host callbacks before `solix_vm_load_slxb`.
  - `solix_vm_load_slxb(vm, bytes, len)` decodes `.slxb` and initializes the `VirtualMachine`.
  - `solix_vm_run(vm, out_result)` and `solix_vm_invoke(vm, symbol, args, arg_count, out_result)` execute entrypoints or named functions using [`SolixCValue`](abi_contract.md).
  - `solix_vm_last_error(vm)` returns runtime or loader error messages.

## C11 Host Callback Example

```c
#include "solix_embed.h"

static SolixCValue host_add(
    void* vm_context,
    const SolixCValue* args,
    uint32_t arg_count,
    SolixCValue* out_error
) {
    (void)vm_context;
    (void)out_error;
    if (arg_count != 2) return solix_cvalue_null();
    return solix_cvalue_i32(solix_cvalue_as_i32(args[0]) + solix_cvalue_as_i32(args[1]));
}
```

---

## References

### Uses / Redirects To
- [ABI Contract](abi_contract.md) — Shared 16-byte `SolixCValue` layout and `SolixVmContext` ABI contract.
- [C/C++ FFI SDK](c_sdk.md) — `solix_ffi.h` value constructors, extractors, and native callback helpers.

### Used By / Referenced From
- [Native FFI Interoperability Index](README.md) — Category overview of Solix FFI and embedding interfaces.
