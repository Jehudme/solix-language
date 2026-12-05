# `solix.net` — Http Client

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/net/HttpClient.slx`](../../../../libraries/solixlib/src/net/HttpClient.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

[`HttpClient.slx`](../../../../libraries/solixlib/src/net/HttpClient.slx) (`package solix.net;`) defines two public classes—`HttpResponse` and `HttpClient`—that provide synchronous HTTP/1.1 client requests over plaintext TCP sockets. Rather than adding an HTTP or TLS crate to `solixlib_native`, `HttpClient` is implemented entirely in pure Solix bytecode on top of [TcpStream](tcp_stream.md), `String`, `StringBuilder`, `HashMap<String, String>`, and `List<T>`.

`HttpClient` exposes static convenience methods (`get`, `get_response`, `post`, `put`, `delete`) alongside general-purpose `request` overloads accepting custom HTTP methods, request bodies, and `HashMap<String, String>` header maps. Before opening a socket, `HttpClient::request` validates the URL, rejects `https://` and non-`http://` schemes with a catchable `[E0333]` [NetworkException](network_exception.md), constructs an HTTP/1.1 request with `Connection: close`, and ensures the underlying `TcpStream` is closed deterministically inside a `try`/`finally` block.

On the response path, `HttpClient` reads 16,384-byte chunks until either the declared `Content-Length` body is complete or the peer closes the connection. It then parses the status line, normalizes response header keys to lowercase inside `HttpResponse.headers`, and decodes either raw UTF-8 bodies or `Transfer-Encoding: chunked` payloads.

> [!WARNING]
> `HttpClient` supports `http://` URLs only. Passing an `https://` URL throws a catchable `[E0333] NetworkException` (`"Unsupported URL scheme 'https://' in HttpClient: TLS transport is not yet available"`) rather than silently downgrading encrypted requests to plaintext HTTP.

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `HttpResponse.status_code` | `int32` | — | Parsed HTTP numeric status code (`0` if raw response lacked `\r\n\r\n`). |
| `HttpResponse.reason_phrase` | `String` | — | HTTP status reason phrase (normalized from `null` to `""`). |
| `HttpResponse.headers` | `HashMap<String, String>` | — | Response headers keyed by lowercased header name. |
| `HttpResponse.body` | `String` | — | Decoded UTF-8 response body text (normalized from `null` to `""`). |
| `HttpResponse(int32, String, HashMap<String, String>, String)` | `HttpResponse` | — | Constructs a response, normalizing `null` fields to empty defaults. |
| `HttpResponse.is_ok()` | `bool` | — | Returns `true` when `status_code >= 200 && status_code < 300`. |
| `HttpResponse.get_header(string \| String header_name)` | `String` | — | Case-insensitive header lookup; returns `null` if absent or `null` input. |
| `HttpClient::get(string \| String url)` | `String` | `NetworkException` (`[E0333]`), `R0015` | Sends a `GET` request and returns `response.body` directly. |
| `HttpClient::get_response(string \| String url)` | `HttpResponse` | `NetworkException` (`[E0333]`), `R0015` | Sends a `GET` request and returns the full `HttpResponse`. |
| `HttpClient::post(string \| String url, string \| String body)` | `HttpResponse` | `NetworkException` (`[E0333]`), `R0015` | Sends a `POST` request with a UTF-8 body and returns `HttpResponse`. |
| `HttpClient::put(string \| String url, string \| String body)` | `HttpResponse` | `NetworkException` (`[E0333]`), `R0015` | Sends a `PUT` request with a UTF-8 body and returns `HttpResponse`. |
| `HttpClient::delete(string \| String url)` | `HttpResponse` | `NetworkException` (`[E0333]`), `R0015` | Sends a `DELETE` request with no body and returns `HttpResponse`. |
| `HttpClient::request(string method, string url)` | `HttpResponse` | `NetworkException` (`[E0333]`), `R0015` | Sends a custom HTTP verb request without a body and returns `HttpResponse`. |
| `HttpClient::request(string method, string url, string body)` | `HttpResponse` | `NetworkException` (`[E0333]`), `R0015` | Sends a custom HTTP verb request with a body and returns `HttpResponse`. |
| `HttpClient::request(String method, String url, String body, HashMap<String, String> custom_headers)` | `HttpResponse` | `NetworkException` (`[E0333]`), `R0015` | Canonical HTTP/1.1 request entry point supporting custom headers and returns `HttpResponse`. |

## `HttpResponse` Data Model and Header Lookup

```solix
public class HttpResponse {
    public int32 status_code;
    public String reason_phrase;
    public HashMap<String, String> headers;
    public String body;

    public HttpResponse(
        int32 initial_status,
        String initial_reason,
        HashMap<String, String> initial_headers,
        String initial_body
    );

    public bool is_ok();
    public String get_header(string header_name);
    public String get_header(String header_name);
}
```

`HttpResponse` stores four public fields: `status_code`, `reason_phrase`, `headers`, and `body`. Its constructor assigns `status_code` directly and normalizes `null` `initial_reason`, `initial_headers`, and `initial_body` values to `new String("")`, `new HashMap<String, String>()`, and `new String("")`, respectively. Under ARC, `HttpResponse` requires no custom destructor because all four fields are either scalar values or managed references.

Two instance methods simplify response inspection:

- `is_ok()` returns `true` when `this.status_code >= 200 && this.status_code < 300`.
- `get_header(string header_name)` and `get_header(String header_name)` perform case-insensitive lookups by lowercasing `header_name` (`header_name.to_lower()`) against `this.headers`, returning `null` if `header_name == null`, `this.headers == null`, or the header is absent.

## `HttpClient` Static Request Methods

`HttpClient` provides 13 `public static` methods (`HttpClient::...`) covering common HTTP verbs with both primitive `string` and boxed `String` parameters:

```solix
public class HttpClient {
    public static String get(string url);
    public static String get(String url);
    public static HttpResponse get_response(string url);
    public static HttpResponse get_response(String url);
    public static HttpResponse post(string url, string body);
    public static HttpResponse post(String url, String body);
    public static HttpResponse put(string url, string body);
    public static HttpResponse put(String url, String body);
    public static HttpResponse delete(string url);
    public static HttpResponse delete(String url);
    public static HttpResponse request(string method, string url);
    public static HttpResponse request(string method, string url, string body);
    public static HttpResponse request(
        String method,
        String url,
        String body,
        HashMap<String, String> custom_headers
    );
}
```

### Convenience Verb Methods

- **`GET` helpers:** `HttpClient::get(string url)` and `HttpClient::get(String url)` delegate to `HttpClient::get_response(url)` and return `response.body` directly as a `String`. `HttpClient::get_response(string url)` and `HttpClient::get_response(String url)` issue a `GET` request and return the full `HttpResponse`.
- **`POST` and `PUT` helpers:** `HttpClient::post(string url, string body)`, `HttpClient::post(String url, String body)`, `HttpClient::put(string url, string body)`, and `HttpClient::put(String url, String body)` issue `POST` or `PUT` requests and return `HttpResponse`. The primitive `string` overloads normalize a `null` `body` to `new String("")`.
- **`DELETE` helpers:** `HttpClient::delete(string url)` and `HttpClient::delete(String url)` issue a `DELETE` request with no body (`null`) and return `HttpResponse`.

### General-Purpose `request` Overloads

- `request(string method, string url)` defaults a `null` `method` to `"GET"`, sends no body or custom headers, and returns `HttpResponse`.
- `request(string method, string url, string body)` defaults a `null` `method` to `"GET"`, forwards a non-null `body` wrapped as `String`, and returns `HttpResponse`.
- `request(String method, String url, String body, HashMap<String, String> custom_headers)` is the canonical transport implementation executing URL validation, wire framing, socket I/O, and response parsing to return `HttpResponse`.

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
