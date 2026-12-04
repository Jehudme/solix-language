# Networking Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/net/`](../../../../libraries/solixlib/src/net/), [`libraries/solixlib/natives/solixlib_native/src/net_bridge.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/net_bridge.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix.net` namespace provides the networking primitives of the Solix Standard Library (`solixlib`), spanning connection-oriented TCP servers and clients, connectionless UDP datagram sockets, typed network exceptions, and a pure-Solix HTTP/1.1 client. Applications import types from `package solix.net;` to bind server ports, exchange byte buffers or UTF-8 strings over sockets, and issue HTTP requests without interacting directly with platform socket APIs.

At the transport layer, [TcpListener](tcp_listener.md), [TcpStream](tcp_stream.md), and [UdpSocket](udp_socket.md) are lightweight managed wrappers holding an `int64 socket_id` handle. All underlying OS descriptors live inside [`net_bridge.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/net_bridge.rs) in a process-global `SOCKET_MAP` guarded by `Mutex` and keyed by monotonically increasing `int64` identifiers starting at `1`. Each managed socket class implements a deterministic `~ClassName()` destructor that delegates to `close()`, ensuring that when Automatic Reference Counting (ARC) drops the final reference to a socket object, its native entry is removed from `SOCKET_MAP` and the underlying Rust `std::net` handle is closed immediately.

Above raw sockets, [HttpClient](http_client.md) and `HttpResponse` implement HTTP/1.1 request framing, header normalization, `Content-Length` reads, and `Transfer-Encoding: chunked` decoding entirely in pure Solix bytecode on top of `TcpStream`. Because `solixlib_native` does not embed a TLS stack, `HttpClient` validates URLs prior to opening a connection and rejects `https://` or non-`http://` schemes with a catchable `[E0333]` [NetworkException](network_exception.md).

> [!NOTE]
> Socket validation guards in Solix bytecode throw catchable `[E0333]` `NetworkException` instances, whereas low-level OS I/O failures inside `net_bridge.rs` invoke `set_native_error`, surfacing as `RuntimeError::NativeFunctionError` (`R0015`). See [Native Companion](../packaging/native_companion.md) for the `__native_solixlib` FFI boundary and [Stdlib Errors (`E0330`–`E0334`)](../errors/stdlib_errors.md) for diagnostic propagation rules.

## Module Types

| Spec | Backing Source | Description |
| :--- | :--- | :--- |
| [HttpClient & HttpResponse](http_client.md) | [`HttpClient.slx`](../../../../libraries/solixlib/src/net/HttpClient.slx) | Pure-Solix HTTP/1.1 client and response container supporting `Content-Length` and chunked bodies (`[E0333]` on `https://`). |
| [TcpListener](tcp_listener.md) | [`TcpListener.slx`](../../../../libraries/solixlib/src/net/TcpListener.slx) | Native-backed TCP server listener (`bind`, `accept`, `close`, deterministic `~TcpListener()`). |
| [TcpStream](tcp_stream.md) | [`TcpStream.slx`](../../../../libraries/solixlib/src/net/TcpStream.slx) | Native-backed bidirectional TCP stream (`connect`, `connect_timeout`, `read`, `write`, socket timeouts). |
| [UdpSocket](udp_socket.md) | [`UdpSocket.slx`](../../../../libraries/solixlib/src/net/UdpSocket.slx) | Native-backed connectionless UDP datagram socket (`bind`, `send_to`, `recv_from`, socket timeouts). |
| [NetworkException](network_exception.md) | [`NetworkException.slx`](../../../../libraries/solixlib/src/net/NetworkException.slx) | Pure-Solix `Exception` subclass raised for `[E0333]` transport and HTTP validation errors. |

---

## References

### Uses / Redirects To
- [HttpClient & HttpResponse](http_client.md) — Specifies the pure-Solix HTTP/1.1 client, request/response framing, chunked decoding, and URL scheme validation.
- [TcpListener](tcp_listener.md) — Specifies TCP server socket binding, connection acceptance, and `~TcpListener()` descriptor cleanup.
- [TcpStream](tcp_stream.md) — Specifies bidirectional TCP stream connections, timeout configuration, and byte/string I/O.
- [UdpSocket](udp_socket.md) — Specifies connectionless UDP datagram binding, sending, receiving, and timeout configuration.
- [NetworkException](network_exception.md) — Specifies the `Exception` subclass thrown for guest-level `[E0333]` networking failures.
- [Native Companion](../packaging/native_companion.md) — Documents the `solixlib_native` (`__native_solixlib`) C-ABI bridge and `SolixCValue` marshaling used by `net_bridge.rs`.
- [Stdlib Errors (`E0330`–`E0334`)](../errors/stdlib_errors.md) — Catalogs `[E0333]` guest `NetworkException` throws versus `set_native_error` (`R0015`) traps.

### Used By / Referenced From
- [Solixlib Index](../README.md) — Parent standard-library specification index routing networking readers to this namespace.
- [Solixlib Architecture](../../../architecture/solixlib.md) — Parent architecture monograph summarizing `SOCKET_MAP` descriptor management and `solix.net` layering.
