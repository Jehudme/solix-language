# Solixlib Standard Library Errors Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/`](../../../../libraries/solixlib/src/), [`libraries/solixlib/natives/solixlib_native/src/`](../../../../libraries/solixlib/natives/solixlib_native/src/) |
| **Last Verified** | `2026-12-03` |

## Summary

The Solix standard library diagnostics category defines the five structured `[E0330]`–`[E0334]` error codes emitted by `solixlib` bytecode guards and its `solixlib_native` Rust companion bridge. Embedding stable bracketed codes inside runtime error messages gives developers, test harnesses, and tooling unambiguous root-cause identifiers across filesystem container protections, template string formatting, JSON parsing, socket/HTTP networking, and lossless decompression.

Because `solixlib` spans both managed `.slx` wrapper classes and `private static native` C-ABI callbacks, `[E0330]`–`[E0334]` diagnostics surface through two distinct propagation channels depending on where validation fails. Preconditions checked in pure Solix bytecode (such as `mount://` container write guards in `File`, null/syntax checks in `JsonValue::parse`, or scheme and bind checks in `solix.net`) execute guest `throw` instructions carrying typed `Exception` subclasses catchable in user `try`/`catch` blocks. Failures detected inside `solixlib_native` (`string_prim.rs`, `json_bridge.rs`, `net_bridge.rs`, `compress_bridge.rs`) call `set_native_error`, which causes the VM to raise `RuntimeError::NativeFunctionError` (`R0015`).

> [!NOTE]
> Compiler, linker, and VM trap diagnostics outside `E0330`–`E0334` are cataloged separately in [Compilation Diagnostics](../../compilation/diagnostics/README.md) and [Runtime Traps](../../runtime/errors/runtime_traps.md).

## Error Catalog

| Code | Domain | Primary Emitting Modules | Propagation Channel | Specification |
| :--- | :--- | :--- | :--- | :--- |
| **`E0330`** | `solix.io` | `File::resolve_mount_path` | Catchable `IOException` | [Stdlib Errors (`E0330`–`E0334`)](stdlib_errors.md#e0330--read-only-mount-archive-write) |
| **`E0331`** | `solix.core` | `String::format` (`string_prim.rs`) | Native `out_error` (`R0015`) | [Stdlib Errors (`E0330`–`E0334`)](stdlib_errors.md#e0331--invalid-format-specifier-in-template-string) |
| **`E0332`** | `solix.json` | `JsonValue::parse`, `json_bridge.rs` | Catchable `JsonException` / Native `out_error` (`R0015`) | [Stdlib Errors (`E0330`–`E0334`)](stdlib_errors.md#e0332--json-parse-and-syntax-failure) |
| **`E0333`** | `solix.net` | `HttpClient`, `TcpStream`, `TcpListener`, `UdpSocket`, `net_bridge.rs` | Catchable `NetworkException` / Native `out_error` (`R0015`) | [Stdlib Errors (`E0330`–`E0334`)](stdlib_errors.md#e0333--network-socket-and-http-transport-failure) |
| **`E0334`** | `solix.compress` | `Gzip`, `Zlib`, `Deflate` (`compress_bridge.rs`) | Native `out_error` (`R0015`) | [Stdlib Errors (`E0330`–`E0334`)](stdlib_errors.md#e0334--decompression-stream-failure) |

---

## References

### Uses / Redirects To
- [Stdlib Errors (`E0330`–`E0334`)](stdlib_errors.md) — Normative per-code reference detailing triggers, security/safety rationale, and recovery for `E0330` through `E0334`.
- [Core Exceptions](../core/exceptions.md) — Defines `IOException`, `Exception`, and the managed exception hierarchy thrown by `solixlib`.
- [Runtime Traps](../../runtime/errors/runtime_traps.md) — Defines `RuntimeError::NativeFunctionError` (`R0015`) raised when `solixlib_native` populates `out_error`.

### Used By / Referenced From
- [Solixlib Index](../README.md) — Parent standard-library index routing error-code lookups to this category.
- [Diagnostics Index](../../compilation/diagnostics/README.md) — Cross-references `E0330`–`E0334` as the standard-library slice of the Solix diagnostic code space.
