# Networking Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/net/`](../../../../../libraries/solixlib/src/net/) |
| **Last Verified** | `2026-12-03` |

## Summary
HTTP/1.1 client (`http://`, chunked responses), TCP listener/stream, UDP datagram sockets, and `NetworkException` (`E0333`) (`solix.net`).

## Module Types

| Spec | Description |
| :--- | :--- |
| [http_client](http_client.md) | `HttpClient` & `HttpResponse` supporting chunked/content-length bodies (`E0333` on `https://` without TLS). |
| [tcp_listener](tcp_listener.md) | Bound TCP server listener (`E0333`). |
| [tcp_stream](tcp_stream.md) | Connected TCP bidirectional socket stream (`E0333`). |
| [udp_socket](udp_socket.md) | Connectionless UDP datagram socket (`E0333`). |
| [network_exception](network_exception.md) | `NetworkException` raised across socket/HTTP failures. |

---

## References

### Uses / Redirects To
- [http_client](http_client.md) — `HttpClient` & `HttpResponse` supporting chunked/content-length bodies (`E0333` on `h
- [tcp_listener](tcp_listener.md) — Bound TCP server listener (`E0333`).
- [tcp_stream](tcp_stream.md) — Connected TCP bidirectional socket stream (`E0333`).
- [udp_socket](udp_socket.md) — Connectionless UDP datagram socket (`E0333`).
- [network_exception](network_exception.md) — `NetworkException` raised across socket/HTTP failures.
- [Packaging Native Companion](../packaging/native_companion.md) — Native `__native_solixlib` backing boundary.

### Used By / Referenced From
- [Solixlib Index](../README.md) — Parent stdlib tree.
