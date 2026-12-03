# `solix.crypto` — Hash

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/crypto/Hash.slx`](../../../../../libraries/solixlib/src/crypto/Hash.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
SHA-256 and cryptographic hashing utilities (`Hash`).

> [!NOTE]
> **Package:** `package solix.crypto;` | **Declarations:** class `Hash`
> **Implementation Boundary:** Native-backed via `private static native` -> `__native_solixlib` (`solixlib_native`).

## Exported Public Signatures (Excerpt)
- `static int8[] sha256(int8[] input_bytes)`
- `static String sha256_hex(String input_text)`
- `static String sha256_hex(string input_text)`
- `static int8[] sha1(int8[] input_bytes)`
- `static String sha1_hex(String input_text)`
- `static String sha1_hex(string input_text)`
- `static int8[] md5(int8[] input_bytes)`
- `static String md5_hex(String input_text)`
- `static String md5_hex(string input_text)`
- `static bool constant_time_equals(int8[] first_bytes, int8[] second_bytes)`

---

## References

### Uses / Redirects To
- [Crypto Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.

### Used By / Referenced From
- [Crypto Index](README.md) — Parent module category.
