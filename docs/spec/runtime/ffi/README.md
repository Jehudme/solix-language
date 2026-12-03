# Native FFI Interoperability Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/native/`](../../../../../crates/solix-runtime/src/native/), [`ffi/`](../../../../../ffi/) |
| **Last Verified** | `2026-12-03` |

## Summary
Defines the C-ABI `SolixCValue` / `SolixVmContext` contract, shared library loader, host VM callbacks, and official C/C++ and Rust plugin SDKs.

## FFI Specifications

| Spec | Focus |
| :--- | :--- |
| [ABI Contract](abi_contract.md) | `SolixCValue`, `SolixVmContext` magic & `SOLIX_ARRAY_TAG_*` |
| [Native Library Loader](native_loader.md) | `SharedLibraryLoader`, `__native_` prefix & `solix_register_natives` |
| [Host Callbacks](host_callbacks.md) | Function pointers (`FnPtr`) invoked back from native code |
| [C/C++ FFI SDK](c_sdk.md) | `ffi/c/include/solix_ffi.h` & all 29 `solix_vm_*` helpers |
| [Rust FFI SDK](rust_sdk.md) | `solix-ffi` safe wrappers & `solix_export!` macro |

---

## References

### Uses / Redirects To
- [ABI Contract](abi_contract.md) — Stable binary layout across C and Rust.
- [Native Loader](native_loader.md) — Dynamic `.so`/`.dylib`/`.dll` discovery and binding.
- [Host Callbacks](host_callbacks.md) — Calling Solix closures/functions from native extensions.
- [C/C++ FFI SDK](c_sdk.md) — `solix_ffi.h` header helpers (`solix_vm_*`).
- [Rust FFI SDK](rust_sdk.md) — `solix-ffi` Cargo SDK.

### Used By / Referenced From
- [Runtime Index](../README.md) — Parent runtime tree.
- [Native Modifier](../../language/modifiers/native.md) — `native` method syntax.
- [Solixlib Native Companion](../../solixlib/packaging/native_companion.md) — `__native_solixlib` consumer.
- [Native Builders](../../compilation/bundling/native_builders.md) — Packaging native plugins into `.slxp`.
- [FFI CI Runner](../../cicd/verification/ffi_runner.md) — Executes C/C++/Rust FFI test suite.
- [Native Rust Guide](../../../guide/11_native_rust.md) — Rust extension tutorial.
- [Native C Guide](../../../guide/12_native_c.md) — C extension tutorial.
