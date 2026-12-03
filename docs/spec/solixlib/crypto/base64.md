# `solix.crypto` — Base64

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/crypto/Base64.slx`](../../../../../libraries/solixlib/src/crypto/Base64.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Standard/URL-safe Base64 encode & decode (`Base64`).

> [!NOTE]
> **Package:** `package solix.crypto;` | **Declarations:** class `Base64`
> **Implementation Boundary:** Native-backed via `private static native` -> `__native_solixlib` (`solixlib_native`).

## Exported Public Signatures (Excerpt)
- `static String encode(int8[] byte_data)`
- `static String encode_string(String input_text)`
- `static String encode_string(string input_text)`
- `static int8[] decode(String base64_text)`
- `static int8[] decode(string base64_text)`
- `static String decode_to_string(String base64_text)`
- `static String decode_to_string(string base64_text)`

---

## References

### Uses / Redirects To
- [Crypto Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.

### Used By / Referenced From
- [Crypto Index](README.md) — Parent module category.
