# I/O, Filesystem & Streams Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/io/`](../../../../libraries/solixlib/src/io/) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix.io` package provides the standard library's terminal I/O, host filesystem access, virtual archive resource resolution, path manipulation, and byte/text streaming abstractions. Rather than exposing raw operating system file descriptors or platform-specific terminal APIs directly to application code, `solix.io` wraps host operations behind ARC-managed Solix classes and interfaces while delegating actual OS interactions through `private static native` bindings into the `__native_solixlib` companion library (`solixlib_native`).

Operations within `solix.io` divide cleanly into three functional tiers. Terminal interaction is handled by [`Console`](console.md), which pairs ANSI-styled output and line/character input with [`ConsoleColor`](enums.md). Path and filesystem utilities are provided by [`Path`](path.md), [`Directory`](directory.md), [`File`](file.md), and [`Resource`](resource.md), which normalize separators to forward slashes and enforce read-only sandboxing (`E0330`) for `mount://` paths inside `.slxpac` archive containers. Finally, sequential and random-access I/O builds on the [`IStream`](stream_interface.md) contract, implemented by [`FileStream`](file_stream.md) and [`MemoryStream`](memory_stream.md) and wrapped by [`StreamReader`](stream_reader.md), [`StreamWriter`](stream_writer.md), and [`BufferedReader`](buffered_reader.md).

> [!NOTE]
> Pure Solix declarations in `solix.io`—specifically [`Enums`](enums.md) and [`IStream`](stream_interface.md)—compile directly to Solix bytecode with no FFI overhead. All host-backed classes delegate through [`Native Companion`](../packaging/native_companion.md), where `solixlib_native` registers multiple symbol name variants via `register_symbol_variants` for VM resolution.

## Module Types

| Spec | Description |
| :--- | :--- |
| [`console`](console.md) | Colored stdout/stderr output, variadic `printf`, stdin parsing, and ANSI terminal control (`Console`). |
| [`file`](file.md) | Static file read, write, copy, move, delete, and metadata helpers with `mount://` sandboxing (`E0330`). |
| [`directory`](directory.md) | Directory existence checks, recursive creation/removal, entry listing, and working directory management. |
| [`path`](path.md) | Cross-platform path construction, `/` operator joining, normalization, stem/extension extraction, and `res://` helpers. |
| [`resource`](resource.md) | Packaged `res://` asset loader with local filesystem fallback (`Resource`). |
| [`enums`](enums.md) | Pure Solix `FileMode`, `SeekOrigin`, and `ConsoleColor` enumerations. |
| [`stream_interface`](stream_interface.md) | Base `IStream` read/write/seek/flush/close interface contract. |
| [`file_stream`](file_stream.md) | OS-backed buffered/unbuffered `FileStream` implementing `IStream`. |
| [`memory_stream`](memory_stream.md) | In-memory expandable byte buffer `MemoryStream` implementing `IStream`. |
| [`buffered_reader`](buffered_reader.md) | Line-buffered text reader decorator over `IStream`. |
| [`stream_reader`](stream_reader.md) | Text reader over `IStream`. |
| [`stream_writer`](stream_writer.md) | Text writer over `IStream`. |

---

## References

### Uses / Redirects To
- [`console`](console.md) — Documents `Console` stdout/stderr printing, variadic `printf`, stdin reading, and ANSI terminal control.
- [`file`](file.md) — Documents `File` static read/write/metadata operations and `mount://` read-only enforcement (`E0330`).
- [`directory`](directory.md) — Documents `Directory` creation, recursive deletion, entry listing, and working directory helpers.
- [`path`](path.md) — Documents `Path` object instances, `/` path joining, normalization, and `res://` URI helpers.
- [`resource`](resource.md) — Documents `Resource` packaged `res://` asset resolution and local filesystem fallback.
- [`enums`](enums.md) — Documents the `FileMode`, `SeekOrigin`, and `ConsoleColor` enumerations used across `solix.io`.
- [`stream_interface`](stream_interface.md) — Documents the `IStream` byte-stream contract shared by stream implementations and decorators.
- [`file_stream`](file_stream.md) — Documents `FileStream` OS-backed file streaming over `IStream`.
- [`memory_stream`](memory_stream.md) — Documents `MemoryStream` in-memory byte buffer streaming over `IStream`.
- [`buffered_reader`](buffered_reader.md) — Documents `BufferedReader` line-buffered text reading over `IStream`.
- [`stream_reader`](stream_reader.md) — Documents `StreamReader` text decoding over `IStream`.
- [`stream_writer`](stream_writer.md) — Documents `StreamWriter` text encoding over `IStream`.
- [`Packaging Native Companion`](../packaging/native_companion.md) — Explains the `__native_solixlib` (`solixlib_native`) FFI bridge backing host I/O calls.

### Used By / Referenced From
- [`Solixlib Index`](../README.md) — Lists `solix.io` as the standard library I/O and filesystem subsystem.
- [`Hello World Guide`](../../../guide/03_hello_world.md) — Demonstrates basic program output using `Console::println`.
- [`Resource Staging Spec`](../../compilation/bundling/resource_staging.md) — Specifies how `res://` assets referenced by `Resource` and `File` are staged into packages.
