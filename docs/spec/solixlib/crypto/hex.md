# `solix.crypto` — Hex

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/crypto/Hex.slx`](../../../../../libraries/solixlib/src/crypto/Hex.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Hexadecimal byte encoding & decoding (`Hex`).

> [!NOTE]
> **Package:** `package solix.crypto;` | **Declarations:** class `Hex`
> **Implementation Boundary:** Native-backed via `private static native` -> `__native_solixlib` (`solixlib_native`).

## Exported Public Signatures (Excerpt)
- `static String encode(int8[] byte_data)`
- `static int8[] decode(String hex_string)`
- `static int8[] decode(string hex_string)`

---

## References

### Uses / Redirects To
- [Crypto Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.

### Used By / Referenced From
- [Crypto Index](README.md) — Parent module category.
