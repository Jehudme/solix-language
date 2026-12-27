# Native Symbol Registry (`NativeRegistry`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/native/registry.rs`](../../../../crates/solix-runtime/src/native/registry.rs), [`crates/solix-runtime/src/context.rs`](../../../../crates/solix-runtime/src/context.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`NativeRegistry` is the central symbol-resolution table that maps Solix native function names to either safe host Rust callbacks (`NativeCallback::Rust`) or dynamically loaded C-ABI function pointers (`NativeCallback::CAbi`). Because Solix programs can declare `native` methods across multiple packages—each compiled with package-qualified names, SHA-256 hash prefixes (`<pkg>#<sha256_16>`), and optional signature suffixes—while native shared libraries (`__native_*`) export flat C symbols, the VM requires a deterministic multi-stage lookup algorithm that bridges both naming worlds without sacrificing package isolation.

During `RuntimeContext::try_new`, the runtime initializes `NativeRegistry::with_builtins()`, layers host-provided `options.native_functions` on top, verifies and loads declared `__native_*` shared libraries via `SharedLibraryLoader`, and resolves each function's symbol against the registry. At runtime, both the [Interpreter Dispatch](interpreter.md) loop and the JIT's [Slow-Path Bridge](jit/slow_path_bridge.md) query `NativeRegistry::resolve_symbol` to bind `CallNativeDirect` and `CallSymbol` targets.

> [!IMPORTANT]
> Eager linking in `RuntimeContext::try_new` calls `resolve_symbol(&func.symbol, false)` so qualified package methods do not accidentally bind to an unrelated unqualified C symbol, whereas dynamic `CallSymbol` quickening and JIT symbol resolution pass `allow_unqualified_fallback = true` when resolving runtime symbol strings.

---

## Memory-Safety Boundary & `NativeCallback` Variants

`crates/solix-runtime/src/native/registry.rs` is compiled under `#![deny(unsafe_op_in_unsafe_fn)]`, while the registry struct itself (`HashMap<String, NativeCallback>`) stores only safe Rust function pointers (`NativeFunction`) and opaque `NativeCFunctionPtr` descriptors. Calling a `NativeCallback` via `NativeCallback::invoke(vm, arguments)` branches on the enum variant: `NativeCallback::Rust` invokes the safe Rust function directly, whereas `NativeCallback::CAbi` delegates to `crate::native::ffi::invoke_c_native`, which marshals `Value` arguments into `SolixCValue` structs across the `unsafe` C-ABI boundary defined in [ABI Contract](../ffi/abi_contract.md).

---

## Population & `__native_*` Library Discovery

`NativeRegistry` is populated in three ordered stages inside `RuntimeContext::try_new`:

1. **Built-in Intrinsics:** `NativeRegistry::with_builtins()` constructs an empty registry and calls `register_all_builtins`, registering core language operations documented in [VM Built-in Intrinsics](builtins.md).
2. **Host Embedder Callbacks:** Any `(name, callback)` pairs supplied in `RuntimeOptions::native_functions` are inserted via `register`, allowing embedders to expose custom host APIs or override built-ins.
3. **Dynamic `__native_*` Modules:** For each path in `options.native_libraries`, the context filters out unlisted transitive support libraries inside target triple directories unless the filename satisfies `is_solix_native_module_name` (`__native_*` or `lib__native_*`) or matches a declared entry in `BinaryProgram::dynamic_libraries`. When `options.native_library_owners` maps the library path to an owning `binary_id` (populated automatically during dependency resolution), checksum verification checks that owning binary's `native_library_checksums` map and `SharedLibraryLoader` registers exported C-ABI callbacks, unboxed entries, and JIT intrinsics into the per-binary maps (`scoped_functions`, `scoped_unboxed_c`, `scoped_jit_intrinsics`) via `register_c_for_binary` / `register_unboxed_c_for_binary` / `register_jit_intrinsic_for_binary`. Native libraries still register plain unhashed symbol names—no manual hashes are required. Unowned CLI libraries continue to register into the global maps.

After populating the registry, `RuntimeContext::try_new` iterates over all functions in `all_functions` and calls `native_registry.resolve_symbol_for_binary(binary_id, &func.symbol, false)` (checking the owning binary's scoped registry before falling back to global built-ins and host callbacks). Direct `get_symbol` fallback probes only inspect shared libraries owned by `binary_id` or unowned host libraries. At runtime, `resolve_function_symbol_for_binary` and `resolve_vtable_info_for_binary` prefer the caller's own `binary_id` for unhashed lookups, and `resolve_vtable_info` refuses to strip `#<sha256_16>::` hash prefixes when an exact hashed class lookup misses so multiple versions of the same package never mix layouts.

> [!CAUTION]
> Dynamic C-ABI libraries execute outside Rust's memory-safety guarantees. Enabling `verify_checksums` ensures that only SHA-256-verified `__native_*` shared objects are loaded by `SharedLibraryLoader` as described in [Native Loader](../ffi/native_loader.md).

---

## Multi-Stage `resolve_symbol` Resolution Order

`NativeRegistry::resolve_symbol(&self, symbol: &str, allow_unqualified_fallback: bool)` executes up to six deterministic lookup stages, returning the first matching `NativeCallback`:

First, it checks an **exact match** in `self.functions.get(symbol)`. Second, it strips any trailing type signature or parameter list delimited by `'('` or `'/'` (producing `clean`) and probes `self.functions.get(clean)`.

Third, it invokes `solix_common::strip_hashed_symbol_prefixes(clean)` to remove compiler-generated `<pkg>#<sha256_16>` package-hash prefixes (yielding `unhashed`). If `unhashed != clean`, it probes `self.functions.get(unhashed)`. Fourth, it replaces every `"::"` scope separator in `unhashed` with `"_"` (producing `mangled`) and probes `self.functions.get(&mangled)`, matching standard C-ABI exported names such as `Console_println` or `Math_abs`.

Fifth, `two_segment_tail(unhashed)` extracts the final `Class::method` pair by locating the last two `"::"` separators. If present, it probes both `tail` (`Class::method`) and `tail.replace("::", "_")` (`Class_method`), enabling native libraries to export class-qualified C symbols without encoding the full package path.

Finally, if `allow_unqualified_fallback` is `true` or `unhashed` contains no `"::"` scope separator, it extracts the simple trailing identifier via `unhashed.rsplit(['.', ':']).next()` and probes `self.functions.get(simple)`. If all six stages miss, `resolve_symbol` returns `None`, and callers in the VM or JIT raise `RuntimeError::FunctionNotFound` ([Runtime Traps](../errors/runtime_traps.md)).

---

## References

### Uses / Redirects To
- [VM Built-in Intrinsics](builtins.md) — Populates the initial `NativeRegistry` via `register_all_builtins`.
- [ABI Contract](../ffi/abi_contract.md) — Defines `SolixCValue` marshaling used by `NativeCallback::CAbi` via `invoke_c_native`.
- [Native Loader](../ffi/native_loader.md) — Loads and SHA-256-verifies `__native_*` shared libraries into `NativeRegistry`.
- [Runtime Traps](../errors/runtime_traps.md) — Documents `NativeLibraryChecksumMismatch` and `FunctionNotFound` errors.

### Used By / Referenced From
- [Execution Index](README.md) — Indexes `NativeRegistry` as the symbol-binding layer for native execution.
- [Interpreter Dispatch](interpreter.md) — Resolves `CallNativeDirect` and `CallSymbol` targets through `NativeRegistry`.
- [Inline Quickening](quickening.md) — Caches resolved `NativeCallback` targets during `CallSymbol` quickening.
- [JIT Slow-Path Bridge](jit/slow_path_bridge.md) — Calls `vm.jit_resolve_symbol_call`, which queries `NativeRegistry::resolve_symbol(..., true)`.
