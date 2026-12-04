# `solix.crypto` — Base64

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/crypto/Base64.slx`](../../../../libraries/solixlib/src/crypto/Base64.slx), [`libraries/solixlib/natives/solixlib_native/src/crypto.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/crypto.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`Base64` is a stateless static utility class in `package solix.crypto;` providing standard RFC 4648 Base64 encoding and decoding for raw `int8[]` byte arrays and UTF-8 text. Because `Base64` exposes only `public static` methods and allocates fresh [`String`](../core/string.md) or `int8[]` outputs on each call, callers never manage mutable codec instances; returned buffers and strings are governed by standard deterministic ARC lifetime rules.

Managed Solix wrappers in `Base64.slx` handle `null` argument guards, `string`-to-`String` normalization, and `char[]` extraction via `to_chars()`, while the bit-packing and unpacking loops execute inside `crypto.rs` in [`__native_solixlib`](../packaging/native_companion.md). The native codec uses the standard 64-character alphabet (`A`–`Z`, `a`–`z`, `0`–`9`, `+`, `/`) with `'='` padding rather than URL-safe (`-`, `_`) variants.

> [!NOTE]
> During decoding, `crypto.rs` trims leading and trailing whitespace, ignores embedded whitespace characters, and stops reading at the first `'='` padding character.

## Encoding Methods

`Base64` provides three static encoding methods covering raw byte arrays and text strings:

```solix
public static String encode(int8[] byte_data)
public static String encode_string(String input_text)
public static String encode_string(string input_text)
```

`Base64::encode(int8[] byte_data)` converts `byte_data` into a standard Base64 `String`, packing every 3 input bytes into 4 output characters and emitting `'='` or `"=="` padding when the input length is not a multiple of 3. If `byte_data` is `null` or `native_encode` returns `null`, `encode` returns an empty `new String("")`.

`Base64::encode_string(String input_text)` and `Base64::encode_string(string input_text)` encode the UTF-8 bytes of `input_text` into Base64. Passing `null` (or a `String` whose `data` is `null`) returns `new String("")`. Inside `crypto.rs`, `crypto_native_base64_encode_string` reads the UTF-8 string from the guest `char[]` buffer and runs `base64_encode(text.as_bytes())`.

## Decoding Methods and Error Handling

`Base64` provides four static decoding methods returning either raw bytes or a decoded UTF-8 `String`:

```solix
public static int8[] decode(String base64_text)
public static int8[] decode(string base64_text)
public static String decode_to_string(String base64_text)
public static String decode_to_string(string base64_text)
```

Both `decode` and `decode_to_string` return an empty `new int8[0]` or `new String("")` immediately when passed `null` (or a `String` with `null` `data`). Otherwise, they invoke `native_decode` or `native_decode_to_string` on `base64_text.to_chars()`. In `Base64.slx`, if the native call returns `null`, the wrapper throws [`FormatException`](../core/exceptions.md) with `"Invalid Base64 sequence: " + base64_text.to_string()`.

In the current `crypto.rs` implementation, `crypto_native_base64_decode` and `crypto_native_base64_decode_to_string` unwrap invalid-character failures (`base64_decode(...).unwrap_or_default()`) and invalid UTF-8 sequences (`String::from_utf8(...).unwrap_or_default()`) to an empty `Vec<u8>` or empty `String`, allocating a non-null zero-length Solix array rather than returning `SolixCValue::null()`. Consequently, malformed Base64 characters yield an empty `int8[0]` or `""` under `solixlib_native` unless a native provider returns `null`.

## Usage Example

```solix
package examples.crypto.base64;

import solix.core.String;
import solix.crypto.Base64;
import solix.io.Console;

public class Main {
    public static int32 main() {
        String source_text = new String("Solix VM");
        String encoded_text = Base64::encode_string(source_text);
        String decoded_text = Base64::decode_to_string(encoded_text);

        Console::write_line("Encoded: " + encoded_text);
        Console::write_line("Decoded: " + decoded_text);

        int8[] raw_bytes = new int8[3];
        raw_bytes[0] = (int8)1;
        raw_bytes[1] = (int8)2;
        raw_bytes[2] = (int8)3;

        String encoded_bytes = Base64::encode(raw_bytes);
        int8[] roundtrip_bytes = Base64::decode(encoded_bytes);
        Console::write_line("Byte count: " + String::from_int32(roundtrip_bytes.length));
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Crypto Index](README.md) — Parent `solix.crypto` category overview indexing cryptographic and encoding utilities.
- [Native Companion Library (`__native_solixlib`)](../packaging/native_companion.md) — Documents the `crypto.rs` C-ABI native bridge implementing Base64 encoding and decoding.
- [`String`](../core/string.md) — Documents the `String` class used for Base64 text inputs and outputs.
- [`FormatException`](../core/exceptions.md) — Documents the exception type referenced by `Base64::decode` and `Base64::decode_to_string`.

### Used By / Referenced From
- [Crypto Index](README.md) — Parent category index linking to this specification.
