# Standard Library Error Codes (`E0330`–`E0334`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/`](../../../../libraries/solixlib/src/), [`libraries/solixlib/natives/solixlib_native/src/`](../../../../libraries/solixlib/natives/solixlib_native/src/) |
| **Last Verified** | `2026-12-03` |

## Summary

The standard library reserves diagnostic codes `E0330` through `E0334` for structured runtime failures emitted by `solixlib` classes and the `solixlib_native` Rust bridge. Each diagnostic embeds its bracketed identifier (for example `[E0330]`) directly inside the exception message or native error string so automated test suites, logs, and developer diagnostics can classify failures reliably across platforms.

Depending on whether a check executes in pure Solix bytecode or inside `solixlib_native`, these diagnostics surface through two distinct mechanisms. Pure Solix guards—such as `File::resolve_mount_path` (`E0330`), `JsonValue::parse` null/validation checks (`E0332`), and `HttpClient` / `TcpStream` / `TcpListener` / `UdpSocket` argument and handle checks (`E0333`)—execute guest `throw` instructions carrying typed `Exception` subclasses (`IOException`, `JsonException`, `NetworkException`) that user code can intercept with `try`/`catch`.

By contrast, failures raised inside `solixlib_native` C callbacks—such as template parsing errors in `string_prim.rs` (`E0331`), `serde_json` parse errors in `json_bridge.rs` (`E0332`), low-level socket I/O errors in `net_bridge.rs` (`E0333`), and `flate2` decompression errors in `compress_bridge.rs` (`E0334`)—invoke `set_native_error`. Populating `out_error` signals `RuntimeError::NativeFunctionError` (`R0015`) in `solix-runtime`, terminating the active VM execution unless caught by an embedding host.

> [!IMPORTANT]
> Guest-thrown exceptions (`IOException`, `JsonException`, `NetworkException`) are catchable inside Solix `try`/`catch` handlers, whereas `set_native_error` calls from `solixlib_native` always surface as uncatchable `R0015` VM traps. Validate untrusted inputs in Solix before invoking native codecs or formatting primitives when graceful recovery is required.

| Code | Category | Emitting Source | Propagation |
| :--- | :--- | :--- | :--- |
| **`E0330`** | Read-Only `mount://` Archive Write | `libraries/solixlib/src/io/File.slx` | Guest `IOException` |
| **`E0331`** | Invalid Format Specifier | `libraries/solixlib/natives/solixlib_native/src/string_prim.rs` | Native `out_error` (`R0015`) |
| **`E0332`** | JSON Parse & Syntax Error | `libraries/solixlib/src/json/JsonValue.slx`, `json_bridge.rs` | Guest `JsonException` / Native `out_error` (`R0015`) |
| **`E0333`** | Network & HTTP Transport Error | `libraries/solixlib/src/net/*.slx`, `net_bridge.rs` | Guest `NetworkException` / Native `out_error` (`R0015`) |
| **`E0334`** | Decompression Stream Error | `libraries/solixlib/natives/solixlib_native/src/compress_bridge.rs` | Native `out_error` (`R0015`) |

## Diagnostic Reference

### `E0330` — Read-Only `mount://` Archive Write

`E0330` is thrown by `File::resolve_mount_path(String file_path, bool is_write_operation)` in [`libraries/solixlib/src/io/File.slx`](../../../../libraries/solixlib/src/io/File.slx) whenever `is_write_operation` is `true`, `file_path` begins with the `mount://` virtual scheme, and the process is executing inside a packaged `.slxpac` container (`Environment::is_container_slxpac()` cached on first lookup via `VmMetrics` channel `36`). The thrown `IOException` carries the message `"Virtual path '<path>' under 'mount://' is read-only inside an .slxpac archive container. [E0330]"`.

**Security & `mount://` Safety Rationale:** Packaged `.slxpac` applications distribute immutable, verified assets under `mount://` (resolved through `Resource::get_path` against `SOLIX_RESOURCE_ROOT` or `./resources`). Allowing write, append, create, or delete operations to mutate `mount://` paths inside a sealed container would break bundle integrity, invalidate asset checksums, and create inconsistent state across runs. Unbundled host workspace runs (`s_is_in_slxpac == false`) still permit writing to `./resources/` for local asset generation, while packaged `.slxpac` deployments enforce strict read-only isolation.

**Recovery:** Catch `IOException` around optional asset writes or direct all mutable runtime outputs (caches, logs, user saves) to explicit host filesystem paths rather than `mount://` URIs.

### `E0331` — Invalid Format Specifier in Template String

`E0331` is emitted by the template parser inside [`libraries/solixlib/natives/solixlib_native/src/string_prim.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/string_prim.rs) when `String::format` or `String::format_array` receives a malformed `{...}` placeholder. Five distinct syntax violations trigger `E0331`: an unclosed `{` without a matching `}`, an unescaped lone `}` not doubled as `}}`, a non-numeric argument index before `:` or inside `{index}`, an unrecognized type specifier character outside `d | i | x | X | b | o | f | F | e | E | s`, or trailing characters remaining after the parsed type specifier.

**Rationale:** Template interpolation executes inside `string_prim.rs` and reports syntax errors via `set_native_error` (`R0015`) rather than silently emitting corrupted placeholders or panicking in Rust. Failing fast with the exact byte index or offending character prevents subtle formatting bugs in user-facing output and protocol serialization.

**Recovery:** Escape literal braces as `{{` and `}}`, ensure every `{...}` placeholder uses valid sequential `{}` or non-negative integer `{0}` indices, and restrict format type characters to the supported set (`d`, `i`, `x`, `X`, `b`, `o`, `f`, `F`, `e`, `E`, `s`).

### `E0332` — JSON Parse and Syntax Failure

`E0332` is raised across two layers in [`libraries/solixlib/src/json/JsonValue.slx`](../../../../libraries/solixlib/src/json/JsonValue.slx) and [`libraries/solixlib/natives/solixlib_native/src/json_bridge.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/json_bridge.rs). In `JsonValue::parse(String json_text)`, passing a `null` `String` (or `null` underlying `data`) immediately throws a catchable `JsonException` with `"[E0332] Failed to parse JSON string: null input"`, and a `false` validation result from `native_parse_and_validate` throws `"[E0332] Failed to parse JSON string: invalid syntax"`. Inside `json_bridge.rs`, `parse_json_or_set_error` emits `"[E0332] Failed to parse JSON string at line <L>, column <C>: <err>"` via `set_native_error` whenever `serde_json::from_str` rejects malformed JSON tokens during `native_parse_and_validate`, `native_pointer_query`, or `native_stringify`.

**Rationale:** Delegating RFC-8259 parsing to `serde_json` guarantees strict compliance with JSON grammar rules (rejecting trailing commas, single-quoted strings, and truncated literals) while reporting exact line and column coordinates for malformed payloads.

**Recovery:** Guard untrusted inputs against `null` before calling `JsonValue::parse`, wrap `JsonValue::parse` in `try`/`catch (JsonException)`, and validate external JSON strings before passing raw JSON into `stringify` or `query` if an uncatchable `R0015` native trap must be avoided.

### `E0333` — Network Socket and HTTP Transport Failure

`E0333` is the unified diagnostic for transport and HTTP/1.1 errors in `solix.net` across [`HttpClient.slx`](../../../../libraries/solixlib/src/net/HttpClient.slx), [`TcpStream.slx`](../../../../libraries/solixlib/src/net/TcpStream.slx), [`TcpListener.slx`](../../../../libraries/solixlib/src/net/TcpListener.slx), [`UdpSocket.slx`](../../../../libraries/solixlib/src/net/UdpSocket.slx), and [`net_bridge.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/net_bridge.rs). In Solix bytecode, `TcpStream::connect`, `TcpStream::connect_timeout`, `TcpListener::bind`, `TcpListener::accept`, and `UdpSocket::bind` throw `NetworkException` prefixed with `[E0333]` when `host_port` is `null`, the listener is closed, or the native bind/connect/accept call returns a non-positive handle. `HttpClient::request` additionally throws `[E0333] NetworkException` on `null` or empty URLs, missing hosts, empty HTTP responses, `https://` URLs (`"Unsupported URL scheme 'https://' in HttpClient: TLS transport is not yet available"`), or any non-`http://` scheme. In `net_bridge.rs`, `signal_net_error` emits `"[E0333] Network operation failed on socket: <detail>"` on socket lookup, timeout, or OS I/O errors.

**Security & Transport Rationale:** Explicitly rejecting `https://` in `HttpClient` prevents applications from silently downgrading encrypted HTTPS requests to plaintext HTTP. Centralizing socket errors under `[E0333]` ensures connection refusals, closed descriptors, and invalid endpoints are diagnosed consistently.

**Recovery:** Supply valid `http://host[:port]/path` URLs to `HttpClient`, verify that target ports and interfaces are reachable before binding or connecting, and wrap socket/HTTP operations in `try`/`catch (NetworkException)`.

### `E0334` — Decompression Stream Failure

`E0334` is emitted by `gzip_native_decompress`, `zlib_native_decompress`, and `deflate_native_decompress` in [`libraries/solixlib/natives/solixlib_native/src/compress_bridge.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/compress_bridge.rs) whenever `flate2` (`GzDecoder`, `ZlibDecoder`, or `DeflateDecoder`) fails to read a compressed byte buffer to completion. The native bridge formats `"[E0334] Failed to decompress buffer using algorithm '<gzip|zlib|deflate>': <io_error>"` and passes it to `set_native_error`, surfacing as `RuntimeError::NativeFunctionError` (`R0015`).

**Rationale:** Truncated frames, mismatched framing headers (for example passing raw DEFLATE bytes to `Gzip::decompress`), or corrupted CRC32 trailers cannot yield valid output bytes. Failing immediately inside `compress_bridge.rs` prevents partial or garbage buffers from propagating into downstream parsers.

**Recovery:** Verify that the decompression class (`Gzip`, `Zlib`, or `Deflate`) matches the framing format used by the producer and ensure compressed payloads are complete and uncorrupted before calling `decompress`.

## Usage Example

The following example demonstrates catching guest-thrown `[E0330]`, `[E0332]`, and `[E0333]` exceptions cleanly in Solix code:

```solix
package error_handling_demo;

import solix.core.IOException;
import solix.io.Console;
import solix.io.File;
import solix.json.JsonException;
import solix.json.JsonValue;
import solix.net.HttpClient;
import solix.net.NetworkException;

public class Main {
    public static int32 main() {
        try {
            File::write_all_text("mount://config/settings.json", "{}");
        } catch (IOException io_error) {
            Console::println("Caught mount guard: " + io_error.get_message());
        }

        try {
            JsonValue parsed = JsonValue::parse(null);
            Console::println(parsed.stringify());
        } catch (JsonException json_error) {
            Console::println("Caught JSON error: " + json_error.get_message());
        }

        try {
            HttpClient::get("https://example.invalid/health");
        } catch (NetworkException net_error) {
            Console::println("Caught network error: " + net_error.get_message());
        }

        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Errors Index](README.md) — Parent category overview summarizing `E0330`–`E0334` propagation channels.
- [Core Exceptions](../core/exceptions.md) — Defines `IOException` and the base `Exception` hierarchy.
- [Native Companion Library (`__native_solixlib`)](../packaging/native_companion.md) — Explains `set_native_error` and `SolixVmContext` error propagation.
- [Runtime Traps](../../runtime/errors/runtime_traps.md) — Specifies `RuntimeError::NativeFunctionError` (`R0015`) triggered by `set_native_error`.

### Used By / Referenced From
- [Errors Index](README.md) — Indexes this catalog as the authoritative `E0330`–`E0334` specification.
- [File](../io/file.md) — Documents `File::resolve_mount_path` and `mount://` write protection emitting `E0330`.
- [String](../core/string.md) — Documents `String::format` and `String::format_array` template rules emitting `E0331`.
- [JsonValue](../json/json_value.md) — Documents `JsonValue::parse` and `JsonException` emitting `E0332`.
- [HttpClient](../net/http_client.md) — Documents HTTP/1.1 scheme and response validation emitting `E0333`.
- [Gzip](../compress/gzip.md) — Documents `Gzip::decompress` stream validation emitting `E0334`.
