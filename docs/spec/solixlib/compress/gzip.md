# `solix.compress` — Gzip

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/compress/Gzip.slx`](../../../../libraries/solixlib/src/compress/Gzip.slx), [`libraries/solixlib/natives/solixlib_native/src/compress_bridge.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/compress_bridge.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `Gzip` module in `solix.compress` provides RFC 1952 gzip compression and decompression for `int8[]` buffers and strings, alongside the package-wide `CompressionException` class. Unlike [`Deflate`](deflate.md) (raw RFC 1951 streams) and [`Zlib`](zlib.md) (RFC 1950 2-byte header with Adler-32), `Gzip` wraps compressed DEFLATE data in a standard 10-byte gzip header (`0x1F 0x8B` magic, deflate method `8`) and an 8-byte trailer containing a CRC-32 checksum and uncompressed input size (`ISIZE`).

`Gzip` is a stateless static utility class whose pure Solix methods guard against `null` inputs and marshal `String`/`char[]` text conversions, delegating binary compression and decompression via `private static native` methods (`native_compress` and `native_decompress`) into [`compress_bridge.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/compress_bridge.rs) inside [`__native_solixlib`](../packaging/native_companion.md).

In `compress_bridge.rs`, `gzip_native_compress` and `gzip_native_decompress` use `flate2::write::GzEncoder` (`Compression::default()`) and `flate2::read::GzDecoder`. Result buffers are allocated on the VM's Automatic Reference Counting (ARC) heap via `alloc_solix_bytes`, so callers receive standard managed `int8[]` or `String` values with automatic memory reclamation and no native stream handles to close.

> [!NOTE]
> `Gzip.slx` also declares `public class CompressionException extends Exception` for the `solix.compress` package. While `CompressionException` is available to user code and wrapper layers, `compress_bridge.rs` currently reports decompression failures via `set_native_error` (`[E0334]`), which surfaces as an `R0015` VM trap.

## `CompressionException`

`Gzip.slx` defines `CompressionException` in `package solix.compress;` extending [`Exception`](../core/README.md) with three constructors:

```solix
public CompressionException() : super("Compression error")
public CompressionException(string message) : super(message)
public CompressionException(String message) : super((message != null) ? message.data : "")
```

The default constructor supplies `"Compression error"`, the `string` overload forwards the primitive message directly to `Exception`, and the `String` overload safely unwraps `message.data` or falls back to `""` when `message` is `null`.

## Public Static Methods and Framing Semantics

`Gzip` exports five `public static` methods for binary and text payloads:

```solix
public static int8[] compress(int8[] uncompressed_data)
public static int8[] decompress(int8[] compressed_data)
public static int8[] compress_string(string text)
public static int8[] compress_string(String text)
public static String decompress_to_string(int8[] compressed_data)
```

`Gzip::compress(int8[] uncompressed_data)` returns `new int8[0]` in pure Solix if `uncompressed_data == null`, and otherwise calls `Gzip::native_compress(uncompressed_data)`. Inside `compress_bridge.rs`, `gzip_native_compress` reads the guest byte array with `read_solix_bytes`, encodes it through `GzEncoder::new(Vec::new(), Compression::default())`, and returns the RFC 1952 gzip frame allocated via `alloc_solix_bytes` (or `SolixCValue::null()` if an internal write/finish error occurs).

`Gzip::decompress(int8[] compressed_data)` returns `new int8[0]` if `compressed_data == null`, and otherwise invokes `Gzip::native_decompress(compressed_data)`, which decodes the stream through `GzDecoder::new(&input_bytes[..])`, verifying the gzip header, DEFLATE bitstream, CRC-32 checksum, and `ISIZE` trailer.

`Gzip::compress_string(string text)` converts a `null` primitive `string` to `new String("")` and delegates to `Gzip::compress_string(String text)`. That overload returns `new int8[0]` if `text == null || text.data == null`; otherwise it converts `text.to_chars()` into `int8[]` by casting each `char` to `int8` and calls `Gzip::compress`. `Gzip::decompress_to_string(int8[] compressed_data)` calls `Gzip::decompress(compressed_data)`, casts each `int8` byte to `char`, and constructs `new String(chars)`.

## Native Registration and `[E0334]` Error Behavior

`register_compress_natives` in `compress_bridge.rs` registers `gzip_native_compress` under `"Gzip_native_compress"`, `"solix_compress_Gzip_native_compress"`, and `"Gzip::native_compress"`, and registers `gzip_native_decompress` under `"Gzip_native_decompress"`, `"solix_compress_Gzip_native_decompress"`, and `"Gzip::native_decompress"`.

If `GzDecoder::read_to_end` fails—due to missing `0x1F 0x8B` gzip magic bytes, truncated frames, CRC-32 mismatch, or `ISIZE` mismatch—`gzip_native_decompress` emits `"[E0334] Failed to decompress buffer using algorithm 'gzip': <read_error>"` via `set_native_error`, terminating execution with `RuntimeError::NativeFunctionError` (`R0015`).

> [!WARNING]
> Because `gzip_native_decompress` reports `[E0334]` via `set_native_error` (`R0015`), untrusted or truncated buffers cannot be caught with `try`/`catch (CompressionException)` in guest code. Validate gzip header bytes or payload completeness in Solix before calling `Gzip::decompress` on untrusted inputs.

## Usage Example

```solix
package gzip_demo;

import solix.compress.Gzip;
import solix.core.String;
import solix.io.Console;

public class Main {
    public static int32 main() {
        String source_text = new String("RFC 1952 gzip payload with CRC-32 verification");
        int8[] compressed_bytes = Gzip::compress_string(source_text);
        String restored_text = Gzip::decompress_to_string(compressed_bytes);

        Console::println("Gzip byte count: " + String::from_int(compressed_bytes.length));
        Console::println("Restored text: " + restored_text);

        int8[] raw_bytes = new int8[4];
        raw_bytes[0] = (int8)1;
        raw_bytes[1] = (int8)2;
        raw_bytes[2] = (int8)3;
        raw_bytes[3] = (int8)4;
        int8[] roundtrip_bytes = Gzip::decompress(Gzip::compress(raw_bytes));
        Console::println("Roundtrip byte count: " + String::from_int(roundtrip_bytes.length));
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Compress Index](README.md) — Parent category overview comparing `Gzip`, `Zlib`, and `Deflate` wire framing.
- [`Zlib`](zlib.md) — RFC 1950 zlib-framed codec with Adler-32 checksum verification.
- [`Deflate`](deflate.md) — Raw RFC 1951 DEFLATE codec without container headers or checksums.
- [Native Companion (`__native_solixlib`)](../packaging/native_companion.md) — Documents `compress_bridge.rs` symbol registration and `SolixVmContext` heap helpers.
- [Stdlib Errors (`E0330`–`E0334`)](../errors/stdlib_errors.md) — Specifies `[E0334]` decompression error reporting (`R0015`).

### Used By / Referenced From
- [Compress Index](README.md) — Indexes `Gzip` and `CompressionException` as the RFC 1952 codec in `solix.compress`.
- [Native Companion (`__native_solixlib`)](../packaging/native_companion.md) — References `Gzip` as a canonical example of `compress_bridge.rs` native delegation.
