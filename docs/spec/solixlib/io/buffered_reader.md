# `solix.io` — Buffered Reader

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/io/BufferedReader.slx`](../../../../libraries/solixlib/src/io/BufferedReader.slx) |
| **Last Verified** | `2026-12-03` |

## Summary

`BufferedReader` in `package solix.io;` is a pure-Solix decorator over [`IStream`](stream_interface.md) that batches small byte and line reads into an internal `int8[]` buffer. When reading from an OS-backed [`FileStream`](file_stream.md), calling `read_byte()` directly incurs a native FFI transition on every byte; `BufferedReader` amortizes those transitions by pulling blocks (defaulting to `4096` bytes) via `underlying_stream.read(...)` and serving subsequent `read()` and `read_line()` calls from memory.

`BufferedReader` also serves as the internal engine behind [`StreamReader`](stream_reader.md). Under Solix's Automatic Reference Counting ([ARC](../../runtime/memory/arc.md)), `BufferedReader` retains a strong reference to `underlying_stream` and defines a deterministic destructor `~BufferedReader()` that calls `this.close()`, closing the underlying `IStream` when the reader is no longer referenced.

> [!NOTE]
> **Pure Solix Implementation:** `BufferedReader` contains no `private static native` methods. All buffer management, unsigned byte normalization, and `\n` / `\r\n` line-ending handling execute in managed Solix code.

## Constructors, Buffering Mechanics & RAII Lifecycle

`BufferedReader` provides two public constructors and a deterministic destructor:

```solix
public BufferedReader(IStream stream)
public BufferedReader(IStream stream, int32 buffer_size)
```

The single-argument constructor initializes the reader with a `4096`-byte `internal_buffer`. The two-argument overload accepts a custom `buffer_size` when `buffer_size > 0`, and falls back to `4096` if `buffer_size <= 0`. Both constructors set `buffer_position = 0`, `buffer_length = 0`, and `closed_flag = false`.

### Buffering & Refill Mechanics

`BufferedReader` tracks four buffer fields: `internal_buffer` (`int8[]`), `buffer_capacity` (`int32`), `buffer_position` (`int32`), and `buffer_length` (`int32`). Whenever `read()` is invoked and `buffer_position >= buffer_length`, the private `fill_buffer()` helper resets `buffer_position = 0` and calls `this.underlying_stream.read(this.internal_buffer, 0, this.buffer_capacity)`, storing the number of bytes returned in `buffer_length`. If `buffer_length <= 0`, the underlying stream has reached EOF and `read()` returns `-1`. Otherwise `read()` fetches `internal_buffer[buffer_position]`, normalizes negative signed `int8` values to `0..255` (`if (character_value < 0) character_value = character_value + 256;`), increments `buffer_position`, and returns the `int32` value.

```solix
~BufferedReader() {
    this.close();
}
```

When ARC collects the `BufferedReader`, `~BufferedReader()` invokes `this.close()`, which idempotently closes `underlying_stream` and sets `closed_flag = true`.

## Instance Methods

### `read`

```solix
public int32 read()
```

Throws `IOException("Reader is closed")` if `this.closed_flag` is `true`. Otherwise returns the next byte from `internal_buffer` (refilling from `underlying_stream` when exhausted) zero-extended to `0..255` as an `int32`, or `-1` on EOF.

### `read_line`

```solix
public String read_line()
```

Throws `IOException("Reader is closed")` if `this.closed_flag` is `true`. Reads characters via `this.read()` into a [`StringBuilder`](../core/string_builder.md) until a line terminator or EOF is encountered:

- **EOF (`-1`):** If at least one character was read before EOF (`has_characters == true`), `read_line()` returns `line_builder.to_string()`. If EOF is reached immediately with zero characters read, it returns `null`.
- **LF (`10` / `'\n'`):** Consumes the newline and returns `line_builder.to_string()` without the `\n`.
- **CR (`13` / `'\r'`):** Checks whether `this.buffer_position < this.buffer_length` and, if the next buffered byte is `10` (`'\n'`), advances `buffer_position` by `1` to consume the `\r\n` pair before returning `line_builder.to_string()`.

> [!WARNING]
> Because `read_line()` checks for a trailing `\n` after `\r` only when `this.buffer_position < this.buffer_length`, a `\r\n` sequence that happens to straddle an exact `internal_buffer` refill boundary will treat `\r` as the end of the current line and `\n` at offset `0` of the next buffer as an empty line.

### `close`

```solix
public void close()
```

Idempotently closes `this.underlying_stream` when `!this.closed_flag` and sets `this.closed_flag = true`.

## Example

```solix
package app.io;

import solix.core.String;
import solix.io.BufferedReader;
import solix.io.Console;
import solix.io.FileMode;
import solix.io.FileStream;

public class Main {
    public static int32 main() {
        FileStream file_stream = new FileStream("data.csv", FileMode::READ);
        BufferedReader line_reader = new BufferedReader(file_stream, 8192);

        String row_text = line_reader.read_line();
        while (row_text != null) {
            Console::println(row_text.to_string());
            row_text = line_reader.read_line();
        }

        line_reader.close();
        return 0;
    }
}
```

## References

### Uses / Redirects To
- [I/O Index](README.md) — Parent `solix.io` category overview.
- [Stream Interface](stream_interface.md) — Base `IStream` contract buffered by `BufferedReader`.
- [String Builder](../core/string_builder.md) — Mutable character buffer used by `read_line()`.
- [ARC Memory Model](../../runtime/memory/arc.md) — Deterministic reference counting governing `~BufferedReader()`.

### Used By / Referenced From
- [I/O Index](README.md) — Indexes `BufferedReader` as the buffered text-reading decorator for `solix.io`.
- [Stream Reader](stream_reader.md) — Delegates `read()`, `read_line()`, `read_to_end()`, and `close()` to an internal `BufferedReader`.
- [File Stream](file_stream.md) — Commonly wrapped by `BufferedReader` to batch native OS reads.
