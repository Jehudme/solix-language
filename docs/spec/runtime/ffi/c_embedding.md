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
- **`SolixVmOptions`:** Initialized with `solix_vm_options_default()`, carrying `abi_version`, `struct_size`, `heap_size` (`0` = binary hint or default 64 MiB; non-zero overrides binary hints via `with_heap_size`), `jit_mode` (`0` = off, `1` = tiered, `2` = eager), `cycle_collector` (`0` = off, `1` = on), optional `entry_point`, and backward-compatibly appended `struct_size`-gated fields: `thread_mode` (`0` = binary default, `1` = os, `2` = fiber), `entry_thread_mode` (`0` = default fiber, `1` = os, `2` = fiber), `instruction_budget` (`0` = unlimited), `rate_limit` (ops/sec, `0` = binary hint or unlimited), `controllable` (`0` = off, `1` = enable `RuntimeController`), and `disable_verify_checksums` (`0` = verify checksums by default, `1` = opt out of dependency checksum verification). Replacing the trailing reserved `uint32_t` keeps `SOLIX_EMBED_ABI_VERSION` at `1` and preserves `sizeof(SolixVmOptions)`. `solix_vm_new` rejects mismatched `abi_version` or `struct_size` smaller than the v1 prefix.
- **`SolixCompileOptions`:** Initialized with `solix_compile_options_default()`, carrying `abi_version`, `struct_size`, `jit_mode`, `thread_mode` (`0` = os, `1` = fiber), `heap_size` (recommended hint, `0` = unset), `rate_limit` (recommended ops/sec hint, `0` = unset), `debug_symbols`, `optimization_level` (`0..=3`), `target_kind` (`0` = library, `1` = executable), `strip_dead_code`, optional `entry_point`, and optional `package_name`.
- **Compiler Lifecycle:**
  - `solix_compiler_new()` / `solix_compiler_free(compiler)`
  - `solix_compiler_compile_source(compiler, source_name, source_code, out_bytes, out_len)` compiles source text into a `.slxb` byte buffer (released via `solix_free_buffer(ptr, len)`).
  - `solix_compiler_compile_source_with_options(compiler, source_name, source_code, options, out_bytes, out_len)` compiles source text using explicit `SolixCompileOptions` (or defaults when `options` is `NULL`).
  - `solix_compiler_last_error(compiler)` returns diagnostic text on `SOLIX_EMBED_ERR_COMPILE`.
- **VM Lifecycle, Metering & Host Callbacks:**
  - `solix_vm_new(options, err_buf, err_cap)` / `solix_vm_free(vm)`
  - `solix_vm_register_native(vm, symbol, callback)` registers `SolixNativeFunctionPtr` host callbacks before `solix_vm_load_slxb`.
  - `solix_vm_load_slxb(vm, bytes, len)` decodes `.slxb` and initializes the `VirtualMachine`.
  - `solix_vm_run(vm, out_result)` and `solix_vm_invoke(vm, symbol, args, arg_count, out_result)` execute entrypoints or named functions using [`SolixCValue`](abi_contract.md).
  - `solix_vm_executed_instructions(vm)` returns the total bytecode instructions executed when metering is enabled.
  - `solix_vm_remaining_instruction_budget(vm, out_has_budget)` returns the remaining instruction budget (setting `*out_has_budget` when non-NULL).
  - `solix_vm_last_error(vm)` returns runtime or loader error messages.
- **Managed Runtime Snapshot / Restore (ABI v1 compatible):**
  - `solix_managed_snapshot(runtime, out_bytes, out_len)` serializes a **paused** `SolixManagedRuntime` into a self-contained, versioned (`SNAPSHOT_VERSION = 1`), SHA-256-checksummed byte buffer (`SLXSNAP\0` magic). Captures loaded `.slxb` binaries, runtime options, controller state (executed instructions, budget, rate limit, heap usage), sparse 4 KB heap pages & ARC metadata (`freed_bits`, free list, weak tracker), statics, register stack, call frames (exact `pc`, locals, closures), and stdout. Fails with `SOLIX_EMBED_ERR_RUNTIME` if the VM is not paused or has multiple concurrent threads/fibers or live shared libraries.
  - `solix_managed_snapshot_free(ptr, len)` releases a snapshot buffer returned by `solix_managed_snapshot` (safe with `NULL` / `0`).
  - `solix_managed_restore(snapshot_bytes, snapshot_len, err_buf, err_cap)` validates magic, version, bounds, trailing bytes, SHA-256 checksum, and frame invariants, returning a `SolixManagedRuntime*` in `SOLIX_LIFECYCLE_PAUSED` state with restored controller metrics.
  - **Restore & Resume Lifecycle:**
    1. Pause the live VM via `solix_controller_pause` / `solix_controller_pause_timeout_ms`.
    2. Capture bytes via `solix_managed_snapshot(rt, &buf, &len)` and persist `buf[0..len]` if desired.
    3. Tear down the original runtime via `solix_managed_free(rt)`.
    4. Restore a paused runtime via `SolixManagedRuntime* rt2 = solix_managed_restore(buf, len, err, sizeof(err))`.
    5. Re-register required host native callbacks via `solix_managed_register_native(rt2, symbol, cb)` while paused (native function pointers are never serialized).
    6. Call `solix_managed_start(rt2)` and `solix_controller_resume(ctrl2)` (in either order), then `solix_managed_wait(rt2, &result)` to continue from the exact paused instruction.

### Suspendable Native Callbacks and `native_payloads`

Embedding hosts may register blocking native functions that cooperate with host pause/snapshot requests without stalling `solix_controller_pause`:

- `solix_managed_register_native_suspendable(runtime, symbol, work_callback, on_pause, on_resume, user_data)`: Registers a callback dispatched via `run_blocking_suspendable`. `work_callback` runs on the blocking worker pool with `vm_ctx == NULL`. When pause or snapshot is requested, `on_pause(user_data, thread_id, call_depth, out_payload, out_cap)` writes serialized state bytes into `out_payload` (returning the required byte length; returning more than `out_cap` triggers one resize retry). On resume (in-memory or after `solix_managed_restore`), `on_resume(user_data, thread_id, call_depth, payload, payload_len, out_error)` executes on the blocking pool with the exact persisted bytes.
- `solix_managed_set_native_payload(runtime, thread_id, call_depth, payload, payload_len)`: Writes a payload entry onto a paused/restored `SolixManagedRuntime` prior to `solix_managed_start`.
- `solix_managed_take_native_payload(runtime, thread_id, call_depth, out_bytes, out_len)`: Reads and removes a saved payload entry from a paused/restored `SolixManagedRuntime`. Free returned buffers with `solix_free_buffer(*out_bytes, *out_len)`.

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
- [ABI Contract](abi_contract.md): Shared 16-byte `SolixCValue` layout and `SolixVmContext` ABI contract.
- [C/C++ FFI SDK](c_sdk.md): `solix_ffi.h` value constructors, extractors, and native callback helpers.

### Used By / Referenced From
- [Native FFI Interoperability Index](README.md): Category overview of Solix FFI and embedding interfaces.
