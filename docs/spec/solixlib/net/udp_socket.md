# `solix.net` — Udp Socket

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/net/UdpSocket.slx`](../../../../libraries/solixlib/src/net/UdpSocket.slx), [`libraries/solixlib/natives/solixlib_native/src/net_bridge.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/net_bridge.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

`UdpSocket` (`package solix.net;`) provides connectionless UDP datagram networking for Solix applications. Unlike [TcpStream](tcp_stream.md) and [TcpListener](tcp_listener.md), a `UdpSocket` binds to a local `host:port` endpoint and exchanges discrete datagram packets with arbitrary remote target addresses without establishing a persistent connection.

Each `UdpSocket` holds a `public int64 socket_id` handle pointing to a `SocketHandle::UdpSocket(std::net::UdpSocket)` entry inside `SOCKET_MAP` in [`net_bridge.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/net_bridge.rs). Under Automatic Reference Counting (ARC), `~UdpSocket()` calls `this.close()` deterministically, removing the socket from `SOCKET_MAP` via `UdpSocket::native_close(this.socket_id)` and resetting `this.socket_id` to `0`.

`UdpSocket::bind` validates non-null `host_port` inputs and positive native handles in Solix bytecode, throwing a catchable `[E0333]` [NetworkException](network_exception.md) on invalid arguments. Datagram I/O (`send_to`, `recv_from`) and timeout methods guard against closed handles or invalid lengths in Solix before delegating to `net_bridge.rs`.

> [!NOTE]
> `UdpSocket::recv_from(int32 max_bytes)` returns the received payload bytes as `int8[]` and discards the remote sender address (`_peer_addr`) inside `udp_socket_native_recv_from`. Protocols that require sender identification should encode peer metadata inside the datagram payload.

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `socket_id` | `int64` | — | Native `SOCKET_MAP` descriptor handle (`0` when closed). |
| `UdpSocket(int64 handle)` | `UdpSocket` | — | Wraps a raw native UDP socket handle. |
| `~UdpSocket()` | — | — | Deterministic ARC destructor calling `this.close()`. |
| `UdpSocket::bind(string \| String host_port)` | `UdpSocket` | `NetworkException` (`[E0333]`), `R0015` | Binds a UDP socket to local `"host:port"`. |
| `send_to(int8[] buffer, string \| String target_address)` | `int32` | `R0015` (`[E0333]`) on OS failure | Sends a datagram to `"host:port"` (`0` if `null` args or closed). |
| `recv_from(int32 max_bytes)` | `int8[]` | `R0015` (`[E0333]`) on OS failure | Receives a datagram payload up to `max_bytes` (empty `int8[0]` if closed or `<= 0`). |
| `set_read_timeout(int32 timeout_ms)` | `bool` | `R0015` (`[E0333]`) on OS failure | Configures or clears (`<= 0`) the receive timeout; returns `false` if closed. |
| `set_write_timeout(int32 timeout_ms)` | `bool` | `R0015` (`[E0333]`) on OS failure | Configures or clears (`<= 0`) the send timeout; returns `false` if closed. |
| `close()` | `void` | — | Idempotently releases the OS UDP socket and resets `socket_id` to `0`. |

## Construction, Ownership, and `close()` Lifecycle

```solix
public class UdpSocket {
    public int64 socket_id;

    public UdpSocket(int64 handle);
    ~UdpSocket();

    public static UdpSocket bind(string host_port);
    public static UdpSocket bind(String host_port);
    public int32 send_to(int8[] buffer, string target_address);
    public int32 send_to(int8[] buffer, String target_address);
    public int8[] recv_from(int32 max_bytes);
    public bool set_read_timeout(int32 timeout_ms);
    public bool set_write_timeout(int32 timeout_ms);
    public void close();
}
```

`UdpSocket` declares `public int64 socket_id` and `public UdpSocket(int64 handle)`, storing `this.socket_id = handle`. Callers create sockets using `UdpSocket::bind` rather than instantiating raw handles directly.

The `~UdpSocket()` destructor invokes `this.close()`, which checks `if (this.socket_id > 0)`, calls `UdpSocket::native_close(this.socket_id)`, and sets `this.socket_id = 0`. Explicit `close()` calls and ARC destruction are both idempotent and safe to combine.

## Binding, Sending, and Receiving Datagrams

`UdpSocket::bind(string host_port)` wraps non-null values in `new String(host_port)` (or `new String("")` if `null`) and delegates to `UdpSocket::bind(String host_port)`. The `String` overload throws `[E0333] NetworkException` (`"null host_port"`) when `host_port == null || host_port.data == null`, calls `UdpSocket::native_bind(host_port.to_chars())`, and throws `[E0333] NetworkException` (`"could not bind to " + host_port.to_string()`) if `handle <= 0`.

`send_to(int8[] buffer, string target_address)` and `send_to(int8[] buffer, String target_address)` transmit a datagram to the specified `"host:port"` destination. If `buffer == null || target_address == null || this.socket_id <= 0`, `send_to` returns `0` without calling native code; otherwise it invokes `native_send_to` and returns the `int32` byte count sent.

`recv_from(int32 max_bytes)` returns `new int8[0]` immediately if `this.socket_id <= 0 || max_bytes <= 0`; otherwise it calls `native_recv_from(this.socket_id, max_bytes)` to read a single incoming datagram truncated to the actual number of bytes received. `set_read_timeout(int32 timeout_ms)` and `set_write_timeout(int32 timeout_ms)` return `false` if `this.socket_id <= 0` and otherwise delegate to `net_bridge.rs`, where `timeout_ms <= 0` clears the timeout (`None`) and positive values set a millisecond `Duration`.

## Native Bridge Contract (`__native_solixlib`)

`UdpSocket` declares six `private static native` methods mapped by `register_net_natives` in `net_bridge.rs`: `native_bind(char[])` (`udp_socket_native_bind`), `native_send_to(int64, int8[], char[])` (`udp_socket_native_send_to`), `native_recv_from(int64, int32)` (`udp_socket_native_recv_from`), `native_set_read_timeout(int64, int32)` (`socket_native_set_read_timeout`), `native_set_write_timeout(int64, int32)` (`socket_native_set_write_timeout`), and `native_close(int64)` (`socket_native_close`).

> [!WARNING]
> In `net_bridge.rs`, OS-level errors during `udp_socket_native_send_to`, `udp_socket_native_recv_from`, or timeout configuration invoke `signal_net_error` (`set_native_error`), raising `RuntimeError::NativeFunctionError` (`R0015`) with `[E0333]`. See [Native Companion](../packaging/native_companion.md) and [Stdlib Errors (`E0330`–`E0334`)](../errors/stdlib_errors.md).

## Usage Example

```solix
package examples.net.udp_socket;

import solix.core.String;
import solix.io.Console;
import solix.net.NetworkException;
import solix.net.UdpSocket;

public class Main {
    public static int32 main() {
        try {
            UdpSocket socket = UdpSocket::bind("127.0.0.1:0");
            socket.set_read_timeout(1000);
            String payload = new String("hello-udp");
            int32 sent_count = socket.send_to(payload.to_utf8_bytes(), "127.0.0.1:9999");
            Console::println("Sent datagram bytes: " + sent_count);
            socket.close();
        } catch (NetworkException net_error) {
            Console::println("UDP bind failed: " + net_error.get_message());
            return 1;
        }
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Net Index](README.md) — Parent category overview for the `solix.net` namespace.
- [NetworkException](network_exception.md) — Specifies the `[E0333]` exception thrown on invalid bind arguments or bind failures.
- [Native Companion](../packaging/native_companion.md) — Documents `__native_solixlib` symbol registration and `SolixCValue` marshaling.
- [Stdlib Errors (`E0330`–`E0334`)](../errors/stdlib_errors.md) — Documents `[E0333]` guest-throw vs `set_native_error` (`R0015`) diagnostics.

### Used By / Referenced From
- [Net Index](README.md) — Indexes `UdpSocket` as the connectionless datagram socket abstraction in `solix.net`.
- [Solixlib Architecture](../../../architecture/solixlib.md) — References `UdpSocket` as a descriptor-backed `SOCKET_MAP` wrapper.
