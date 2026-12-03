# `solix.net` — Http Client

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/net/HttpClient.slx`](../../../../../libraries/solixlib/src/net/HttpClient.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
`HttpClient` & `HttpResponse` supporting chunked/content-length bodies (`E0333` on `https://` without TLS).

> [!NOTE]
> **Package:** `package solix.net;` | **Declarations:** class `HttpResponse`, class `HttpClient`
> **Implementation Boundary:** Pure Solix implementation.

## Exported Public Signatures (Excerpt)
- `bool is_ok()`
- `String get_header(string header_name)`
- `String get_header(String header_name)`
- `static String get(string url)`
- `static String get(String url)`
- `static HttpResponse get_response(string url)`
- `static HttpResponse get_response(String url)`
- `static HttpResponse post(string url, string body)`
- `static HttpResponse post(String url, String body)`
- `static HttpResponse put(string url, string body)`
- `static HttpResponse put(String url, String body)`
- `static HttpResponse delete(string url)`
- `static HttpResponse delete(String url)`
- `static HttpResponse request(string method, string url)`
- `static HttpResponse request(string method, string url, string body)`
- `static HttpResponse request( String method, String url, String body, HashMap<String, String> custom_headers )`

---

## References

### Uses / Redirects To
- [Net Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.
- [Stdlib Errors](../errors/stdlib_errors.md) — `E0330`–`E0334` structured error codes.

### Used By / Referenced From
- [Net Index](README.md) — Parent module category.
