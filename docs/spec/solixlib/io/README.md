# I/O, Filesystem & Streams Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/io/`](../../../../../libraries/solixlib/src/io/) |
| **Last Verified** | `2026-12-03` |

## Summary
Console I/O, files, directories, paths, `res://` packaged resources, and buffered/memory/file streams (`solix.io`).

## Module Types

| Spec | Description |
| :--- | :--- |
| [console](console.md) | Colored stdout/stderr & stdin line/char I/O (`Console`). |
| [file](file.md) | Static file read/write helpers (`E0330` on read-only `mount://`). |
| [directory](directory.md) | Directory creation, listing & removal helpers. |
| [path](path.md) | Cross-platform path join, normalize, stem & extension utilities. |
| [resource](resource.md) | Packaged `res://` asset loader with local filesystem fallback. |
| [enums](enums.md) | `FileMode`, `SeekOrigin`, and `ConsoleColor` enums. |
| [stream_interface](stream_interface.md) | Base `IStream` read/write/seek interface. |
| [file_stream](file_stream.md) | OS-backed buffered/unbuffered `FileStream`. |
| [memory_stream](memory_stream.md) | In-memory byte buffer `MemoryStream`. |
| [buffered_reader](buffered_reader.md) | Line-buffered text reader decorator. |
| [stream_reader](stream_reader.md) | Text reader over `IStream`. |
| [stream_writer](stream_writer.md) | Text writer over `IStream`. |

---

## References

### Uses / Redirects To
- [console](console.md) — Colored stdout/stderr & stdin line/char I/O (`Console`).
- [file](file.md) — Static file read/write helpers (`E0330` on read-only `mount://`).
- [directory](directory.md) — Directory creation, listing & removal helpers.
- [path](path.md) — Cross-platform path join, normalize, stem & extension utilities.
- [resource](resource.md) — Packaged `res://` asset loader with local filesystem fallback.
- [enums](enums.md) — `FileMode`, `SeekOrigin`, and `ConsoleColor` enums.
- [stream_interface](stream_interface.md) — Base `IStream` read/write/seek interface.
- [file_stream](file_stream.md) — OS-backed buffered/unbuffered `FileStream`.
- [memory_stream](memory_stream.md) — In-memory byte buffer `MemoryStream`.
- [buffered_reader](buffered_reader.md) — Line-buffered text reader decorator.
- [stream_reader](stream_reader.md) — Text reader over `IStream`.
- [stream_writer](stream_writer.md) — Text writer over `IStream`.
- [Packaging Native Companion](../packaging/native_companion.md) — Native `__native_solixlib` backing boundary.

### Used By / Referenced From
- [Solixlib Index](../README.md) — Parent stdlib tree.
- [Hello World Guide](../../../guide/03_hello_world.md) — Uses `Console::println`.
- [Resource Staging Spec](../../compilation/bundling/resource_staging.md) — Stages `res://` files referenced by `Resource`.
