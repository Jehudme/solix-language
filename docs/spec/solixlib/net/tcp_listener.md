# `solix.net` — Tcp Listener

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/net/TcpListener.slx`](../../../../libraries/solixlib/src/net/TcpListener.slx), [`libraries/solixlib/natives/solixlib_native/src/net_bridge.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/net_bridge.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

`TcpListener` (`package solix.net;`) provides a managed TCP server socket capable of binding to a local host/port address and accepting incoming client connections as [TcpStream](tcp_stream.md) instances. Each `TcpListener` stores a single `public int64 socket_id` handle referencing a `std::net::TcpListener` entry inside `SOCKET_MAP` in [`net_bridge.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/net_bridge.rs).

Under Automatic Reference Counting (ARC), `TcpListener` guarantees deterministic OS descriptor reclamation through its `~TcpListener()` destructor, which calls `this.close()`. Calling `close()` explicitly or letting the last strong reference go out of scope invokes `TcpListener::native_close(this.socket_id)` whenever `this.socket_id > 0` and resets `this.socket_id` to `0` so subsequent `close()` calls are idempotent no-ops.

Validation errors in Solix bytecode—such as a `null` `host_port` passed to `bind`, a non-positive handle returned from native bind/accept, or calling `accept()` on a closed listener—throw a catchable `[E0333]` [NetworkException](network_exception.md). Low-level OS bind or accept errors inside `net_bridge.rs` invoke `signal_net_error` (`set_native_error`), which surfaces as `RuntimeError::NativeFunctionError` (`R0015`).

> [!IMPORTANT]
> Always close a `TcpListener` explicitly when shutting down a server loop if the variable remains in scope, or let it fall out of scope so `~TcpListener()` releases the bound OS port deterministically. Calling `accept()` after `close()` throws `[E0333] NetworkException`.

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `socket_id` | `int64` | — | Native `SOCKET_MAP` descriptor handle (`0` when closed). |
| `TcpListener(int64 handle)` | `TcpListener` | — | Wraps a raw native listener handle. |
| `~TcpListener()` | — | — | Deterministic ARC destructor calling `this.close()`. |
| `TcpListener::bind(string \| String host_port)` | `TcpListener` | `NetworkException` (`[E0333]`), `R0015` | Binds a TCP server socket to `"host:port"`. |
| `accept()` | `TcpStream` | `NetworkException` (`[E0333]`), `R0015` | Accepts the next incoming TCP client connection. |
| `close()` | `void` | — | Idempotently releases the OS listener handle and resets `socket_id` to `0`. |

## Construction, Ownership, and Deterministic Destruction

```solix
public class TcpListener {
    public int64 socket_id;

    public TcpListener(int64 handle);
    ~TcpListener();

    public static TcpListener bind(string host_port);
    public static TcpListener bind(String host_port);
    public TcpStream accept();
    public void close();
}
```

`TcpListener` exposes `public int64 socket_id` and a public constructor `public TcpListener(int64 handle)` that assigns `this.socket_id = handle`. Application code normally constructs listeners through the static `TcpListener::bind` factory methods rather than passing raw integer handles directly.

The `~TcpListener()` destructor invokes `this.close()`. Inside `close()`, `TcpListener` checks `if (this.socket_id > 0)`, calls `TcpListener::native_close(this.socket_id)`, and sets `this.socket_id = 0`. Because `this.socket_id` is zeroed immediately, calling `close()` manually inside a `finally` block and subsequently releasing the object through ARC does not double-close the descriptor or remove a recycled handle.

## Binding and Accepting Connections

`TcpListener` provides two static `bind` overloads: `static TcpListener bind(string host_port)` and `static TcpListener bind(String host_port)`. The primitive `string` overload wraps non-null values in `new String(host_port)` (or `new String("")` if `null`) and forwards to the `String` overload. The `String` overload verifies that `host_port != null && host_port.data != null`, throwing `[E0333] NetworkException` (`"null host_port"`) otherwise, and then calls `TcpListener::native_bind(host_port.to_chars())`. If the returned `int64` handle is `<= 0`, it throws `[E0333] NetworkException` (`"could not bind to " + host_port.to_string()`); otherwise it returns `new TcpListener(handle)`.

Once bound, `public TcpStream accept()` checks `if (this.socket_id <= 0)` and throws `[E0333] NetworkException` (`"listener closed"`) if the listener has already been closed. For an open listener, it calls `TcpListener::native_accept(this.socket_id)`, throws `[E0333] NetworkException` (`"accept failed"`) if `client_handle <= 0`, and returns `new TcpStream(client_handle)`.

Inside `net_bridge.rs`, `tcp_listener_native_accept` looks up `socket_id` in `SOCKET_MAP`, clones the `std::net::TcpListener` handle with `try_clone()`, and releases the `SOCKET_MAP` mutex *before* calling `listener.accept()`. Releasing the global map lock prior to the blocking OS `accept()` call prevents a blocked listener from stalling socket operations on other streams or UDP sockets in the process.

## Native Bridge Contract (`__native_solixlib`)

`TcpListener` declares three `private static native` methods that bind to `net_bridge.rs` via `register_net_natives` in `solixlib_native`:

`native_bind(char[] host_port)` maps to `tcp_listener_native_bind`, which reads the UTF-8 endpoint string via `read_solix_chars`, calls `std::net::TcpListener::bind(&host_port)`, and inserts `SocketHandle::TcpListener(listener)` into `SOCKET_MAP` on success or calls `signal_net_error` and returns `0` on failure. `native_accept(int64 socket_id)` maps to `tcp_listener_native_accept`, inserting the accepted `SocketHandle::TcpStream(stream)` into `SOCKET_MAP` and returning its new `int64` handle. `native_close(int64 socket_id)` maps to the shared `socket_native_close` function, which removes `socket_id` from `SOCKET_MAP` and returns `true` if an entry was present.

> [!NOTE]
> For details on how `solix_register_natives` registers `TcpListener_native_*`, `solix_net_TcpListener_native_*`, and `TcpListener::native_*` symbol aliases, see [Native Companion](../packaging/native_companion.md).

## Usage Example

```solix
package examples.net.tcp_listener;

import solix.io.Console;
import solix.net.NetworkException;
import solix.net.TcpListener;
import solix.net.TcpStream;

public class Main {
    public static int32 main() {
        try {
            TcpListener listener = TcpListener::bind("127.0.0.1:0");
            Console::println("Bound listener socket ID: " + listener.socket_id);
            listener.close();
        } catch (NetworkException net_error) {
            Console::println("Listener error: " + net_error.get_message());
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
- [TcpStream](tcp_stream.md) — Specifies the connected stream object returned by `TcpListener::accept()`.
- [NetworkException](network_exception.md) — Specifies the `[E0333]` exception thrown on invalid bind arguments or closed listeners.
- [Native Companion](../packaging/native_companion.md) — Documents `__native_solixlib` symbol registration and `SolixCValue` marshaling.
- [Stdlib Errors (`E0330`–`E0334`)](../errors/stdlib_errors.md) — Documents `[E0333]` guest-throw vs `set_native_error` (`R0015`) diagnostics.

### Used By / Referenced From
- [Net Index](README.md) — Indexes `TcpListener` as the TCP server socket abstraction in `solix.net`.
- [Solixlib Architecture](../../../architecture/solixlib.md) — References `TcpListener` as a descriptor-backed `SOCKET_MAP` wrapper.
