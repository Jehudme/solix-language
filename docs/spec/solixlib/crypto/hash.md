# `solix.crypto` — Hash

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/crypto/Hash.slx`](../../../../libraries/solixlib/src/crypto/Hash.slx), [`libraries/solixlib/natives/solixlib_native/src/crypto.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/crypto.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`Hash` is a stateless static class in `package solix.crypto;` that computes cryptographic message digests (SHA-256, SHA-1, and MD5) and performs constant-time byte-array comparisons. Every method is declared `public static`, so callers invoke digest routines directly via `Hash::` without allocating or finalizing state objects; returned `int8[]` digest arrays and [`String`](../core/string.md) hex digests are managed by standard deterministic ARC.

Across the pure Solix / [`__native_solixlib`](../packaging/native_companion.md) boundary, `Hash.slx` performs `null` input normalization and implements `constant_time_equals` directly in Solix bytecode, whereas the compression functions (`sha256_digest`, `sha1_digest`, and `md5_digest`) execute in Rust inside `crypto.rs` without external dependencies. All `*_hex` variants format their digest bytes as lowercase two-character hexadecimal strings via `hex_encode`.

> [!WARNING]
> SHA-1 and MD5 have well-known collision vulnerabilities and are provided solely for legacy interoperability and non-security checksums. Use `Hash::sha256` or `Hash::sha256_hex` for integrity verification and pair raw digest comparisons with `Hash::constant_time_equals`.

## SHA-256 Digest Functions

`Hash` provides raw-byte and lowercase hexadecimal SHA-256 (FIPS 180-4) digest functions:

```solix
public static int8[] sha256(int8[] input_bytes)
public static String sha256_hex(String input_text)
public static String sha256_hex(string input_text)
```

`Hash::sha256(int8[] input_bytes)` returns a 32-byte `int8[]` digest computed by `sha256_digest` in `crypto.rs` using big-endian 32-bit word packing and 64 compression rounds. If `input_bytes` is `null`, `Hash::sha256` returns an empty `new int8[0]` rather than throwing.

`Hash::sha256_hex(String input_text)` and `Hash::sha256_hex(string input_text)` hash the UTF-8 bytes of `input_text` and return a 64-character lowercase hexadecimal `String`. Passing `null` (or a `String` whose `data` is `null`) or receiving `null` from `native_sha256_hex` returns `new String("")`.

## Legacy Digest Functions (`SHA-1` and `MD5`)

For legacy checksums and protocol compatibility, `Hash` also exposes SHA-1 (RFC 3174) and MD5 (RFC 1321) overloads:

```solix
public static int8[] sha1(int8[] input_bytes)
public static String sha1_hex(String input_text)
public static String sha1_hex(string input_text)
public static int8[] md5(int8[] input_bytes)
public static String md5_hex(String input_text)
public static String md5_hex(string input_text)
```

`Hash::sha1(int8[] input_bytes)` produces a 20-byte `int8[]` digest (big-endian state output), and `Hash::sha1_hex` produces a 40-character lowercase hexadecimal `String`. `Hash::md5(int8[] input_bytes)` produces a 16-byte `int8[]` digest (little-endian word parsing and output), and `Hash::md5_hex` produces a 32-character lowercase hexadecimal `String`. Mirroring `sha256`, passing `null` `input_bytes` returns `new int8[0]`, and passing `null` text returns `new String("")`.

## Constant-Time Byte Comparison

`Hash::constant_time_equals` compares two byte arrays without short-circuiting on the first differing byte:

```solix
public static bool constant_time_equals(int8[] first_bytes, int8[] second_bytes)
```

If either `first_bytes` or `second_bytes` is `null`, the method returns `first_bytes == second_bytes` (`true` only when both are `null`). If `first_bytes.length != second_bytes.length`, it returns `false` immediately. Otherwise, it iterates over every byte index in pure Solix bytecode, accumulating `(first_val ^ second_val)` into `difference_accumulator` with bitwise OR (`|`), and returns `difference_accumulator == 0`.

## Usage Example

```solix
package examples.crypto.hash;

import solix.core.String;
import solix.crypto.Hash;
import solix.io.Console;

public class Main {
    public static int32 main() {
        String message_text = new String("solix-package-payload");
        String sha256_digest_hex = Hash::sha256_hex(message_text);
        Console::write_line("SHA-256: " + sha256_digest_hex);

        int8[] first_sample = new int8[4];
        first_sample[0] = (int8)10;
        first_sample[1] = (int8)20;
        first_sample[2] = (int8)30;
        first_sample[3] = (int8)40;

        int8[] digest_one = Hash::sha256(first_sample);
        int8[] digest_two = Hash::sha256(first_sample);

        bool digests_match = Hash::constant_time_equals(digest_one, digest_two);
        Console::write_line("Digests match: " + String::from_bool(digests_match));
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Crypto Index](README.md) — Parent `solix.crypto` category overview indexing cryptographic and encoding utilities.
- [Native Companion Library (`__native_solixlib`)](../packaging/native_companion.md) — Documents the `crypto.rs` C-ABI native bridge implementing SHA-256, SHA-1, and MD5.
- [`Hex`](hex.md) — Documents the hexadecimal codec used to format raw byte digests.
- [`String`](../core/string.md) — Documents the `String` class returned by `sha256_hex`, `sha1_hex`, and `md5_hex`.

### Used By / Referenced From
- [Crypto Index](README.md) — Parent category index linking to this specification.
