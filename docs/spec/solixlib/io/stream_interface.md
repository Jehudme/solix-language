# `solix.io` — Stream Interface

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/io/IStream.slx`](../../../../libraries/solixlib/src/io/IStream.slx) |
| **Last Verified** | `2026-12-03` |

## Summary

`IStream` is the foundational byte-stream interface in `package solix.io;`, defining a uniform contract for querying stream capabilities, reading and writing individual bytes or byte buffers, seeking to arbitrary positions, flushing buffered output, and releasing underlying resources. By programming against `IStream` rather than concrete stream classes, text decorators such as [`StreamReader`](stream_reader.md), [`StreamWriter`](stream_writer.md), and [`BufferedReader`](buffered_reader.md) operate identically over OS-backed files and in-memory byte buffers.

As a pure Solix `interface` declaration, `IStream` contains no fields, no constructors, and no `__native_solixlib` FFI bindings. Concrete classes implementing `IStream`—such as [`FileStream`](file_stream.md) and [`MemoryStream`](memory_stream.md)—are heap-allocated reference types managed by Solix's deterministic ARC runtime, and dispatch calls through `IStream` via interface vtable lookup. Implementers that hold native OS handles (such as `FileStream`) are responsible for releasing those handles in both `close()` and their deterministic destructor (`~ClassName()`).

> [!NOTE]
> `IStream` delegates stream cursor anchors to [`SeekOrigin`](enums.md) (`BEGIN`, `CURRENT`, `END`). Refer to [`FileStream`](file_stream.md) and [`MemoryStream`](memory_stream.md) for concrete capability flags, buffer bounds checking, and native handle management.

## Interface Contract

`IStream` exposes twelve instance methods grouped into capability queries, positioning, byte/buffer reads, byte/buffer writes, and lifecycle control. Every implementing class must provide concrete definitions for all twelve methods.

```solix
package solix.io;

public interface IStream {
    int64 position();
    int64 length();
    int64 seek(int64 offset, SeekOrigin origin);
    bool can_read();
    bool can_write();
    bool can_seek();
    int32 read_byte();
    int32 read(int8[] buffer, int32 offset, int32 count);
    void write_byte(int32 value);
    void write(int8[] buffer, int32 offset, int32 count);
    void flush();
    void close();
}
```

### Capability & Positioning Methods

`can_read()`, `can_write()`, and `can_seek()` report whether the stream instance currently supports reading, writing, and random-access seeking. Callers should inspect these capability flags before invoking mutating or positioning operations on an arbitrary `IStream` reference, as closed or unidirectional streams return `false` for unsupported capabilities.

`position()` returns the current zero-based byte cursor offset as an `int64`, while `length()` returns the total size of the stream in bytes as an `int64`. `seek(int64 offset, SeekOrigin origin)` moves the stream cursor by `offset` bytes relative to [`SeekOrigin`](enums.md) (`SeekOrigin::BEGIN`, `SeekOrigin::CURRENT`, or `SeekOrigin::END`) and returns the resulting absolute byte position.

### Reading & Writing Methods

`read_byte()` reads a single unsigned byte from the stream and returns it widened to `int32` in the range `0..255`, or `-1` when the end of the stream has been reached. `read(int8[] buffer, int32 offset, int32 count)` reads up to `count` bytes into `buffer` starting at index `offset` and returns the actual number of bytes transferred as an `int32` (returning `0` at end-of-stream).

`write_byte(int32 value)` writes the low 8 bits of `value` to the stream at the current cursor position. `write(int8[] buffer, int32 offset, int32 count)` writes `count` bytes from `buffer` starting at index `offset` into the stream. Both `read` and `write` accept ARC-managed `int8[]` arrays so byte payloads can be shared across Solix buffers without manual memory allocation.

### Flushing & Lifecycle Methods

`flush()` forces any buffered write data to be committed to the underlying backing store (such as an OS file descriptor). `close()` flushes pending output and releases any underlying native handles or stream resources; subsequent read, write, or seek calls on a closed stream fail or return capability `false` depending on the concrete implementation.

> [!IMPORTANT]
> Always call `close()` explicitly when finished with an `IStream` backed by an external resource, rather than relying solely on scope exit, so buffered writes are flushed deterministically before downstream readers open the same path.

## Usage Example

The following `GL-0011`-compliant example writes a utility method that copies bytes from any readable `IStream` into any writable `IStream` using an `int8[]` transfer buffer, then closes both streams.

```solix
package app.demo;

import solix.io.IStream;
import solix.io.MemoryStream;
import solix.io.Console;

public class StreamCopier {
    public static int64 copy_all(IStream source_stream, IStream target_stream) {
        if (source_stream == null || target_stream == null) {
            return 0;
        }
        if (!source_stream.can_read() || !target_stream.can_write()) {
            return 0;
        }

        int8[] chunk_buffer = new int8[1024];
        int64 total_copied = 0;
        int32 bytes_read = source_stream.read(chunk_buffer, 0, 1024);

        while (bytes_read > 0) {
            target_stream.write(chunk_buffer, 0, bytes_read);
            total_copied = total_copied + (int64)bytes_read;
            bytes_read = source_stream.read(chunk_buffer, 0, 1024);
        }

        target_stream.flush();
        return total_copied;
    }
}

public class Main {
    public static int32 main() {
        MemoryStream source_buffer = new MemoryStream();
        source_buffer.write_byte(65);
        source_buffer.write_byte(66);
        source_buffer.seek(0, solix.io.SeekOrigin::BEGIN);

        MemoryStream destination_buffer = new MemoryStream();
        int64 copied_count = StreamCopier::copy_all(source_buffer, destination_buffer);
        Console::println(copied_count);

        source_buffer.close();
        destination_buffer.close();
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [`Io Index`](README.md) — Parent `solix.io` category overview and module directory.
- [`Enums`](enums.md) — Defines `SeekOrigin` used by `IStream::seek`.

### Used By / Referenced From
- [`Io Index`](README.md) — Indexes `stream_interface.md` as the base stream abstraction for `solix.io`.
- [`FileStream`](file_stream.md) — Implements `IStream` over OS file handles via `__native_solixlib`.
- [`MemoryStream`](memory_stream.md) — Implements `IStream` over an in-memory `int8[]` buffer.
- [`StreamReader`](stream_reader.md) — Wraps an `IStream` instance for text reading.
- [`StreamWriter`](stream_writer.md) — Wraps an `IStream` instance for text writing.
- [`BufferedReader`](buffered_reader.md) — Decorates an `IStream` instance with line-buffered text reading.
