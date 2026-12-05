# `solix.net` — Tcp Stream

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/net/TcpStream.slx`](../../../../libraries/solixlib/src/net/TcpStream.slx), [`libraries/solixlib/natives/solixlib_native/src/net_bridge.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/net_bridge.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

`TcpStream` (`package solix.net;`) represents a connected, bidirectional TCP socket stream for exchanging raw `int8[]` byte buffers and UTF-8 strings over IPv4 or IPv6 networks. Client applications create instances via `TcpStream::connect` or `TcpStream::connect_timeout`, while server applications receive connected `TcpStream` instances from [TcpListener::accept()](tcp_listener.md). Higher-level protocols such as [HttpClient](http_client.md) also build directly on `TcpStream`.

Each `TcpStream` holds a `public int64 socket_id` referencing a `SocketHandle::TcpStream(std::net::TcpStream)` entry inside `SOCKET_MAP` in [`net_bridge.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/net_bridge.rs). Under Automatic Reference Counting (ARC), `~TcpStream()` invokes `this.close()`, which calls `TcpStream::native_close(this.socket_id)` when `this.socket_id > 0` and resets `this.socket_id` to `0`.

Connection methods validate non-null `host_port` arguments and positive native handles in Solix bytecode, throwing a catchable `[E0333]` [NetworkException](network_exception.md) on failure. Subsequent read, write, and timeout operations check `this.socket_id <= 0` safely in Solix before delegating to `net_bridge.rs`, where OS-level socket failures invoke `signal_net_error` (`R0015`).

> [!NOTE]
> `TcpStream` is not a subclass of `Stream` from `solix.io`; it provides its own `read`, `read_string`, `write`, `write_string`, timeout, and `close` methods tailored to socket descriptors. For native bridge ABI rules, see [Native Companion](../packaging/native_companion.md).

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `socket_id` | `int64` | — | Native `SOCKET_MAP` descriptor handle (`0` when closed). |
| `TcpStream(int64 handle)` | `TcpStream` | — | Wraps an already-connected native TCP stream handle. |
| `~TcpStream()` | — | — | Deterministic ARC destructor calling `this.close()`. |
| `TcpStream::connect(string \| String host_port)` | `TcpStream` | `NetworkException` (`[E0333]`), `R0015` | Opens a blocking TCP connection to `"host:port"`. |
| `TcpStream::connect_timeout(string \| String host_port, int32 timeout_ms)` | `TcpStream` | `NetworkException` (`[E0333]`), `R0015` | Connects to `"host:port"` with a millisecond timeout (`<= 0` falls back to blocking). |
| `set_read_timeout(int32 timeout_ms)` | `bool` | `R0015` (`[E0333]`) on OS failure | Configures or clears (`<= 0`) the socket read timeout; returns `false` if closed. |
| `set_write_timeout(int32 timeout_ms)` | `bool` | `R0015` (`[E0333]`) on OS failure | Configures or clears (`<= 0`) the socket write timeout; returns `false` if closed. |
| `write(int8[] buffer)` | `int32` | `R0015` (`[E0333]`) on OS failure | Writes bytes to the stream (`0` if `buffer == null` or closed). |
| `write_string(string \| String text)` | `int32` | `R0015` (`[E0333]`) on OS failure | Encodes `text` as UTF-8 and writes it to the stream (`0` if `null` or closed). |
| `read(int32 max_bytes)` | `int8[]` | `R0015` (`[E0333]`) on OS failure | Reads up to `max_bytes` bytes (empty `int8[0]` on EOF, closed handle, or `max_bytes <= 0`). |
| `read_string(int32 max_bytes)` | `String` | `R0015` (`[E0333]`) on OS failure | Reads up to `max_bytes` bytes and decodes UTF-8 (`""` on EOF/empty). |
| `close()` | `void` | — | Idempotently releases the OS socket descriptor and resets `socket_id` to `0`. |

## Construction, Ownership, and `close()` Lifecycle

```solix
public class TcpStream {
    public int64 socket_id;

    public TcpStream(int64 handle);
    ~TcpStream();

    public static TcpStream connect(string host_port);
    public static TcpStream connect(String host_port);
    public static TcpStream connect_timeout(string host_port, int32 timeout_ms);
    public static TcpStream connect_timeout(String host_port, int32 timeout_ms);
    public bool set_read_timeout(int32 timeout_ms);
    public bool set_write_timeout(int32 timeout_ms);
    public int32 write(int8[] buffer);
    public int32 write_string(string text);
    public int32 write_string(String text);
    public int8[] read(int32 max_bytes);
    public String read_string(int32 max_bytes);
    public void close();
}
```

`TcpStream` exposes `public int64 socket_id` and `public TcpStream(int64 handle)`, which stores `this.socket_id = handle`. User code normally obtains instances from `TcpStream::connect`, `TcpStream::connect_timeout`, or `TcpListener::accept`.

When `close()` is called—either explicitly (for example inside a `try`/`finally` block as used by `HttpClient`) or automatically by `~TcpStream()` when ARC drops the final reference—the method checks `if (this.socket_id > 0)`, removes the handle from `SOCKET_MAP` via `TcpStream::native_close(this.socket_id)`, and assigns `this.socket_id = 0`. Repeated calls to `close()` are safe no-ops.

## Establishing Connections (`connect` and `connect_timeout`)

`TcpStream` provides four static connection factories: `connect(string host_port)`, `connect(String host_port)`, `connect_timeout(string host_port, int32 timeout_ms)`, and `connect_timeout(String host_port, int32 timeout_ms)`. Each `string` overload wraps non-null values in `new String(host_port)` (or `new String("")` if `null`) and delegates to the `String` overload. Both `String` overloads throw `[E0333] NetworkException` (`"null host_port"`) if `host_port == null || host_port.data == null`, invoke the native connect helper, and throw `[E0333] NetworkException` if the returned handle is `<= 0`.

In `net_bridge.rs`, `tcp_stream_native_connect` calls `std::net::TcpStream::connect(&host_port)`. By contrast, `tcp_stream_native_connect_timeout` checks `timeout_millis`: if `timeout_millis <= 0`, it falls back to blocking `TcpStream::connect(&host_port)`; if `timeout_millis > 0`, it resolves `host_port.to_socket_addrs()`, iterates through each resolved `SocketAddr` with `TcpStream::connect_timeout(&resolved_addr, Duration::from_millis(timeout_millis as u64))`, and returns the first successful connection or signals `[E0333]` with the last connection error.

## Reading, Writing, and Socket Timeouts

`TcpStream` exposes five data-transfer methods and two timeout configuration methods:

`write(int8[] buffer)` returns `0` immediately if `buffer == null || this.socket_id <= 0`; otherwise it calls `native_write(this.socket_id, buffer)` and returns the `int32` byte count written. `write_string(string text)` and `write_string(String text)` return `0` if `text == null || text.data == null`, encode the string via `text.to_utf8_bytes()`, and forward the resulting byte array to `this.write(bytes)`.

`read(int32 max_bytes)` returns `new int8[0]` immediately if `this.socket_id <= 0 || max_bytes <= 0`; otherwise it delegates to `native_read(this.socket_id, max_bytes)` to read up to `max_bytes` bytes (clamped to at least `1` byte in `net_bridge.rs`) and returns a newly allocated `int8[]` truncated to the actual byte count read (an empty `int8[0]` indicates EOF). `read_string(int32 max_bytes)` calls `this.read(max_bytes)`, returning `new String("")` when the result is `null` or empty, and otherwise decoding it with `String::from_utf8_bytes(bytes)`.

`set_read_timeout(int32 timeout_ms)` and `set_write_timeout(int32 timeout_ms)` return `false` when `this.socket_id <= 0`, and otherwise delegate to `native_set_read_timeout` / `native_set_write_timeout`. Inside `apply_socket_timeout` in `net_bridge.rs`, `timeout_millis <= 0` passes `None` (clearing the timeout to blocking), while positive values pass `Some(Duration::from_millis(timeout_millis as u64))`.

## Native Bridge Contract (`__native_solixlib`)

`TcpStream` declares seven `private static native` methods registered by `register_net_natives` in `net_bridge.rs`: `native_connect(char[])`, `native_connect_timeout(char[], int32)`, `native_write(int64, int8[])`, `native_read(int64, int32)`, `native_set_read_timeout(int64, int32)`, `native_set_write_timeout(int64, int32)`, and `native_close(int64)`. Timeout setters and `native_close` share `socket_native_set_read_timeout`, `socket_native_set_write_timeout`, and `socket_native_close` with `UdpSocket` (and `TcpListener` for close).

> [!WARNING]
> Unlike `connect` and `connect_timeout`, `native_read`, `native_write`, and `apply_socket_timeout` report OS I/O failures (such as connection reset, broken pipe, or read timeout expiration) via `signal_net_error` (`set_native_error`), which raises `RuntimeError::NativeFunctionError` (`R0015`). See [Stdlib Errors (`E0330`–`E0334`)](../errors/stdlib_errors.md).

## Usage Example

```solix
package examples.net.tcp_stream;

import solix.core.String;
import solix.io.Console;
import solix.net.NetworkException;
import solix.net.TcpStream;

public class Main {
    public static int32 main() {
        try {
            TcpStream stream = TcpStream::connect_timeout("127.0.0.1:8080", 2000);
            try {
                stream.set_read_timeout(2000);
                stream.write_string("PING\n");
                String reply = stream.read_string(1024);
                Console::println("Received: " + reply);
            } finally {
                stream.close();
            }
        } catch (NetworkException net_error) {
            Console::println("Connection failed: " + net_error.get_message());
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
- [TcpListener](tcp_listener.md) — Specifies server-side socket binding and `accept()`, which produces `TcpStream` instances.
- [NetworkException](network_exception.md) — Specifies the `[E0333]` exception thrown on null endpoints or failed connections.
- [Native Companion](../packaging/native_companion.md) — Documents `__native_solixlib` symbol registration and `SolixCValue` marshaling.
- [Stdlib Errors (`E0330`–`E0334`)](../errors/stdlib_errors.md) — Documents `[E0333]` guest-throw vs `set_native_error` (`R0015`) diagnostics.

### Used By / Referenced From
- [Net Index](README.md) — Indexes `TcpStream` as the bidirectional TCP stream abstraction in `solix.net`.
- [HttpClient & HttpResponse](http_client.md) — Uses `TcpStream::connect`, `write_string`, `write`, `read`, and `close` for HTTP/1.1 transport.
- [TcpListener](tcp_listener.md) — Returns connected `TcpStream` instances from `TcpListener::accept()`.
- [Solixlib Architecture](../../../architecture/solixlib.md) — References `TcpStream` as a descriptor-backed `SOCKET_MAP` wrapper.
