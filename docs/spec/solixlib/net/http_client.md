# `solix.net` — Http Client

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/net/HttpClient.slx`](../../../../libraries/solixlib/src/net/HttpClient.slx) |
| **Last Verified** | `2026-12-03` |

## Summary

[`HttpClient.slx`](../../../../libraries/solixlib/src/net/HttpClient.slx) (`package solix.net;`) defines two public classes—`HttpResponse` and `HttpClient`—that provide synchronous HTTP/1.1 client requests over plaintext TCP sockets. Rather than adding an HTTP or TLS crate to `solixlib_native`, `HttpClient` is implemented entirely in pure Solix bytecode on top of [TcpStream](tcp_stream.md), `String`, `StringBuilder`, `HashMap<String, String>`, and `List<T>`.

`HttpClient` exposes static convenience methods (`get`, `get_response`, `post`, `put`, `delete`) alongside general-purpose `request` overloads accepting custom HTTP methods, request bodies, and `HashMap<String, String>` header maps. Before opening a socket, `HttpClient::request` validates the URL, rejects `https://` and non-`http://` schemes with a catchable `[E0333]` [NetworkException](network_exception.md), constructs an HTTP/1.1 request with `Connection: close`, and ensures the underlying `TcpStream` is closed deterministically inside a `try`/`finally` block.

On the response path, `HttpClient` reads 16,384-byte chunks until either the declared `Content-Length` body is complete or the peer closes the connection. It then parses the status line, normalizes response header keys to lowercase inside `HttpResponse.headers`, and decodes either raw UTF-8 bodies or `Transfer-Encoding: chunked` payloads.

> [!WARNING]
> `HttpClient` supports `http://` URLs only. Passing an `https://` URL throws a catchable `[E0333] NetworkException` (`"Unsupported URL scheme 'https://' in HttpClient: TLS transport is not yet available"`) rather than silently downgrading encrypted requests to plaintext HTTP.

## `HttpResponse` Data Model and Header Lookup

`HttpResponse` stores four public fields: `public int32 status_code`, `public String reason_phrase`, `public HashMap<String, String> headers`, and `public String body`. Its constructor `HttpResponse(int32 initial_status, String initial_reason, HashMap<String, String> initial_headers, String initial_body)` assigns `status_code` directly and normalizes `null` `initial_reason`, `initial_headers`, and `initial_body` values to `new String("")`, `new HashMap<String, String>()`, and `new String("")`, respectively. Under ARC, `HttpResponse` requires no custom destructor because all four fields are either scalar values or managed references.

Two instance methods simplify response inspection. `public bool is_ok()` returns `true` when `this.status_code >= 200 && this.status_code < 300`. `public String get_header(string header_name)` and `public String get_header(String header_name)` perform case-insensitive lookups by lowercasing `header_name` (`header_name.to_lower()`) against `this.headers`, returning `null` if `header_name == null`, `this.headers == null`, or the header is absent.

## `HttpClient` Static Request Methods

`HttpClient` provides 13 `public static` methods (`HttpClient::...`) covering common HTTP verbs with both primitive `string` and boxed `String` parameters:

`HttpClient::get(string url)` and `HttpClient::get(String url)` issue a `GET` request via `HttpClient::get_response(url)` and return `response.body` directly as a `String`. `HttpClient::get_response(string url)` and `HttpClient::get_response(String url)` issue a `GET` request and return the full `HttpResponse`.

`HttpClient::post(string url, string body)` and `HttpClient::post(String url, String body)` issue a `POST` request, while `HttpClient::put(string url, string body)` and `HttpClient::put(String url, String body)` issue a `PUT` request (the `string` overloads normalize a `null` `body` to `new String("")`). `HttpClient::delete(string url)` and `HttpClient::delete(String url)` issue a `DELETE` request with no body.

For arbitrary verbs and headers, `HttpClient::request` offers three overloads: `request(string method, string url)` (defaulting a `null` `method` to `"GET"`), `request(string method, string url, string body)`, and the canonical `request(String method, String url, String body, HashMap<String, String> custom_headers)`.

## URL Validation, Wire Framing, and Chunked Response Decoding

The canonical `HttpClient::request` method executes five stages in pure Solix bytecode:

1. **URL and Scheme Validation:** If `url == null || url.data == null || url.is_empty()`, `request` throws `[E0333] NetworkException`. It trims whitespace, uppercases `method` (defaulting empty or `null` methods to `"GET"`), rejects `https://` prefixes with `[E0333] NetworkException`, strips `http://` when present, and throws `[E0333] NetworkException` if any other `://` scheme appears. It then splits `host_port` and `path` (defaulting `path` to `"/"`), rejects empty hosts with `[E0333]`, and appends `":80"` if `host_port` omits a port.
2. **Request Serialization:** `request` encodes non-empty `body` text via `to_utf8_bytes()`, writes `<METHOD> <path> HTTP/1.1\r\nHost: <host_port>\r\nConnection: close\r\n`, appends non-null entries from `custom_headers`, and automatically emits `Content-Length: <len>\r\n` when `body_bytes.length > 0` and no case-insensitive `content-length` custom header was supplied.
3. **Transport via `TcpStream`:** `request` opens `TcpStream::connect(host_port)`, writes the header string and optional body bytes inside a `try` block, reads the wire response via `read_complete_response`, and closes `stream` unconditionally in `finally`.
4. **Chunked Buffering (`read_complete_response`):** The reader loops calling `stream.read(16384)` until EOF (`null` or empty array). Once the `\r\n\r\n` header terminator is located, it parses any `Content-Length` header and stops reading as soon as `total_len >= header_end + 4 + expected_content_length`.
5. **Response Parsing (`parse_http_response`):** Empty wire payloads throw `[E0333] NetworkException` (`"empty HTTP response"`). If `\r\n\r\n` is absent, `HttpResponse` is returned with status `0` and the raw UTF-8 text as `body`. Otherwise, `parse_http_response` extracts `status_code` and `reason_phrase` from the status line, stores lowercased header keys in `parsed_headers`, and—if `transfer-encoding` contains `"chunked"`—decodes hex-delimited chunks (stripping optional `;` chunk extensions) via `decode_chunked_body`.

## Usage Example

```solix
package examples.net.http_client;

import solix.collections.HashMap;
import solix.core.String;
import solix.io.Console;
import solix.net.HttpClient;
import solix.net.HttpResponse;
import solix.net.NetworkException;

public class Main {
    public static int32 main() {
        HashMap<String, String> request_headers = new HashMap<String, String>();
        request_headers.put(new String("Accept"), new String("application/json"));

        try {
            HttpResponse response = HttpClient::request(
                new String("GET"),
                new String("http://127.0.0.1:8080/health"),
                null,
                request_headers
            );
            if (response.is_ok()) {
                Console::println("Status: " + response.status_code);
                Console::println("Content-Type: " + response.get_header("Content-Type"));
                Console::println("Body: " + response.body);
            }
        } catch (NetworkException net_error) {
            Console::println("HTTP request failed: " + net_error.get_message());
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
- [TcpStream](tcp_stream.md) — Specifies the underlying TCP socket stream used by `HttpClient::request` for wire I/O.
- [NetworkException](network_exception.md) — Specifies the `[E0333]` exception thrown on invalid URLs, `https://`, or empty responses.
- [String](../core/string.md) — Documents `String::to_utf8_bytes`, `String::from_utf8_bytes`, and case-folding helpers used during HTTP parsing.
- [HashMap](../collections/hash_map.md) — Documents `HashMap<String, String>` used for request and response header maps.
- [Stdlib Errors (`E0330`–`E0334`)](../errors/stdlib_errors.md) — Documents `[E0333]` HTTP transport and scheme validation diagnostics.

### Used By / Referenced From
- [Net Index](README.md) — Indexes `HttpClient` and `HttpResponse` as the HTTP/1.1 client layer in `solix.net`.
- [Stdlib Errors (`E0330`–`E0334`)](../errors/stdlib_errors.md) — References `HttpClient` for `[E0333]` URL scheme and empty-response validation.
- [Solixlib Architecture](../../../architecture/solixlib.md) — References `HttpClient` as a pure-Solix protocol layer built atop `TcpStream`.
