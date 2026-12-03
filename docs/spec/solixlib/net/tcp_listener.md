# `solix.net` — Tcp Listener

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/net/TcpListener.slx`](../../../../../libraries/solixlib/src/net/TcpListener.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Bound TCP server listener (`E0333`).

> [!NOTE]
> **Package:** `package solix.net;` | **Declarations:** class `TcpListener`
> **Implementation Boundary:** Native-backed via `private static native` -> `__native_solixlib` (`solixlib_native`).

## Exported Public Signatures (Excerpt)
- `static TcpListener bind(string host_port)`
- `static TcpListener bind(String host_port)`
- `TcpStream accept()`
- `void close()`

---

## References

### Uses / Redirects To
- [Net Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.
- [Stdlib Errors](../errors/stdlib_errors.md) — `E0330`–`E0334` structured error codes.

### Used By / Referenced From
- [Net Index](README.md) — Parent module category.
