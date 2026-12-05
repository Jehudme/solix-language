# `solix.json` — JSON Parsing & Serialization

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/json/JsonValue.slx`](../../../libraries/solixlib/src/json/JsonValue.slx), [`libraries/solixlib/natives/solixlib_native/src/json_bridge.rs`](../../../libraries/solixlib/natives/solixlib_native/src/json_bridge.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The `solix.json` package exposes four public classes—`JsonException`, `JsonValue`, `JsonObject`, and `JsonArray`—for parsing, inspecting, querying, building, and serializing JSON documents. Under deterministic ARC, `JsonValue` avoids allocating a recursive tree of heap-allocated AST nodes by storing a single `public String raw_json` field containing the raw JSON text. Copying or passing a `JsonValue` retains only a single reference-counted object wrapping that immutable [`String`](core/string.md), while nested queries materialize new `JsonValue` instances on demand.

The boundary between pure Solix bytecode and [`__native_solixlib`](packaging/native_companion.md) is split cleanly by responsibility. `JsonValue` delegates syntax validation, RFC 6901 JSON Pointer traversal, compact and pretty-printed serialization, variant kind classification, container sizing, object key enumeration, and JSON string escaping/unescaping to `serde_json` via `private static native` callbacks in `json_bridge.rs`. Conversely, `JsonObject` and `JsonArray` manage mutable collections in pure Solix using [`HashMap`](collections/hash_map.md), [`List`](collections/list.md), and [`StringBuilder`](core/string_builder.md), serializing their contents into a JSON string and validating the result through `JsonValue::parse`.

> [!IMPORTANT]
> `E0332` JSON parse diagnostics operate at two layers: `JsonValue::parse` throws a catchable `JsonException` on `null` input or failed validation, whereas `json_bridge.rs` invokes `set_native_error` (surfacing as an uncatchable `R0015` VM trap) if malformed raw JSON is passed directly to `native_parse_and_validate`, `native_pointer_query`, or `native_stringify`. See [Stdlib Errors](errors/stdlib_errors.md) for recovery guidance.

## API Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `JsonException()` / `(string)` / `(String)` | `JsonException` | — | Constructs a JSON parse/syntax exception (default `"JSON error"`). |
| `JsonValue.raw_json` | `String` | — | Underlying raw JSON text stored by the `JsonValue` wrapper. |
| `JsonValue(string raw)` / `(String raw)` | `JsonValue` | — | Wraps raw JSON text without validation (`null` becomes `"null"`). |
| `JsonValue::parse(string \| String json_text)` | `JsonValue` | `JsonException` (`[E0332]`), `R0015` (`[E0332]`) | Validates RFC 8259 JSON syntax via `serde_json` and returns a `JsonValue`. |
| `JsonValue.stringify()` / `(bool pretty)` | `String` | `R0015` (`[E0332]`) on malformed `raw_json` | Serializes compact or pretty-printed JSON text. |
| `JsonValue::encode_json_string(string raw_text)` | `String` | — | Returns a quoted, JSON-escaped `String`. |
| `JsonValue.is_null()` / `is_bool()` / `is_boolean()` / `is_number()` / `is_string()` / `is_array()` / `is_object()` | `bool` | — | Inspects the root JSON variant kind via `serde_json`. |
| `JsonValue.size()` / `keys()` | `int32` / `String[]` | — | Returns array/object length (`0` for scalars) or object keys array. |
| `JsonValue.as_string()` / `as_int64()` / `as_float64()` / `as_bool()` / `as_boolean()` | `String` / `int64` / `float64` / `bool` | `NumberFormatException` (numeric extractors) | Extracts and converts scalar JSON values. |
| `JsonValue.query(string \| String pointer_path)` | `JsonValue` | `R0015` (`[E0332]`) on malformed `raw_json` | Evaluates an RFC 6901 JSON Pointer (`null` if absent). |
| `JsonValue.get(string \| String key)` / `get(int32 index)` | `JsonValue` | `R0015` (`[E0332]`) on malformed `raw_json` | Looks up an escaped object key or array element (`null` if absent). |
| `JsonValue.has(string \| String key)` | `bool` | `R0015` (`[E0332]`) on malformed `raw_json` | Returns `true` when `get(key) != null`. |
| `JsonValue.get_string_or` / `get_int64_or` / `get_float64_or` / `get_bool_or` | `String` / `int64` / `float64` / `bool` | `NumberFormatException` (if numeric parse fails) | Returns typed field value or supplied fallback when missing/mismatched. |
| `JsonObject()` / `size()` / `is_empty()` / `has(key)` / `get(key)` / `remove(key)` | varies | — | Constructs, queries, and mutates an insertion-ordered JSON object builder. |
| `JsonObject.set(key, ...)` / `set_null(key)` | `JsonObject` | — | Fluent key-value setters for `JsonValue`, primitives, `String`, `JsonObject`, `JsonArray`, and `null`. |
| `JsonObject.stringify(...)` / `to_json_value()` | `String` / `JsonValue` | `JsonException` / `R0015` (`[E0332]`) | Serializes and validates the built JSON object. |
| `JsonArray()` / `size()` / `is_empty()` / `get(index)` | varies | `IndexOutOfBoundsException` (`get`) | Constructs and inspects an ordered JSON array builder. |
| `JsonArray.add(...)` / `add_null()` | `JsonArray` | — | Fluent element appenders for `JsonValue`, primitives, `String`, `JsonObject`, `JsonArray`, and `null`. |
| `JsonArray.stringify(...)` / `to_json_value()` | `String` / `JsonValue` | `JsonException` / `R0015` (`[E0332]`) | Serializes and validates the built JSON array. |

## `JsonException` and `E0332` Diagnostics

`JsonException` extends [`Exception`](core/exceptions.md) to represent JSON parsing and syntax failures in managed Solix code:

```solix
public class JsonException extends Exception {
    public JsonException()
    public JsonException(string message)
    public JsonException(String message)
}
```

The default constructor initializes the exception message to `"JSON error"`. The `string` overload forwards `message` directly to `super(message)`, and the `String` overload forwards `message.data` when `message != null` or `""` otherwise.

When `JsonValue::parse(String json_text)` receives `null` (or a `String` whose `data` is `null`), it throws `JsonException` with `"[E0332] Failed to parse JSON string: null input"`. For non-null inputs, it calls `JsonValue::native_parse_and_validate(json_text.data)` and throws `JsonException` with `"[E0332] Failed to parse JSON string: invalid syntax"` if `false` is returned. Inside `json_bridge.rs`, `parse_json_or_set_error` parses the string with `serde_json::from_str`; on failure, it formats `"[E0332] Failed to parse JSON string at line <line>, column <column>: <error>"` via `set_native_error`.

## `JsonValue` Construction, Parsing, and Serialization

`JsonValue` exposes two constructors, two `parse` overloads, two `stringify` overloads, and a static string-escaping helper:

```solix
public String raw_json;

public JsonValue(string raw)
public JsonValue(String raw)
public static JsonValue parse(string json_text)
public static JsonValue parse(String json_text)
public String stringify()
public String stringify(bool pretty)
public static String encode_json_string(string raw_text)
```

Constructing `JsonValue` directly from `raw` stores `new String(raw)` (for `string`) or `raw` (for `String`), substituting `new String("null")` if `raw` is `null`, without running `serde_json` validation. Callers parsing untrusted text should always use `JsonValue::parse(json_text)`, which wraps `string` inputs into a `String` (converting `null` to `""` before `parse(String)` runs) and validates the payload before returning `new JsonValue(json_text)`.

Calling `stringify()` delegates to `stringify(false)`, producing compact single-line JSON. Calling `stringify(true)` delegates to `serde_json::to_string_pretty` for indented multi-line output. If `this.raw_json` or `this.raw_json.data` is `null`, `stringify` returns `new String("null")`. The static helper `JsonValue::encode_json_string(string raw_text)` converts `null` to `""` and returns a quoted, JSON-escaped `String` via `native_encode_string` (`serde_json::to_string`).

## Variant Type Inspection and Scalar Extraction

Because `JsonValue` stores raw JSON text rather than a tagged union, type predicates and scalar extractors inspect the underlying JSON token via `json_bridge.rs`:

```solix
public bool is_null()
public bool is_bool()
public bool is_boolean()
public bool is_number()
public bool is_string()
public bool is_array()
public bool is_object()
public int32 size()
public String[] keys()
public String as_string()
public int64 as_int64()
public float64 as_float64()
public bool as_bool()
public bool as_boolean()
```

`native_type_kind` parses `raw_json` and maps the root `serde_json::Value` variant to an integer tag: `0` for `Null`, `1` for `Bool`, `2` for `Number`, `3` for `String`, `4` for `Array`, `5` for `Object`, and `-1` on parse failure. If `raw_json` or `raw_json.data` is `null`, `is_null()` returns `true` and all other `is_*()` predicates return `false`. `is_boolean()` is an alias for `is_bool()`.

For containers, `size()` returns the element count of a JSON array or entry count of a JSON object (clamped to `i32::MAX` in Rust), and `0` for scalars, `null`, or invalid JSON. `keys()` returns a `String[]` containing all object keys in `serde_json` map iteration order, or an empty `String[0]` for non-objects or `null` buffers.

`as_string()` decodes a JSON string into its unescaped `String` value via `native_decode_string`; if the underlying JSON value is not a string (such as a number or boolean), `native_decode_string` returns `other_val.to_string()`, and if `raw_json` is `null`, `as_string()` returns `new String("")`. The numeric and boolean extractors—`as_int64()`, `as_float64()`, `as_bool()`, and its alias `as_boolean()`—call `this.as_string()` and convert the resulting text using `String::to_int64()`, `String::to_float64()`, and `String::to_bool()`.

## JSON Pointer Querying, Accessors, and Typed Fallbacks

`JsonValue` supports RFC 6901 JSON Pointer queries, key/index lookups, key existence checks, and type-safe fallback accessors:

```solix
public JsonValue query(string pointer_path)
public JsonValue query(String pointer_path)
public JsonValue get(string key)
public JsonValue get(String key)
public JsonValue get(int32 index)
public bool has(string key)
public bool has(String key)
public String get_string_or(string key, string fallback)
public String get_string_or(String key, String fallback)
public int64 get_int64_or(string key, int64 fallback)
public float64 get_float64_or(string key, float64 fallback)
public bool get_bool_or(string key, bool fallback)
```

`query(pointer_path)` returns `null` if `pointer_path`, `pointer_path.data`, or `this.raw_json` is `null`, or if the target path does not exist. In `json_bridge.rs`, `json_native_pointer_query` prepends `'/'` automatically when a non-empty `pointer_text` does not already start with `'/'`, evaluates `parsed_json.pointer(&pointer_path)`, and serializes the matched sub-value into a new `JsonValue`.

`get(key)` escapes `'~'` to `"~0"` and `'/'` to `"~1"` via `escape_pointer_segment` before calling `query("/" + escaped_key)`, returning `null` if `key` is `null` or missing. `get(int32 index)` queries `"/" + index`. `has(key)` returns `this.get(key) != null`. The typed fallback helpers—`get_string_or`, `get_int64_or`, `get_float64_or`, and `get_bool_or`—look up `key` and verify the matching predicate (`is_string()`, `is_number()`, or `is_bool()`); if the key is missing or has a different JSON type, they return `fallback` (with `null` string fallbacks normalized to `""`).

## `JsonObject` Builder

`JsonObject` provides a mutable, insertion-ordered key-value builder backed by a `HashMap<String, JsonValue>` and a `List<String>` of keys:

```solix
public JsonObject()
public int32 size()
public bool is_empty()
public bool has(string key)
public JsonValue get(string key)
public bool remove(string key)
public JsonObject set(string key, JsonValue value)
public JsonObject set(string key, string value)
public JsonObject set(string key, String value)
public JsonObject set(string key, int32 value)
public JsonObject set(string key, int64 value)
public JsonObject set(string key, float64 value)
public JsonObject set(string key, bool value)
public JsonObject set(string key, JsonObject nested_object)
public JsonObject set(string key, JsonArray nested_array)
public JsonObject set_null(string key)
public String stringify()
public String stringify(bool pretty)
public JsonValue to_json_value()
```

Every `set` overload returns `this` to support fluent method chaining. Passing a `null` `key` to `set` is a no-op returning `this`; passing a `null` value for `string`, `String`, `JsonObject`, or `JsonArray` delegates to `set_null(key)` (or stores `new JsonValue("null")` for `JsonValue`). Updating an existing key replaces its value in `entries_map` while preserving its original position in `ordered_keys`. `remove(key)` deletes the entry from both `entries_map` and `ordered_keys` and returns `true` if the key existed. `to_json_value()` constructs the JSON object string in `ordered_keys` order using `StringBuilder` and `JsonValue::encode_json_string`, then validates it with `JsonValue::parse`.

## `JsonArray` Builder

`JsonArray` provides a mutable, ordered array builder backed by `List<JsonValue>`:

```solix
public JsonArray()
public int32 size()
public bool is_empty()
public JsonValue get(int32 index)
public JsonArray add(JsonValue value)
public JsonArray add(string value)
public JsonArray add(String value)
public JsonArray add(int32 value)
public JsonArray add(int64 value)
public JsonArray add(float64 value)
public JsonArray add(bool value)
public JsonArray add(JsonObject nested_object)
public JsonArray add(JsonArray nested_array)
public JsonArray add_null()
public String stringify()
public String stringify(bool pretty)
public JsonValue to_json_value()
```

All `add` overloads and `add_null()` append to `item_list` and return `this` for fluent chaining. Null `string`, `String`, `JsonObject`, or `JsonArray` arguments delegate to `add_null()`. `to_json_value()` joins all element `raw_json` strings inside `[...]` using `StringBuilder` and validates the output with `JsonValue::parse`.

## Usage Example

```solix
package examples.json.usage;

import solix.core.String;
import solix.io.Console;
import solix.json.JsonArray;
import solix.json.JsonException;
import solix.json.JsonObject;
import solix.json.JsonValue;

public class Main {
    public static int32 main() {
        JsonArray tags_array = new JsonArray()
            .add("compiler")
            .add("runtime");

        JsonObject profile_object = new JsonObject()
            .set("name", "solix")
            .set("version", 2)
            .set("stable", true)
            .set("tags", tags_array);

        String serialized_json = profile_object.stringify(true);
        Console::println(serialized_json);

        try {
            JsonValue parsed_root = JsonValue::parse(serialized_json);
            String package_name = parsed_root.get_string_or("name", "unknown");
            int64 major_version = parsed_root.get_int64_or("version", 0L);
            JsonValue first_tag = parsed_root.query("/tags/0");

            Console::println("Name: " + package_name);
            Console::println("Version: " + String::from_int64(major_version));
            if (first_tag != null && first_tag.is_string()) {
                Console::println("First tag: " + first_tag.as_string());
            }
        } catch (JsonException json_error) {
            Console::println("JSON error: " + json_error.get_message());
            return 1;
        }

        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Solixlib Index](README.md) — Parent standard-library overview indexing all `solix.*` domains.
- [Native Companion Library (`__native_solixlib`)](packaging/native_companion.md) — Documents the `solixlib_native` C-ABI boundary used by `json_bridge.rs`.
- [Stdlib Errors](errors/stdlib_errors.md) — Documents `E0332` error codes for both catchable `JsonException` throws and `R0015` native traps.
- [`String`](core/string.md) — Documents the immutable string type backing `JsonValue.raw_json` and scalar conversions.
- [`StringBuilder`](core/string_builder.md) — Documents the mutable text accumulator used by `JsonObject` and `JsonArray`.
- [`HashMap`](collections/hash_map.md) — Documents the hash table storing `JsonObject` entries.
- [`List`](collections/list.md) — Documents the dynamic array storing `JsonObject` key order and `JsonArray` elements.

### Used By / Referenced From
- [Solixlib Index](README.md) — Parent standard-library index routing `solix.json` readers to this specification.
- [Solixlib Architecture](../../architecture/solixlib.md) — Architectural monograph summarizing `solix.json` within the standard library module map.
- [Stdlib Errors](errors/stdlib_errors.md) — Cross-references `JsonValue::parse` and `JsonException` as the `E0332` source.
- [Native Companion Library (`__native_solixlib`)](packaging/native_companion.md) — Cross-references `json_bridge.rs` (`serde_json`) backing for JSON parsing and pointer queries.
