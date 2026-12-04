# `solix.compress` — Zlib

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/compress/Zlib.slx`](../../../../libraries/solixlib/src/compress/Zlib.slx), [`libraries/solixlib/natives/solixlib_native/src/compress_bridge.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/compress_bridge.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `Zlib` class in `solix.compress` provides RFC 1950 zlib-framed compression and decompression for `int8[]` byte arrays and text strings. Positioned between [`Deflate`](deflate.md) (unframed RFC 1951 bitstreams) and [`Gzip`](gzip.md) (10-byte RFC 1952 file headers with CRC-32), `Zlib` wraps DEFLATE streams in a compact 2-byte `CMF`/`FLG` header and a 4-byte big-endian Adler-32 checksum trailer, making it well suited for network protocols, PNG/PDF streams, and compact in-memory envelopes that require fast integrity checking with minimal framing overhead.

`Zlib` is a stateless static class without public constructors or instance state. Its pure Solix methods handle `null` buffer checks and `String`/`char[]`/`int8[]` conversions before invoking `private static native` entrypoints (`native_compress` and `native_decompress`) implemented in [`compress_bridge.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/compress_bridge.rs) inside [`__native_solixlib`](../packaging/native_companion.md).

Inside `compress_bridge.rs`, `zlib_native_compress` and `zlib_native_decompress` delegate to `flate2::write::ZlibEncoder` (configured with `Compression::default()`) and `flate2::read::ZlibDecoder`. Decompressed and compressed byte arrays are allocated directly on the VM's Automatic Reference Counting (ARC) heap via `alloc_solix_bytes`, ensuring deterministic memory reclamation with no native handle leaks.

> [!NOTE]
> `Zlib` validates the 2-byte `CMF`/`FLG` header check bits and 4-byte Adler-32 trailer on decompression. Payloads produced by [`Gzip`](gzip.md) or raw [`Deflate`](deflate.md) are rejected by `ZlibDecoder` and trigger an `[E0334]` native error (`R0015`).

## Public Static Methods and Framing Semantics

`Zlib` exposes five `public static` methods matching the shared `solix.compress` codec interface:

```solix
public static int8[] compress(int8[] uncompressed_data)
public static int8[] decompress(int8[] compressed_data)
public static int8[] compress_string(string text)
public static int8[] compress_string(String text)
public static String decompress_to_string(int8[] compressed_data)
```

`Zlib::compress(int8[] uncompressed_data)` returns `new int8[0]` in pure Solix when `uncompressed_data == null`; otherwise it calls `Zlib::native_compress(uncompressed_data)`. In `compress_bridge.rs`, `zlib_native_compress` reads the guest byte array via `read_solix_bytes`, encodes it with `ZlibEncoder::new(Vec::new(), Compression::default())`, and returns the RFC 1950 framed buffer allocated via `alloc_solix_bytes` (or `SolixCValue::null()` if encoding fails).

`Zlib::decompress(int8[] compressed_data)` returns `new int8[0]` when `compressed_data == null`; otherwise it calls `Zlib::native_decompress(compressed_data)`, which feeds the input slice into `ZlibDecoder::new(&input_bytes[..])` and reads all decompressed bytes while verifying the `CMF`/`FLG` header and Adler-32 trailer.

`Zlib::compress_string(string text)` normalizes a `null` primitive `string` to `new String("")` and forwards to `Zlib::compress_string(String text)`. That overload returns `new int8[0]` if `text == null || text.data == null`; otherwise it converts `text.to_chars()` into `int8[]` via per-element `(int8)` casts and delegates to `Zlib::compress`. Symmetrically, `Zlib::decompress_to_string(int8[] compressed_data)` calls `Zlib::decompress(compressed_data)`, casts each `int8` byte to `char`, and returns `new String(chars)`.

## Native Registration and `[E0334]` Error Behavior

In `compress_bridge.rs`, `register_compress_natives` binds `zlib_native_compress` under `"Zlib_native_compress"`, `"solix_compress_Zlib_native_compress"`, and `"Zlib::native_compress"`, and binds `zlib_native_decompress` under `"Zlib_native_decompress"`, `"solix_compress_Zlib_native_decompress"`, and `"Zlib::native_decompress"`.

When `ZlibDecoder::read_to_end` rejects an invalid `CMF`/`FLG` header, truncated stream, or Adler-32 checksum mismatch, `zlib_native_decompress` formats `"[E0334] Failed to decompress buffer using algorithm 'zlib': <read_error>"` and passes it to `set_native_error`, raising `RuntimeError::NativeFunctionError` (`R0015`) in `solix-runtime`.

> [!WARNING]
> `set_native_error` raises an uncatchable `R0015` VM trap rather than a guest `CompressionException`. Validate untrusted zlib headers and payload integrity before invoking `Zlib::decompress` or `Zlib::decompress_to_string` when graceful error recovery is required.

## Usage Example

```solix
package zlib_demo;

import solix.compress.Zlib;
import solix.core.String;
import solix.io.Console;

public class Main {
    public static int32 main() {
        String source_text = new String("RFC 1950 zlib stream with Adler-32 checksum");
        int8[] compressed_bytes = Zlib::compress_string(source_text);
        String restored_text = Zlib::decompress_to_string(compressed_bytes);

        Console::println("Zlib byte count: " + String::from_int(compressed_bytes.length));
        Console::println("Restored text: " + restored_text);

        int8[] empty_output = Zlib::compress(null);
        Console::println("Null compress length: " + String::from_int(empty_output.length));
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Compress Index](README.md) — Parent category overview comparing `Zlib`, `Gzip`, and `Deflate` wire framing.
- [`Gzip`](gzip.md) — RFC 1952 gzip-framed codec and `CompressionException` declaration.
- [`Deflate`](deflate.md) — Raw RFC 1951 DEFLATE codec without container headers or checksums.
- [Native Companion (`__native_solixlib`)](../packaging/native_companion.md) — Documents `compress_bridge.rs` symbol registration and `SolixVmContext` heap helpers.
- [Stdlib Errors (`E0330`–`E0334`)](../errors/stdlib_errors.md) — Specifies `[E0334]` decompression error reporting (`R0015`).

### Used By / Referenced From
- [Compress Index](README.md) — Indexes `Zlib` as the RFC 1950 codec in `solix.compress`.
