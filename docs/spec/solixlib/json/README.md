# JSON Parsing & Serialization Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/json/`](../../../../libraries/solixlib/src/json/), [`libraries/solixlib/natives/solixlib_native/src/json_bridge.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/json_bridge.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix.json` package provides structured JSON parsing, RFC 6901 JSON Pointer querying, variant type inspection, fluent document construction, and compact or pretty-printed serialization for Solix applications. Rather than representing parsed JSON trees as deeply nested polymorphic AST objects in managed bytecode, `solix.json` centers on [`JsonValue`](json_value.md), an ARC-managed wrapper around a canonical raw JSON [`String`](../core/string.md). This design keeps object graphs flat on the Solix heap while delegating syntax validation, pointer traversal, string escaping, and formatting to `serde_json` inside the [`__native_solixlib`](../packaging/native_companion.md) Rust bridge.

For programmatic document assembly, `solix.json` pairs `JsonValue` with two pure-Solix mutable builders, `JsonObject` and `JsonArray`, which accumulate entries using [`HashMap`](../collections/hash_map.md), [`List`](../collections/list.md), and [`StringBuilder`](../core/string_builder.md) before serializing and validating the resulting payload through `JsonValue::parse`. Syntax errors and `null` inputs raise `JsonException` tagged with diagnostic code `E0332` in managed code or signal `R0015` via `set_native_error` when malformed raw JSON reaches native callbacks, as cataloged in [Stdlib Errors](../errors/stdlib_errors.md).

> [!NOTE]
> All four public classes—`JsonException`, `JsonValue`, `JsonObject`, and `JsonArray`—are declared in a single source unit and documented together in [`JsonValue`](json_value.md), which details every constructor, query overload, typed fallback, and builder method.

## Module Types

| Spec | Focus | Reference |
| :--- | :--- | :--- |
| **JSON Value & Builders** | `JsonValue` parser/query wrapper, `JsonObject` and `JsonArray` builders, and `JsonException` (`E0332`). | [`JsonValue`](json_value.md) |

---

## References

### Uses / Redirects To
- [`JsonValue`](json_value.md) — Specifies `JsonException`, `JsonValue`, `JsonObject`, and `JsonArray` APIs, variant type codes, RFC 6901 pointer semantics, and `E0332` error handling.
- [Native Companion Library (`__native_solixlib`)](../packaging/native_companion.md) — Documents the C-ABI bridge and `json_bridge.rs` registration in `solixlib_native`.
- [Stdlib Errors](../errors/stdlib_errors.md) — Defines `E0332` JSON parse diagnostics across guest `JsonException` throws and `R0015` native traps.

### Used By / Referenced From
- [Solixlib Index](../README.md) — Parent standard-library index routing `solix.json` readers to this category.
- [Solixlib Architecture](../../../architecture/solixlib.md) — Architectural monograph summarizing `solix.json` within the standard library module map.
