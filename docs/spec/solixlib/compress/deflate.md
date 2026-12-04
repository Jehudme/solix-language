# `solix.compress` — Deflate

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/compress/Deflate.slx`](../../../../libraries/solixlib/src/compress/Deflate.slx), [`libraries/solixlib/natives/solixlib_native/src/compress_bridge.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/compress_bridge.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `Deflate` class in `solix.compress` provides static methods for compressing and decompressing raw DEFLATE (RFC 1951) byte streams and text strings. Unlike [`Gzip`](gzip.md) (RFC 1952) and [`Zlib`](zlib.md) (RFC 1950), `Deflate` emits and consumes unframed DEFLATE bitstreams without container headers, magic bytes, or trailing CRC-32/Adler-32 integrity checksums, making it suitable for protocols and archive formats (such as ZIP entries or custom framed payloads) that supply their own metadata and verification.

`Deflate` is a stateless utility class with no public constructors or instance fields. Its pure Solix methods handle `null` argument normalization and `String`/`char[]`/`int8[]` conversions, then delegate binary stream encoding and decoding through `private static native int8[] native_compress(int8[] data)` and `private static native int8[] native_decompress(int8[] data)` into [`compress_bridge.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/compress_bridge.rs) in [`__native_solixlib`](../packaging/native_companion.md).

Inside `compress_bridge.rs`, `deflate_native_compress` and `deflate_native_decompress` wrap `flate2::write::DeflateEncoder` (using `Compression::default()`) and `flate2::read::DeflateDecoder`. Output buffers are allocated directly on the VM's Automatic Reference Counting (ARC) heap via `alloc_solix_bytes`, returning a managed `int8[]` array owned by the caller with no native handle cleanup required.

> [!NOTE]
> Because raw DEFLATE streams carry no header or checksum trailer, `Deflate` cannot detect framing mismatches unless the bitstream itself violates RFC 1951 syntax. When payload integrity verification or standard `.gz`/zlib headers are needed, prefer [`Gzip`](gzip.md) or [`Zlib`](zlib.md).

## Public Static Methods and Framing Semantics

`Deflate` exposes five `public static` methods covering raw `int8[]` buffers, primitive `string` literals, and [`String`](../core/string.md) objects:

```solix
public static int8[] compress(int8[] uncompressed_data)
public static int8[] decompress(int8[] compressed_data)
public static int8[] compress_string(string text)
public static int8[] compress_string(String text)
public static String decompress_to_string(int8[] compressed_data)
```

`Deflate::compress(int8[] uncompressed_data)` returns `new int8[0]` immediately in pure Solix if `uncompressed_data == null`; otherwise it invokes `Deflate::native_compress(uncompressed_data)`. In `compress_bridge.rs`, `deflate_native_compress` reads the guest byte slice via `read_solix_bytes`, writes all bytes into `DeflateEncoder::new(Vec::new(), Compression::default())`, finishes the stream, and allocates the resulting `int8[]` via `alloc_solix_bytes` (returning `null` if encoder write or finish fails).

`Deflate::decompress(int8[] compressed_data)` returns `new int8[0]` if `compressed_data == null`; otherwise it invokes `Deflate::native_decompress(compressed_data)`, which feeds the input slice into `DeflateDecoder::new(&input_bytes[..])` and reads to completion into a `Vec<u8>` before returning the newly allocated guest `int8[]`.

`Deflate::compress_string(string text)` wraps a `null` primitive `string` as `new String("")` and forwards to `Deflate::compress_string(String text)`. That overload returns `new int8[0]` when `text == null || text.data == null`; otherwise it extracts `char[] chars = text.to_chars()`, casts each `char` element to `int8`, and passes the resulting `int8[]` to `Deflate::compress`. Symmetrically, `Deflate::decompress_to_string(int8[] compressed_data)` calls `Deflate::decompress(compressed_data)`, casts each `int8` byte to `char`, and returns `new String(chars)`.

## Native Registration and `[E0334]` Error Behavior

In `compress_bridge.rs`, `register_compress_natives` binds `deflate_native_compress` under `"Deflate_native_compress"`, `"solix_compress_Deflate_native_compress"`, and `"Deflate::native_compress"`, and binds `deflate_native_decompress` under `"Deflate_native_decompress"`, `"solix_compress_Deflate_native_decompress"`, and `"Deflate::native_decompress"`.

When `DeflateDecoder::read_to_end` fails on truncated, malformed, or non-DEFLATE input bytes, `deflate_native_decompress` formats `"[E0334] Failed to decompress buffer using algorithm 'deflate': <read_error>"` and passes it to `set_native_error`. This surfaces in `solix-runtime` as an uncatchable `RuntimeError::NativeFunctionError` (`R0015`).

> [!WARNING]
> Because `set_native_error` raises an `R0015` VM trap rather than a guest `CompressionException`, Solix `try`/`catch` blocks cannot intercept `[E0334]` failures from `Deflate::decompress` or `Deflate::decompress_to_string`. Ensure compressed inputs are complete and originate from raw RFC 1951 DEFLATE streams before decompressing.

## Usage Example

```solix
package deflate_demo;

import solix.compress.Deflate;
import solix.core.String;
import solix.io.Console;

public class Main {
    public static int32 main() {
        String original_payload = new String("Raw RFC 1951 DEFLATE stream payload");
        int8[] compressed_bytes = Deflate::compress_string(original_payload);
        String restored_payload = Deflate::decompress_to_string(compressed_bytes);

        Console::println("Compressed byte count: " + String::from_int(compressed_bytes.length));
        Console::println("Restored text: " + restored_payload);

        int8[] empty_result = Deflate::decompress(null);
        Console::println("Null input length: " + String::from_int(empty_result.length));
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Compress Index](README.md) — Parent category overview comparing `Deflate`, `Gzip`, and `Zlib` wire framing.
- [`Gzip`](gzip.md) — RFC 1952 gzip-framed codec and `CompressionException` declaration.
- [`Zlib`](zlib.md) — RFC 1950 zlib-framed codec with Adler-32 checksum verification.
- [Native Companion (`__native_solixlib`)](../packaging/native_companion.md) — Documents `compress_bridge.rs` symbol registration and `SolixVmContext` heap helpers.
- [Stdlib Errors (`E0330`–`E0334`)](../errors/stdlib_errors.md) — Specifies `[E0334]` decompression error reporting (`R0015`).

### Used By / Referenced From
- [Compress Index](README.md) — Indexes `Deflate` as the raw RFC 1951 codec in `solix.compress`.
