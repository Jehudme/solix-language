# `solix.net` — Udp Socket

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/net/UdpSocket.slx`](../../../../../libraries/solixlib/src/net/UdpSocket.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Connectionless UDP datagram socket (`E0333`).

> [!NOTE]
> **Package:** `package solix.net;` | **Declarations:** class `UdpSocket`
> **Implementation Boundary:** Native-backed via `private static native` -> `__native_solixlib` (`solixlib_native`).

## Exported Public Signatures (Excerpt)
- `static UdpSocket bind(string host_port)`
- `static UdpSocket bind(String host_port)`
- `int32 send_to(int8[] buffer, string target_address)`
- `int32 send_to(int8[] buffer, String target_address)`
- `int8[] recv_from(int32 max_bytes)`
- `bool set_read_timeout(int32 timeout_ms)`
- `bool set_write_timeout(int32 timeout_ms)`
- `void close()`

---

## References

### Uses / Redirects To
- [Net Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.
- [Stdlib Errors](../errors/stdlib_errors.md) — `E0330`–`E0334` structured error codes.

### Used By / Referenced From
- [Net Index](README.md) — Parent module category.
