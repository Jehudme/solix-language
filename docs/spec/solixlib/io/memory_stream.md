# `solix.io` — Memory Stream

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/io/MemoryStream.slx`](../../../../libraries/solixlib/src/io/MemoryStream.slx) |
| **Last Verified** | `2026-12-03` |

## Summary

`MemoryStream` in `package solix.io;` provides a pure-Solix, dynamically resizable in-memory byte stream implementing the [`IStream`](stream_interface.md) interface. It allows code to read, write, and seek across an `int8[]` backing buffer using the exact same stream contract as [`FileStream`](file_stream.md), making it ideal for serialization pipelines, compression staging, unit tests, and buffering binary payloads before or after network or disk I/O.

Unlike `FileStream`, `MemoryStream` requires no `__native_solixlib` FFI calls and holds no operating-system file descriptors. Its backing `int8[]` array lives on the Solix heap and is reclaimed automatically by Automatic Reference Counting ([ARC](../../runtime/memory/arc.md)) when the `MemoryStream` is no longer referenced. Because `MemoryStream` tracks `buffer_capacity`, `stream_length`, and `stream_position` as 32-bit signed integers (`int32`), its maximum addressable size is bounded by `2147483647` bytes (`int32` max).

> [!NOTE]
> **Pure Solix Implementation:** `MemoryStream` has zero `private static native` dependencies; all capacity doubling, bounds validation, byte copying, and seeking execute in managed Solix bytecode.

## Constructors & Buffer Growth Mechanics

`MemoryStream` exposes three public constructors supporting default allocation, pre-sized allocation, and initialization from an existing byte array:

```solix
public MemoryStream()
public MemoryStream(int32 initial_capacity)
public MemoryStream(int8[] initial_buffer)
```

The parameterless constructor allocates a 64-byte `int8[]` backing buffer with `stream_length = 0` and `stream_position = 0`. The `int32 initial_capacity` overload uses `initial_capacity` when it is strictly positive (`> 0`), and falls back to `64` otherwise. The `int8[] initial_buffer` overload initializes a 64-byte empty stream if `initial_buffer` is `null`; when non-null, it allocates an independent `int8[]` copy of `initial_buffer.length` bytes, copies all elements into `internal_buffer`, and sets both `buffer_capacity` and `stream_length` to `initial_buffer.length` with `stream_position = 0`. Mutating the caller's original array after construction therefore does not affect the `MemoryStream`.

Whenever `write` or `write_byte` needs a capacity exceeding `buffer_capacity`, `ensure_internal_capacity(int32 minimum_capacity)` doubles `buffer_capacity` (`buffer_capacity * 2`), or selects `minimum_capacity` if doubling is still insufficient. It then allocates a new `int8[]` of the expanded size, copies the existing `stream_length` bytes, and replaces `internal_buffer`.

## Instance Methods

### `read` and `read_byte`

```solix
public int32 read(int8[] destination_buffer, int32 target_offset, int32 bytes_to_read)
public int32 read_byte()
```

`read` throws `IOException("Stream is closed")` if `closed_flag` is set, `ArgumentNullException("destination_buffer")` if `destination_buffer == null`, and `ArgumentOutOfRangeException` if `target_offset < 0`, `bytes_to_read < 0`, or `target_offset + bytes_to_read > destination_buffer.length`. If `stream_position >= stream_length`, `read` returns `0`. Otherwise it copies `min(bytes_to_read, stream_length - stream_position)` bytes into `destination_buffer`, advances `stream_position`, and returns the byte count copied.

`read_byte` returns `-1` if the stream is closed or `stream_position >= stream_length`. Otherwise it reads `internal_buffer[stream_position]`, normalizes negative signed `int8` values to the unsigned `0..255` range by adding `256`, advances `stream_position` by `1`, and returns the resulting `int32`.

### `write` and `write_byte`

```solix
public void write(int8[] source_buffer, int32 source_offset, int32 bytes_to_write)
public void write_byte(int32 byte_value)
```

`write` enforces the same closed-stream (`IOException`), null-buffer (`ArgumentNullException`), and slice-bounds (`ArgumentOutOfRangeException`) checks as `read`. If `bytes_to_write == 0`, it returns immediately without modifying capacity or position. Otherwise it calls `ensure_internal_capacity(stream_position + bytes_to_write)`, copies `bytes_to_write` bytes into `internal_buffer` at `stream_position`, advances `stream_position`, and expands `stream_length` to `stream_position` if the write extended past the previous end of the stream. `write_byte` throws `IOException("Stream is closed")` if closed, ensures space for one additional byte, stores `(int8)byte_value`, and updates `stream_position` and `stream_length`.

### `seek`, `length`, `position`, `flush`, and `close`

```solix
public int64 seek(int64 byte_offset, SeekOrigin seek_origin)
public int64 length()
public int64 position()
public void flush()
public void close()
```

`seek`, `length`, and `position` throw `IOException("Stream is closed")` if `closed_flag` is `true`. `seek` computes the target offset from `SeekOrigin.BEGIN` (`byte_offset`), `SeekOrigin.CURRENT` (`stream_position + byte_offset`), or `SeekOrigin.END` (`stream_length + byte_offset`); if the computed position is `< 0L` or `> 2147483647L`, it throws `ArgumentOutOfRangeException("Seek position out of bounds for MemoryStream")`. Note that seeking past `stream_length` (up to `2147483647L`) is permitted without resizing the buffer until a subsequent write occurs. `flush()` is a no-op, and `close()` sets `closed_flag = true`.

### `to_array` and Capability Predicates

```solix
public int8[] to_array()
public bool can_read()
public bool can_write()
public bool can_seek()
```

`to_array()` allocates a new `int8[]` of exact length `stream_length` and copies the active stream contents (`0..stream_length`) into it. Notably, `to_array()` does not throw when `closed_flag` is `true`, allowing callers to close a `MemoryStream` (for example via [`StreamWriter::close`](stream_writer.md)) and still extract the written bytes afterward. `can_read()`, `can_write()`, and `can_seek()` each return `!this.closed_flag`.

## Example

```solix
package app.buffers;

import solix.io.Console;
import solix.io.MemoryStream;
import solix.io.SeekOrigin;

public class Main {
    public static int32 main() {
        MemoryStream memory_stream = new MemoryStream(16);
        memory_stream.write_byte(72);
        memory_stream.write_byte(105);

        memory_stream.seek(0L, SeekOrigin::BEGIN);
        int32 first_byte = memory_stream.read_byte();
        int8[] snapshot = memory_stream.to_array();

        Console::println("First byte: " + first_byte.to_string() + ", length: " + snapshot.length.to_string());
        memory_stream.close();
        return 0;
    }
}
```

## References

### Uses / Redirects To
- [I/O Index](README.md) — Parent `solix.io` category overview.
- [Stream Interface](stream_interface.md) — Base `IStream` contract implemented by `MemoryStream`.
- [Enums](enums.md) — `SeekOrigin` enumeration used by `MemoryStream::seek`.
- [ARC Memory Model](../../runtime/memory/arc.md) — Reference-counted heap management for `MemoryStream` and its backing `int8[]` buffer.

### Used By / Referenced From
- [I/O Index](README.md) — Indexes `MemoryStream` as the in-memory `IStream` implementation.
- [Stream Reader](stream_reader.md) — Can read text directly from a `MemoryStream` via `IStream`.
- [Stream Writer](stream_writer.md) — Can write text into a `MemoryStream` before extracting bytes with `to_array()`.
