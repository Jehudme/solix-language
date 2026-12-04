# `solix.crypto` — Hex

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/crypto/Hex.slx`](../../../../libraries/solixlib/src/crypto/Hex.slx), [`libraries/solixlib/natives/solixlib_native/src/crypto.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/crypto.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`Hex` is a stateless static codec in `package solix.crypto;` for converting raw `int8[]` byte arrays to and from hexadecimal [`String`](../core/string.md) representations. All operations are exposed as `public static` methods with no instance state, allocating fresh `String` or `int8[]` outputs governed by standard deterministic ARC lifetime management.

Pure Solix guards in `Hex.slx` normalize `null` inputs and `string`-to-`String` wrappers, while the byte-to-nibble conversion loops execute in `crypto.rs` inside [`__native_solixlib`](../packaging/native_companion.md). Encoding formats every byte as two lowercase hexadecimal characters (`0`–`9`, `a`–`f`), whereas decoding accepts both lowercase and uppercase hexadecimal digits after trimming leading and trailing whitespace.

> [!NOTE]
> `Hex::encode` produces lowercase output (`{byte:02x}`), matching the lowercase digest formatting used by `Hash::sha256_hex`, `Hash::sha1_hex`, and `Hash::md5_hex`.

## Hexadecimal Encoding

`Hex` exposes one static encoding method for raw byte arrays:

```solix
public static String encode(int8[] byte_data)
```

`Hex::encode(int8[] byte_data)` returns `new String("")` immediately if `byte_data` is `null` or if `native_encode` returns `null`. For non-null arrays, `crypto_native_hex_encode` formats each byte as two lowercase hexadecimal digits, returning a `String` of length `byte_data.length * 2`.

## Hexadecimal Decoding

`Hex` exposes two static decoding overloads accepting `String` and `string`:

```solix
public static int8[] decode(String hex_string)
public static int8[] decode(string hex_string)
```

Passing `null` (or a `String` whose `data` is `null`) returns an empty `new int8[0]`. For non-null inputs, `Hex::decode` passes `hex_string.to_chars()` to `Hex::native_decode`. In `Hex.slx`, if `native_decode` returns `null`, the method throws [`FormatException`](../core/exceptions.md) with `"Invalid hexadecimal string format: " + hex_string.to_string()`.

Inside `crypto.rs`, `hex_decode` trims leading and trailing whitespace (`hex_str.trim()`), verifies that the cleaned string has an even byte length, and parses each pair of ASCII characters with `to_digit(16)`. When `hex_decode` returns `None` (on odd-length input or non-hexadecimal characters), `crypto_native_hex_decode` applies `.unwrap_or_default()` and allocates an empty `int8[0]` rather than returning `SolixCValue::null()`, so malformed hex strings yield `new int8[0]` under `solixlib_native`.

## Usage Example

```solix
package examples.crypto.hex;

import solix.core.String;
import solix.crypto.Hex;
import solix.io.Console;

public class Main {
    public static int32 main() {
        int8[] payload_bytes = new int8[4];
        payload_bytes[0] = (int8)0x4A;
        payload_bytes[1] = (int8)0x7F;
        payload_bytes[2] = (int8)0x00;
        payload_bytes[3] = (int8)0x2B;

        String hex_output = Hex::encode(payload_bytes);
        int8[] decoded_bytes = Hex::decode(hex_output);

        Console::write_line("Hex: " + hex_output);
        Console::write_line("Decoded length: " + String::from_int32(decoded_bytes.length));
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Crypto Index](README.md) — Parent `solix.crypto` category overview indexing cryptographic and encoding utilities.
- [Native Companion Library (`__native_solixlib`)](../packaging/native_companion.md) — Documents the `crypto.rs` C-ABI native bridge implementing Hex encoding and decoding.
- [`String`](../core/string.md) — Documents the `String` class used for hexadecimal text representations.
- [`FormatException`](../core/exceptions.md) — Documents the exception type referenced by `Hex::decode`.

### Used By / Referenced From
- [Crypto Index](README.md) — Parent category index linking to this specification.
- [`Hash`](hash.md) — Shares `crypto.rs` lowercase hexadecimal formatting conventions for digest hex helpers.
