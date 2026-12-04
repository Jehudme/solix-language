# `solix.io` — File Stream

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/io/FileStream.slx`](../../../../libraries/solixlib/src/io/FileStream.slx) |
| **Last Verified** | `2026-12-03` |

## Summary

`FileStream` in `package solix.io;` implements the [`IStream`](stream_interface.md) contract over an operating-system file descriptor, providing byte-level random-access reading, writing, seeking, and flushing. Applications construct a `FileStream` with a filesystem path and a [`FileMode`](enums.md) (`READ`, `WRITE`, `APPEND`, or `READ_WRITE`), then either interact with it directly via `int8[]` buffers or wrap it in higher-level text decorators such as [`BufferedReader`](buffered_reader.md), [`StreamReader`](stream_reader.md), and [`StreamWriter`](stream_writer.md).

Under Solix's deterministic Automatic Reference Counting ([ARC](../../runtime/memory/arc.md)) runtime, `FileStream` uses a RAII destructor (`~FileStream()`) to guarantee that OS file handles are closed when the last strong reference to the stream is released. The class holds an `int64 os_handle`, the active `FileMode`, and a `closed_flag`, delegating all OS I/O operations through `private static native` bindings into `__native_solixlib` (`solixlib_native`), implemented in [`console_io.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/console_io.rs).

> [!NOTE]
> **Unbuffered OS I/O:** `FileStream` performs direct, unbuffered reads and writes against Rust's `std::fs::File` in `solixlib_native` without an intermediate user-space byte buffer in Solix. For line-oriented or character-by-character text reading, wrap `FileStream` in [`BufferedReader`](buffered_reader.md) or [`StreamReader`](stream_reader.md) to avoid one FFI call per byte.

## Constructors & RAII Lifecycle

`FileStream` provides three public constructors accepting `string`, [`String`](../core/string.md), or `char[]` target paths paired with a [`FileMode`](enums.md):

```solix
public FileStream(string target_path, FileMode mode)
public FileStream(String target_path, FileMode mode)
public FileStream(char[] target_path, FileMode mode)
```

All three constructors normalize `null` paths to an empty `char[0]` array and invoke `initialize_handle`, which records `stream_mode`, clears `closed_flag`, and calls `FileStream::native_open(path_chars, (int32)mode)`. In `console_io.rs`, `filestream_native_open` maps `mode` to `std::fs::OpenOptions`: `0` (`FileMode::READ`) opens for reading; `1` (`FileMode::WRITE`) opens for writing with `create(true).truncate(true)`; `2` (`FileMode::APPEND`) opens for writing with `create(true).append(true)`; and `3` (`FileMode::READ_WRITE`) opens with `read(true).write(true).create(true)`. Any unrecognized integer falls back to read-only. On success, `solixlib_native` stores the `std::fs::File` in a global handle table (`STREAM_TABLE`) keyed by a monotonically increasing `int64` handle. If `native_open` returns a negative handle (`os_handle < 0L`), `FileStream` throws `FileNotFoundException` when `mode == FileMode.READ` or `IOException("Could not open file stream")` for all other modes.

### Deterministic Destructor `~FileStream()` Semantics

```solix
~FileStream() {
    this.close();
}
```

When a `FileStream` instance's ARC strong reference count reaches zero, the runtime executes `~FileStream()`, which delegates directly to `this.close()`. Inside `close()`, `FileStream` checks `!this.closed_flag && this.os_handle >= 0L`; if the stream is still open, it calls `FileStream::native_close(this.os_handle)`, which removes the `std::fs::File` from `STREAM_TABLE` so Rust drops the underlying OS file descriptor immediately, and then sets `this.closed_flag = true` and `this.os_handle = -1L`. Because `close()` guards against repeated invocation with `closed_flag` and `os_handle`, calling `close()` explicitly before the `FileStream` goes out of scope is completely safe and makes the subsequent `~FileStream()` destructor call a fast no-op.

> [!IMPORTANT]
> Once `close()` has been called, any subsequent call to `read`, `write`, `write_byte`, `seek`, `length`, or `position` throws `IOException("Stream is closed")`. By contrast, `read_byte()` returns `-1` when closed, and `flush()` and `close()` silently return without throwing.

## Instance Methods

### `read` and `read_byte`

```solix
public int32 read(int8[] buffer, int32 offset, int32 count)
public int32 read_byte()
```

`read` validates that the stream is open (`IOException` if closed or `os_handle < 0L`), that `buffer` is non-null (`ArgumentNullException("buffer")`), and that `offset >= 0`, `count >= 0`, and `offset + count <= buffer.length` (`ArgumentOutOfRangeException`). It then delegates to `FileStream::native_read`, which reads up to `count` bytes (clamped at `64 * 1024 * 1024` bytes per native call) into `buffer` starting at `offset` and returns the number of bytes read (`0` at EOF). `read_byte` returns `-1` if the stream is closed or at EOF, or the next byte zero-extended to `0..255` as an `int32`.

### `write` and `write_byte`

```solix
public void write(int8[] buffer, int32 offset, int32 count)
public void write_byte(int32 value)
```

`write` performs the same closed-stream, null-buffer (`ArgumentNullException`), and slice-bounds (`ArgumentOutOfRangeException`) checks as `read`, then writes `count` bytes (clamped at `64 * 1024 * 1024` bytes per call) from `buffer` starting at `offset` via `FileStream::native_write`. `write_byte` throws `IOException("Stream is closed")` if closed and otherwise writes the low 8 bits of `value` (`value as u8`) via `FileStream::native_write_byte`.

### `seek`, `length`, `position`, `flush`, and `close`

```solix
public int64 seek(int64 offset, SeekOrigin origin)
public int64 length()
public int64 position()
public void flush()
public void close()
```

All positioning and metadata methods (`seek`, `length`, `position`) throw `IOException("Stream is closed")` if the stream is closed. `seek` translates [`SeekOrigin`](enums.md) (`0` = `BEGIN` clamped to `offset.max(0)`, `1` = `CURRENT`, `2` = `END`) into `std::io::SeekFrom` and returns the new byte offset from the start of the file (or `-1` on native failure). `length` queries `file_handle.metadata().len()`, `position` queries `file_handle.stream_position()`, and `flush` calls `file_handle.flush()` if the stream is open. `close` releases the native handle idempotently as described above.

### Capability Predicates

```solix
public bool can_read()
public bool can_write()
public bool can_seek()
public bool is_closed()
```

`can_read()` returns `true` only when the stream is open and `stream_mode` is `FileMode.READ` or `FileMode.READ_WRITE`. `can_write()` returns `true` only when the stream is open and `stream_mode` is `FileMode.WRITE`, `FileMode.APPEND`, or `FileMode.READ_WRITE`. `can_seek()` returns `!this.closed_flag`, and `is_closed()` returns `this.closed_flag`.

## Native Bridge Mapping

`FileStream` declares ten `private static native` methods (`native_open`, `native_close`, `native_read_byte`, `native_write_byte`, `native_read`, `native_write`, `native_seek`, `native_tell`, `native_length`, `native_flush`) registered by `register_console_io_natives` in [`console_io.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/console_io.rs). See [Native Companion](../packaging/native_companion.md) for the C-ABI `SolixCValue` calling convention.

## Example

```solix
package app.io;

import solix.io.Console;
import solix.io.FileMode;
import solix.io.FileStream;
import solix.io.SeekOrigin;

public class Main {
    public static int32 main() {
        FileStream writer_stream = new FileStream("sample.bin", FileMode::WRITE);
        int8[] payload = new int8[3];
        payload[0] = (int8)65;
        payload[1] = (int8)66;
        payload[2] = (int8)67;
        writer_stream.write(payload, 0, 3);
        writer_stream.flush();
        writer_stream.close();

        FileStream reader_stream = new FileStream("sample.bin", FileMode::READ);
        reader_stream.seek(1L, SeekOrigin::BEGIN);
        int32 second_byte = reader_stream.read_byte();
        Console::println("Byte at offset 1: " + second_byte.to_string());
        reader_stream.close();
        return 0;
    }
}
```

## References

### Uses / Redirects To
- [I/O Index](README.md) — Parent `solix.io` category overview.
- [Stream Interface](stream_interface.md) — Base `IStream` contract implemented by `FileStream`.
- [Enums](enums.md) — `FileMode` and `SeekOrigin` enumerations used to open and position `FileStream`.
- [ARC Memory Model](../../runtime/memory/arc.md) — Deterministic reference counting governing `~FileStream()` invocation.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary and handle marshaling.

### Used By / Referenced From
- [I/O Index](README.md) — Indexes `FileStream` as the OS-backed `IStream` implementation.
- [Buffered Reader](buffered_reader.md) — Wraps `FileStream` in a 4096-byte user-space read buffer for efficient character and line reading.
- [Stream Reader](stream_reader.md) — Reads text lines and full text over `FileStream` via `BufferedReader`.
- [Stream Writer](stream_writer.md) — Writes text and newlines directly to `FileStream`.
