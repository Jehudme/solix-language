# `solix.net` — Network Exception

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/net/NetworkException.slx`](../../../../libraries/solixlib/src/net/NetworkException.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

`NetworkException` (`package solix.net;`) is the standard exception class raised when socket or HTTP/1.1 transport validation fails in `solix.net`. Extending `Exception` from `solix.core`, it gives Solix applications a dedicated, strongly typed catch target (`catch (NetworkException net_error)`) for connection failures, invalid endpoints, closed listeners, unsupported URL schemes, and empty HTTP responses.

The class is implemented entirely in pure Solix bytecode in [`NetworkException.slx`](../../../../libraries/solixlib/src/net/NetworkException.slx) with no `__native_solixlib` FFI declarations. Under Automatic Reference Counting (ARC), `NetworkException` inherits `public string message`, `public Exception cause`, and all accessor methods from [Exceptions](../core/exceptions.md), requiring no custom destructor because its fields hold only managed references.

Across `solix.net`, pure-Solix argument checks and post-call handle checks prefix `NetworkException` messages with `[E0333]` so callers and diagnostic tooling can identify transport errors uniformly. However, failures that occur inside C-ABI callbacks in [`net_bridge.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/net_bridge.rs) report `[E0333]` through `set_native_error`, which triggers an uncatchable VM trap (`R0015`) rather than a guest `NetworkException`.

> [!NOTE]
> For the full `Exception` base contract, causal chaining semantics, and sibling standard-library exception classes, see [Exceptions](../core/exceptions.md). For the complete `[E0330]`–`[E0334]` diagnostic catalog, see [Stdlib Errors (`E0330`–`E0334`)](../errors/stdlib_errors.md).

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `NetworkException()` | `NetworkException` | — | Constructs a `NetworkException` with default message `"Network error"`. |
| `NetworkException(string message)` | `NetworkException` | — | Constructs a `NetworkException` with the supplied primitive `string` message. |
| `NetworkException(String message)` | `NetworkException` | — | Constructs a `NetworkException` from a boxed `String` (`null` normalizes to `""`). |
| `get_message()` / `get_cause()` / `to_string()` | `string` / `Exception` / `String` | — | Inherited `Exception` accessors ([Exceptions](../core/exceptions.md)). |

## Inheritance, Constructors, and ARC Lifecycle

```solix
public class NetworkException extends Exception {
    public NetworkException();
    public NetworkException(string message);
    public NetworkException(String message);
}
```

`NetworkException` inherits directly from `solix.core.Exception` and defines three public constructors that forward messages to `super(...)`. The zero-argument constructor `NetworkException()` initializes the inherited `message` field to `"Network error"`. The primitive overload `NetworkException(string message)` passes `message` directly to `super(message)`, while the boxed overload `NetworkException(String message)` extracts `message.data` when `message != null` and falls back to an empty string `""` when `message` is `null`.

Because `NetworkException` introduces no new fields or native handles, its runtime layout and ARC behavior match `Exception` exactly. Callers inspect the failure text with `get_message()` (returning `string`) or `to_string()` (returning a boxed `String`), and `get_cause()` returns `null` unless mutated via the inherited `cause` field. When the exception instance leaves all `catch` scopes, ARC decrements its reference count and reclaims the object deterministically.

## Diagnostic `[E0333]` Boundary (Guest Throw vs Native `R0015`)

Understanding which `[E0333]` conditions produce a catchable `NetworkException` versus a native VM trap is essential when writing resilient network code. Pure-Solix wrappers throw `NetworkException` in [TcpListener](tcp_listener.md), [TcpStream](tcp_stream.md), [UdpSocket](udp_socket.md), and [HttpClient](http_client.md) whenever a `host_port` or `url` argument is `null` or empty, when `HttpClient::request` encounters `https://` or any non-`http://` scheme, when `HttpClient::request` receives an empty server response, when `TcpListener::accept` is invoked on a closed listener (`socket_id <= 0`), or when `bind`, `connect`, `connect_timeout`, or `accept` receives a non-positive handle (`<= 0`) from `net_bridge.rs`.

By contrast, active I/O and socket-option callbacks inside `net_bridge.rs`—such as `tcp_stream_native_read`, `tcp_stream_native_write`, `udp_socket_native_send_to`, `udp_socket_native_recv_from`, and `socket_native_set_read_timeout` / `socket_native_set_write_timeout`—call `signal_net_error`, which invokes `set_native_error(vm_context, out_error, &error_message)`. That mechanism raises `RuntimeError::NativeFunctionError` (`R0015`) in the VM, bypassing Solix `try`/`catch` handlers.

> [!IMPORTANT]
> Note that `bind`, `connect`, `connect_timeout`, and `accept` in `net_bridge.rs` also call `signal_net_error` when the underlying OS operation fails, before returning `0`. In those native-backed entrypoints, an OS failure surfaces as `R0015` if `out_error` is populated, whereas pure-Solix precondition checks (such as `null` endpoints, closed listeners, or `https://` URLs) throw catchable `NetworkException` instances directly in bytecode.

## Usage Example

```solix
package examples.net.network_exception;

import solix.io.Console;
import solix.net.HttpClient;
import solix.net.HttpResponse;
import solix.net.NetworkException;

public class Main {
    public static int32 main() {
        try {
            HttpResponse response = HttpClient::get_response("https://example.com/");
            Console::println(response.body);
        } catch (NetworkException net_error) {
            Console::println("Caught expected network error: " + net_error.get_message());
        }
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Net Index](README.md) — Parent category overview for the `solix.net` namespace.
- [Exceptions](../core/exceptions.md) — Specifies the `solix.core.Exception` base class, `get_message()`, `get_cause()`, and `to_string()`.
- [Stdlib Errors (`E0330`–`E0334`)](../errors/stdlib_errors.md) — Documents the `[E0333]` diagnostic code and guest-throw vs `R0015` propagation rules.
- [Native Companion](../packaging/native_companion.md) — Documents `set_native_error` and `out_error` handling in `solixlib_native`.

### Used By / Referenced From
- [Net Index](README.md) — Indexes `NetworkException` as the exception type for `solix.net`.
- [HttpClient & HttpResponse](http_client.md) — Throws `NetworkException` for `[E0333]` URL validation and empty-response errors.
- [TcpListener](tcp_listener.md) — Throws `NetworkException` for `[E0333]` bind, closed-listener, and accept failures.
- [TcpStream](tcp_stream.md) — Throws `NetworkException` for `[E0333]` null-endpoint and connection failures.
- [UdpSocket](udp_socket.md) — Throws `NetworkException` for `[E0333]` null-endpoint and bind failures.
- [Solixlib Architecture](../../../architecture/solixlib.md) — References `NetworkException` as the error channel for `solix.net`.
