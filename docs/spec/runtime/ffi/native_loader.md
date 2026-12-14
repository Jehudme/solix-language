# Dynamic Native Library Loader (`SharedLibraryLoader`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/native/ffi.rs`](../../../../crates/solix-runtime/src/native/ffi.rs), [`crates/solix-runtime/src/context.rs`](../../../../crates/solix-runtime/src/context.rs), [`crates/solix-common/src/project.rs`](../../../../crates/solix-common/src/project.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`SharedLibraryLoader` manages dynamic discovery, platform format validation, OS library loading via `libloading`, optional batch registration (`solix_register_natives`), and direct symbol probing for native shared libraries (`.so`, `.dylib`, `.dll`). When the Solix runtime initializes a `RuntimeContext` from `RuntimeOptions`, it must locate native plugins bundled inside `.slxp` archives under `bin/<target_triple>/` or passed explicitly via `options.native_libraries` without accidentally loading unrelated transitive C/C++ support libraries (such as `libglfw.so` or `glfw3.dll`) into the VM's native symbol table.

To achieve deterministic and tamper-resistant loading, `RuntimeContext::new` filters target-directory libraries by the `__native_` / `lib__native_` naming convention or explicit `dynamic_libraries` manifest declarations, verifies SHA-256 digests against `native_library_checksums` whenever `options.verify_checksums` is enabled, and holds all opened `libloading::Library` handles alive inside `LoadedSharedLibrary` (`Arc<libloading::Library>`) for the lifetime of the `RuntimeContext`. Any format mismatch, missing file, OS loader failure, or checksum mismatch aborts initialization cleanly with `R0022` (`SharedLibraryError`) or `R0025` (`NativeLibraryChecksumMismatch`).

> [!NOTE]
> For how `.slxp` packages compile and embed platform-specific native libraries into `bin/<target_triple>/`, see [Native Builders](../../compilation/bundling/native_builders.md).

## Platform Format Validation & Filtered Discovery

Before invoking `libloading::Library::new`, `SharedLibraryLoader::load_library` calls `validate_platform_library_path` to reject foreign binary extensions early. On Windows, `.so` and `.dylib` are rejected; on macOS, `.dll` and `.so` are rejected; on Linux and other Unix targets, `.dll` and `.dylib` are rejected. Any foreign extension or missing file returns `RuntimeError::SharedLibraryError` (`R0022`).

When scanning a target directory (`load_directory_filtered`) or filtering `options.native_libraries` inside `RuntimeContext::new` (specifically when a library's parent directory name contains `-`, indicating a `bin/<target_triple>/` directory), the loader applies a strict inclusion filter. Only files whose extension is `.so`, `.dll`, or `.dylib` (case-insensitive) and that satisfy either `is_solix_native_module_name(file_name)` (`__native_*` or `lib__native_*` after stripping `lib` and the shared library extension) or `matches_declared_dynamic_library(file_name, declared_lib)` against `binary_program.dynamic_libraries` are loaded. Unlisted transitive support libraries remain on disk for the OS dynamic linker to resolve via `RPATH`/`PATH` without polluting Solix symbol resolution.

## SHA-256 Tamper Verification (`R0025`)

When `options.verify_checksums` is `true`, `RuntimeContext::new` checks each candidate library against the `native_library_checksums` map embedded in the loaded `BinaryProgram`s before `SharedLibraryLoader::load_library` opens the file with `dlopen`/`LoadLibrary`. It resolves the expected digest via `solix_common::project::resolve_expected_native_checksum` and computes the actual SHA-256 digest of the file on disk via `solix_common::hash::sha256_file`.

> [!WARNING]
> If the computed SHA-256 digest differs from the expected digest in `native_library_checksums`, `RuntimeContext::new` immediately aborts with `RuntimeError::NativeLibraryChecksumMismatch` (`R0025`) before any native initialization code or `DllMain`/`.init_array` constructor can execute.

## `solix_register_natives` Hook & Direct Symbol Probing

Once `libloading::Library::new` opens the shared library, `SharedLibraryLoader::load_library` probes for the optional C-ABI batch registration entrypoint `solix_register_natives` (`SolixRegisterNativesHook`). If exported, the loader invokes `init_hook(collector_ptr, collect_registration_callback)`, passing a host-allocated `Vec<(String, NativeCFunctionPtr)>` as `collector_context`. Each call to `collect_registration_callback` converts the null-terminated C string `symbol_ptr` and appends `(symbol_string, function_ptr)` to `registered_functions`, which `RuntimeContext::new` registers into `NativeRegistry` via `register_c`. At invocation time, `invoke_c_native` stamps `SOLIX_VM_CONTEXT_MAGIC`, `SOLIX_FFI_ABI_VERSION`, and `sizeof(SolixVmContext)` into the stack-allocated `SolixVmContext` passed to every native plugin.

If a `native` Solix function is not found in `NativeRegistry` during `RuntimeContext::new` symbol binding, the runtime falls back to probing each `LoadedSharedLibrary` via `get_symbol` (or `SharedLibraryLoader::resolve_direct_symbol`). Both helpers generate candidate C symbol names via `collect_c_symbol_candidates` in priority order:

1. **Clean signature-stripped name:** Strips any parameter list suffix starting at `(` (for example, `Math::add(int32,int32)` becomes `Math::add`).
2. **Unhashed name:** Strips content-hash prefixes via `solix_common::strip_hashed_symbol_prefixes`.
3. **Underscore-mangled name:** Replaces `::` with `_` (for example, `Math_add`).
4. **Two-segment class tail:** If at least two `::` separators exist, probes `Class::method` and `Class_method`.
5. **Bare unqualified name:** When `include_bare_unqualified_when_qualified` is `true` (used by `resolve_direct_symbol`, whereas `LoadedSharedLibrary::get_symbol` restricts bare names to unqualified symbols), probes the final segment after `.` or `:`.

Each candidate is NUL-terminated and queried via `libloading::Library::get::<NativeCFunctionPtr>`. If no registered or directly exported symbol matches, the function remains unbound (`native_fn: None`) and raises `R0007` (`FunctionNotFound`) or `R0015` (`NativeFunctionError`) if invoked at runtime.

---

## References

### Uses / Redirects To
- [FFI Index](README.md) — Parent FFI specification index.
- [ABI Contract](abi_contract.md) — Defines `NativeCFunctionPtr`, `RegisterNativeCallback`, and `SolixRegisterNativesHook`.
- [Native Registry](../execution/native_registry.md) — Documents `NativeRegistry::resolve_symbol` lookup precedence after libraries are loaded.
- [Runtime Context](../embedding/runtime_context.md) — Orchestrates `native_libraries` filtering, checksum verification, and function binding during startup.
- [Runtime Traps](../errors/runtime_traps.md) — Specifies `R0022` (`SharedLibraryError`) and `R0025` (`NativeLibraryChecksumMismatch`).

### Used By / Referenced From
- [FFI Index](README.md) — Parent FFI group indexing this loader specification.
- [C/C++ FFI SDK](c_sdk.md) — Provides `SOLIX_REGISTER_MODULE` and `SOLIX_EXPORT_NATIVES_BEGIN` macros to emit `solix_register_natives`.
- [Rust FFI SDK](rust_sdk.md) — Provides `solix_export!` to generate the `solix_register_natives` entrypoint in Rust `cdylib` crates.
- [Native Builders](../../compilation/bundling/native_builders.md) — Packages compiled native libraries into `.slxp` archives for `SharedLibraryLoader` to discover.
