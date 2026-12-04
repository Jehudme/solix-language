# `solix.io` — Stream Writer

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/io/StreamWriter.slx`](../../../../libraries/solixlib/src/io/StreamWriter.slx) |
| **Last Verified** | `2026-12-03` |

## Summary

`StreamWriter` in `package solix.io;` provides a pure-Solix text-writing adapter over any [`IStream`](stream_interface.md) implementation, such as [`FileStream`](file_stream.md) or [`MemoryStream`](memory_stream.md). It converts primitive `string` and boxed [`String`](../core/string.md) values into byte arrays and writes them—along with optional `\n` line terminators—directly to the underlying stream.

Unlike [`StreamReader`](stream_reader.md), which wraps a 4096-byte [`BufferedReader`](buffered_reader.md), `StreamWriter` does not maintain an internal write buffer. Each call to `write(...)` encodes the string's characters into an `int8[]` buffer and immediately forwards that slice to `underlying_stream.write(...)`, while `write_line()` writes a single LF byte (`10` / `'\n'`). Under Solix's Automatic Reference Counting ([ARC](../../runtime/memory/arc.md)), `StreamWriter` defines a deterministic destructor `~StreamWriter()` that flushes and closes the underlying stream when the writer's last strong reference drops to zero.

> [!NOTE]
> **Byte-Encoding Behavior:** `StreamWriter::write(String)` copies each character using `(int8)text.char_at(char_index)` into an `int8[]` of `text.length()` bytes. Callers writing ASCII or single-byte text get exact 1:1 byte output; multi-byte character encoding is not performed by `StreamWriter`.

## Constructor & RAII Lifecycle

`StreamWriter` defines one public constructor and a deterministic destructor:

```solix
public StreamWriter(IStream stream)
```

The constructor stores `this.underlying_stream = stream` and initializes `this.closed_flag = false`.

```solix
~StreamWriter() {
    this.close();
}
```

When ARC releases the `StreamWriter`, `~StreamWriter()` invokes `this.close()`. Inside `close()`, if `closed_flag` is `false`, `StreamWriter` first calls `this.underlying_stream.flush()`, then calls `this.underlying_stream.close()`, and finally sets `this.closed_flag = true`. Calling `close()` explicitly is idempotent and ensures buffered OS data is flushed to disk before the underlying descriptor is closed.

> [!WARNING]
> Because `StreamWriter::close()` calls `flush()` and `close()` on `underlying_stream`, any subsequent write attempt on either the `StreamWriter` or the wrapped `IStream` throws `IOException`. If you wrap a [`MemoryStream`](memory_stream.md), call `MemoryStream::to_array()` to retrieve the written bytes after closing.

## Instance Methods

### `write`

```solix
public void write(string text)
public void write(String text)
```

The primitive `string` overload checks `text != null`, wraps it in `new String(text)`, and delegates to `write(String)`; if `text` is `null`, it returns silently. The `String` overload first checks `this.closed_flag` and throws `IOException("Writer is closed")` if closed. If `text == null || text.data == null`, it returns without writing. Otherwise it allocates `int8[] byte_buffer = new int8[text.length()]`, copies `(int8)text.char_at(char_index)` for each character, and calls `this.underlying_stream.write(byte_buffer, 0, text_length)`.

### `write_line`

```solix
public void write_line(string text)
public void write_line(String text)
public void write_line()
```

The `string` and `String` overloads invoke `this.write(text)` followed by `this.write_line()`. The parameterless `write_line()` checks `this.closed_flag` (throwing `IOException("Writer is closed")` if closed) and writes a 1-byte `int8[]` containing `(int8)10` (`'\n'`) to `this.underlying_stream`.

### `flush` and `close`

```solix
public void flush()
public void close()
```

`flush()` forwards `this.underlying_stream.flush()` when `!this.closed_flag` and is a no-op if already closed. `close()` idempotently flushes and closes `this.underlying_stream` and marks `this.closed_flag = true`.

## Example

```solix
package app.text;

import solix.io.FileMode;
import solix.io.FileStream;
import solix.io.StreamWriter;

public class Main {
    public static int32 main() {
        FileStream output_stream = new FileStream("log.txt", FileMode::WRITE);
        StreamWriter log_writer = new StreamWriter(output_stream);

        log_writer.write("Status: ");
        log_writer.write_line("OK");
        log_writer.write_line();
        log_writer.flush();
        log_writer.close();
        return 0;
    }
}
```

## References

### Uses / Redirects To
- [I/O Index](README.md) — Parent `solix.io` category overview.
- [Stream Interface](stream_interface.md) — Base `IStream` contract written to by `StreamWriter`.
- [ARC Memory Model](../../runtime/memory/arc.md) — Deterministic reference counting governing `~StreamWriter()`.

### Used By / Referenced From
- [I/O Index](README.md) — Indexes `StreamWriter` as the text-writing decorator over `IStream`.
- [File Stream](file_stream.md) — Pairs with `StreamWriter` for writing text lines to OS files.
- [Memory Stream](memory_stream.md) — Pairs with `StreamWriter` for building in-memory text payloads.
