# `solix.net` — Tcp Stream

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/net/TcpStream.slx`](../../../../../libraries/solixlib/src/net/TcpStream.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Connected TCP bidirectional socket stream (`E0333`).

> [!NOTE]
> **Package:** `package solix.net;` | **Declarations:** class `TcpStream`
> **Implementation Boundary:** Native-backed via `private static native` -> `__native_solixlib` (`solixlib_native`).

## Exported Public Signatures (Excerpt)
- `static TcpStream connect(string host_port)`
- `static TcpStream connect(String host_port)`
- `static TcpStream connect_timeout(string host_port, int32 timeout_ms)`
- `static TcpStream connect_timeout(String host_port, int32 timeout_ms)`
- `bool set_read_timeout(int32 timeout_ms)`
- `bool set_write_timeout(int32 timeout_ms)`
- `int32 write(int8[] buffer)`
- `int32 write_string(string text)`
- `int32 write_string(String text)`
- `int8[] read(int32 max_bytes)`
- `String read_string(int32 max_bytes)`
- `void close()`

---

## References

### Uses / Redirects To
- [Net Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.
- [Stdlib Errors](../errors/stdlib_errors.md) — `E0330`–`E0334` structured error codes.

### Used By / Referenced From
- [Net Index](README.md) — Parent module category.
