# Native Companion Library (`__native_solixlib`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/natives/solixlib_native/Cargo.toml`](../../../../libraries/solixlib/natives/solixlib_native/Cargo.toml), [`libraries/solixlib/natives/solixlib_native/src/lib.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/lib.rs), [`libraries/solixlib/natives/solixlib_native/Cross.toml`](../../../../libraries/solixlib/natives/solixlib_native/Cross.toml) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solixlib_native` crate (architecturally designated `__native_solixlib`) is the Rust native companion library that backs operating-system, codec, cryptographic, networking, and formatting primitives for `solixlib`. Located at [`libraries/solixlib/natives/solixlib_native/`](../../../../libraries/solixlib/natives/solixlib_native/), it is configured as an isolated Cargo workspace (`version = "2.0.0"`, `edition = "2021"`) producing both `cdylib` and `rlib` targets so the Solix VM can load it dynamically at runtime while Rust integration tests can link against it statically.

Pure Solix wrapper classes across `solixlib` perform argument null checks, range validation, and exception construction in portable `.slxb` bytecode, then delegate low-level host operations through `private static native` methods. At runtime, `SharedLibraryLoader` loads the platform shared library (`libsolixlib_native.so`, `libsolixlib_native.dylib`, or `solixlib_native.dll`) and invokes its exported `solix_register_natives` C-ABI initializer to bind native function pointers across nine implementation modules.

Crossing the C-ABI boundary uses two stable `#[repr(C)]` structures defined in [`libraries/solixlib/natives/solixlib_native/src/lib.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/lib.rs): `SolixCValue` for tagged arguments and return values, and `SolixVmContext` for guarded callbacks into the guest heap and VM telemetry. Native entrypoints validate the context magic sentinel, isolate panics, and report fatal native failures back through `out_error` so foreign unwinding never corrupts the VM stack.

> [!CAUTION]
> Every native C-ABI entrypoint receives raw pointers (`vm_context: *mut c_void`, `args: *const SolixCValue`, `out_error: *mut SolixCValue`). Native implementations must validate `SOLIX_VM_CONTEXT_MAGIC` (`0x534F_4C49_5856_4D43`) and pointer alignment via `validate_vm_context`, wrap fallible external crate calls in `std::panic::catch_unwind`, and never unwind across `extern "C"` frames. For VM-side loader and ABI enforcement, see [Native Loader](../../runtime/ffi/native_loader.md) and [FFI ABI Contract](../../runtime/ffi/abi_contract.md).

## Crate Isolation, Dependencies, and Cross-Compilation

The [`Cargo.toml`](../../../../libraries/solixlib/natives/solixlib_native/Cargo.toml) manifest declares an empty `[workspace]` table so `solixlib_native` never inherits or conflicts with the root `solix` toolchain Cargo workspace, while `.cargo/config.toml` redirects Cargo build artifacts into `../../build/.cache/cargo`. The crate specifies `crate-type = ["cdylib", "rlib"]` and depends on `flate2` (`1.1.11`) for gzip/zlib/deflate streams and `serde_json` (`1.0.154`) for RFC-8259 JSON parsing and pointer queries.

Whereas user-authored native extensions typically rely on `__native_<name>` auto-discovery, `libraries/solixlib/manifest.yaml` binds its companion explicitly via `natives.solixlib_native` in both `release` and `debug` profiles. In `release`, `docker: true` enables multi-target cross-compilation driven by [`Cross.toml`](../../../../libraries/solixlib/natives/solixlib_native/Cross.toml), which maps five target triples to container images: `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, and `x86_64-pc-windows-gnu` via `ghcr.io/cross-rs/<triple>:edge`, and `x86_64-apple-darwin` and `aarch64-apple-darwin` via `solix/apple-darwin-cross:15.5-ubuntu`.

## `SolixCValue` ABI, `SolixVmContext`, and `solix_register_natives`

Every `private static native` call passes `SolixCValue` values (`tag: u32`, `flags: u32`, `payload: u64`) representing seven ABI variants: `0 = Null`, `1 = Bool`, `2 = I32`, `3 = I64`, `4 = F64`, `5 = Ref`, and `6 = FnPtr`. Alongside argument arrays, the VM passes `*mut c_void` pointing to `SolixVmContext`, which begins with `magic: u64` (`SOLIX_VM_CONTEXT_MAGIC = 0x534F_4C49_5856_4D43`) and `vm_ptr: *mut c_void`, followed by function pointers for reading guest bytes (`read_bytes`), allocating guest strings, `char[]`, `int8[]`, typed arrays, and objects (`alloc_string`, `alloc_chars`, `alloc_byte_array`, `alloc_array`, `alloc_object`), manipulating fields and array slots, querying `get_vm_metric`, and controlling cycle collection (`collect_cycles`, `set_cycle_threshold`).

At library initialization, the VM calls the exported `#[unsafe(no_mangle)] pub unsafe extern "C" fn solix_register_natives(collector_context, register_callback)`. After checking that `register_callback` is `Some` and `collector_context` is non-null, `solix_register_natives` invokes nine module registrars: `console_io`, `fs_path`, `string_prim`, `math_time`, `sys_process`, `crypto`, `json_bridge`, `compress_bridge`, and `net_bridge`. Each native function is registered through `register_symbol_variants` across multiple normalized symbol aliases (such as `Gzip_native_compress`, `solix_compress_Gzip_native_compress`, and `Gzip::native_compress`) so dispatch succeeds uniformly across imported aliases and direct static calls.

## Error Propagation (`set_native_error` vs Guest Exceptions)

Failure handling splits cleanly between managed `.slx` wrappers and `solixlib_native` C callbacks. When a pure Solix method detects a precondition violation—such as `File::resolve_mount_path` rejecting a `mount://` write inside an `.slxpac` container (`[E0330]`), `JsonValue::parse` receiving `null` (`[E0332]`), or `HttpClient` rejecting an `https://` URL (`[E0333]`)—it executes a guest `throw` instruction carrying a typed `Exception` subclass catchable by user `try`/`catch` blocks.

Conversely, when an unrecoverable failure occurs inside `solixlib_native`—such as malformed format syntax in `string_prim.rs` (`[E0331]`), `serde_json` syntax errors in `json_bridge.rs` (`[E0332]`), socket I/O failures in `net_bridge.rs` (`[E0333]`), or corrupt compressed payloads in `compress_bridge.rs` (`[E0334]`)—the native function calls `set_native_error(vm_context, out_error, message)`. That helper allocates a guest `string` on the VM heap and stores its reference in `*out_error`, causing `invoke_c_native` in `solix-runtime` to raise `RuntimeError::NativeFunctionError` (`R0015`).

## Usage Example

Standard-library callers interact only with pure Solix classes; native bridge marshaling, guest heap allocation via `SolixVmContext`, and symbol registration occur transparently:

```solix
package native_bridge_demo;

import solix.compress.Gzip;
import solix.core.String;
import solix.io.Console;

public class Main {
    public static int32 main() {
        String source_text = new String("Deterministic Solixlib native compression");
        int8[] compressed_bytes = Gzip::compress(source_text.to_utf8_bytes());
        int8[] restored_bytes = Gzip::decompress(compressed_bytes);
        String restored_text = String::from_utf8_bytes(restored_bytes);
        Console::println("Restored payload: " + restored_text);
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Packaging Index](README.md) — Parent category overview for `solixlib` packaging and native companion artifacts.
- [Solixlib Package & Root Manifest Layout](layout.md) — Defines `natives.solixlib_native` inside `manifest.yaml` and `bin/<triple>/` staging.
- [Stdlib Errors (`E0330`–`E0334`)](../errors/stdlib_errors.md) — Documents all structured diagnostic codes emitted by `solixlib` and `solixlib_native`.
- [Native Loader](../../runtime/ffi/native_loader.md) — Specifies `SharedLibraryLoader`, SHA-256 verification, and `solix_register_natives` invocation.
- [FFI ABI Contract](../../runtime/ffi/abi_contract.md) — Specifies VM-side `SolixCValue`, `SolixVmContext`, and `invoke_c_native` dispatch.
- [Native Builders](../../compilation/bundling/native_builders.md) — Specifies how `solix build` invokes Cargo and `cross` for `natives` entries.

### Used By / Referenced From
- [Packaging Index](README.md) — Indexes this specification as the `__native_solixlib` companion contract.
- [Solixlib Architecture](../../../architecture/solixlib.md) — Delegates crate layout, `SolixCValue` ABI, and `solix_register_natives` details here.
- [Gzip Compression](../compress/gzip.md) — References `compress_bridge.rs` (`flate2`) backing for `Gzip::compress` and `Gzip::decompress`.
- [JsonValue](../json/json_value.md) — References `json_bridge.rs` (`serde_json`) backing for JSON parsing and pointer queries.
