# Native FFI Interoperability Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/native/`](../../../../crates/solix-runtime/src/native/), [`ffi/`](../../../../ffi/), [`crates/solix-ffi/`](../../../../crates/solix-ffi/), [`embed/c/`](../../../../embed/c/) |
| **Last Verified** | `2026-12-23` |

## Summary

The Solix Native Foreign Function Interface (FFI) subsystem bridges managed Solix bytecode execution with ahead-of-time compiled C11, C++17, and Rust shared libraries. Because the `VirtualMachine` executes inside a deterministic Automatic Reference Counting (ARC) heap with 64-bit register windows and tagged runtime values, foreign extensions cannot directly dereference guest pointers or mutate VM registers without violating memory safety and reference-count invariants. To preserve isolation while supporting high-throughput native extensions (such as graphics bindings, cryptographic primitives, and `__native_solixlib`), Solix routes all foreign calls through a stable 16-byte C-ABI value envelope and an explicit function-pointer table.

At load time, the runtime discovers platform-matched shared libraries packaged under `bin/<target_triple>/` or supplied via `RuntimeOptions::native_libraries`, verifies SHA-256 digests against `native_library_checksums` when verification is enabled, and binds exported symbols into `NativeRegistry`. Every foreign invocation marshals guest `Value` operands into `SolixCValue` slots, passes a validated `SolixVmContext` table containing host heap and field accessors, and wraps the foreign call inside a `std::panic::catch_unwind` boundary so Rust panics or explicit `out_error` signals convert cleanly into `R0015` (`NativeFunctionError`) traps instead of unwinding across C frames. For hot JIT call sites, `NativeRegistry` also supports `register_unboxed_c` (`UnboxedNativeSignature` / `UnboxedAbiType`, including scalars, `UnboxedAbiType::Ref` handles, `takes_vm_ctx`, `passes_this_ref` / `is_instance` uniform `(vm_ctx, this_ref, ...args...)` C-ABI, and `solix_register_unboxed_natives` batch loading for `solix-ffi` / `solix_ffi.h`) for direct `call_indirect` dispatch up to `MAX_JIT_CALL_ARGS` (including `TailCallDirect` and `emit_trap_return_check`) without `SolixCValue` boxing, alongside direct `NativeCallback::CAbi` calls using a persistent `SolixVmContext` cached on `JitContext`.

> [!IMPORTANT]
> The FFI boundary enforces `#![deny(unsafe_op_in_unsafe_fn)]` inside `crates/solix-runtime/src/native/` while keeping value marshaling in `crates/solix-ffi/src/value.rs` under `#![forbid(unsafe_code)]`. Native authors targeting C11/C++17 consume the single-header [C/C++ FFI SDK](c_sdk.md), Rust authors consume the zero-dependency `solix-ffi` crate documented in the [Rust FFI SDK](rust_sdk.md), and host applications embedding Solix in-process consume [C/C++ Embedding Library](c_embedding.md).

## FFI Specifications

| Spec | Focus | Scope |
| :--- | :--- | :--- |
| [ABI Contract](abi_contract.md) | `SolixCValue` layout, `SolixVmContext` magic, `SOLIX_ARRAY_TAG_*` & class VTable resolution | `crates/solix-runtime/src/native/ffi.rs`, `crates/solix-ffi/src/context.rs` |
| [Native Library Loader](native_loader.md) | `SharedLibraryLoader`, `__native_` filtering, `native_library_checksums` (`R0025`) & `solix_register_natives` | `crates/solix-runtime/src/native/ffi.rs`, `crates/solix-runtime/src/context.rs` |
| [Host Callbacks](host_callbacks.md) | `NativeCallback` dispatch, `invoke_c_native`, `catch_unwind` boundaries & `FnPtr` representation (`R0015`) | `crates/solix-runtime/src/native/ffi.rs`, `crates/solix-runtime/src/native/registry.rs` |
| [C/C++ FFI SDK](c_sdk.md) | `ffi/c/include/solix_ffi.h`, CMake `solix::ffi` target & all 29 `solix_vm_*` helpers | `ffi/c/include/solix_ffi.h`, `ffi/c/CMakeLists.txt` |
| [Rust FFI SDK](rust_sdk.md) | `solix-ffi` safe wrappers, `NativeRegistry`, `invoke_caught` & `solix_export!` macro | `crates/solix-ffi/src/lib.rs`, `crates/solix-ffi/src/registry.rs`, `crates/solix-ffi/src/value.rs` |
| [C/C++ Embedding Library](c_embedding.md) | `embed/c/include/solix_embed.h`, `SolixCompiler*`, `SolixVm*` & panic-safe host embedding | `embed/c/include/solix_embed.h`, `embed/c/src/lib.rs` |

---

## References

### Uses / Redirects To
- [ABI Contract](abi_contract.md) — Specifies the 16-byte `SolixCValue` tagged union, `SOLIX_VM_CONTEXT_MAGIC` validation, and `SolixVmContext` vtable layout shared by C and Rust.
- [Native Library Loader](native_loader.md) — Details dynamic `.so`/`.dylib`/`.dll` discovery, per-binary ownership & SHA-256 tamper verification (`native_library_owners`), and automatic per-binary `NativeRegistry` scoping for `solix_register_natives` callbacks (no manual hashes required in native code).
- [Host Callbacks](host_callbacks.md) — Explains `invoke_c_native`, `std::panic::catch_unwind` unwinding guards, `out_error` propagation, `Value::FnPtr` marshaling (with `sync_builtins` `FieldRepr::Bool` accepting JIT `Value::I32`/`Value::I64` booleans), and `reflect_builtins` (`__solix_reflect_*` attribute queries and exception propagation from `__solix_reflect_invoke_static` via `pending_jit_exception`).
- [C/C++ FFI SDK](c_sdk.md) — Documents `solix_ffi.h` constructors, registration macros, CMake integration, and all 29 exported `solix_vm_*` runtime bridge helpers.
- [Rust FFI SDK](rust_sdk.md) — Covers the `solix-ffi` crate's safe wrappers, `SolixVmContext::validate`, `invoke_caught`, and `solix_export!` trampoline generation.
- [C/C++ Embedding Library](c_embedding.md) — Documents `solix_embed.h`, opaque `SolixCompiler*`/`SolixVm*` handles, and panic-safe C/C++ embedding.

### Used By / Referenced From
- [Runtime Index](../README.md) — Parent runtime specification directory organizing loader, execution, memory, FFI, embedding, and error contracts (including `__solix_reflect_*` native builtins in `reflect_builtins.rs`).
- [Native Modifier](../../language/modifiers/native.md) — Language-level `native` method modifier syntax and compile-time binding rules that lower to FFI calls.
- [Native Builders](../../compilation/bundling/native_builders.md) — Toolchain and bundler rules for compiling and packaging native shared libraries into `.slxp` archives.
- [FFI CI Runner](../../cicd/verification/ffi_runner.md) — Continuous integration workflow validating C11, C++17, and Rust FFI parity and ABI invariants.
- [Native Rust Guide](../../../guide/11_native_rust.md) — Step-by-step developer tutorial for authoring a Rust `cdylib` plugin with `solix-ffi`.
- [Native C Guide](../../../guide/12_native_c.md) — Step-by-step developer tutorial for authoring a C11/C++17 plugin with `solix_ffi.h`.
