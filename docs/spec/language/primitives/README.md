# Primitives Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../../crates/solix-common/src/types.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Index of all 16 built-in primitive value and reference types in the Solix language.

> [!NOTE]
> Numeric, `bool`, and `char` types store immediate unboxed values in 64-bit VM registers, whereas `string`, `tuple`, and `array` (`Type[]`) are ARC-managed heap objects.

## Built-In Primitive Types

| Primitive | Description | Width | Range / Form |
| :--- | :--- | :--- | :--- |
| [int8](int8.md) | Signed 8-bit integer | 1 byte | `-128 ..= 127` |
| [int16](int16.md) | Signed 16-bit integer | 2 bytes | `-32768 ..= 32767` |
| [int32](int32.md) | Signed 32-bit integer | 4 bytes | `-2_147_483_648 ..= 2_147_483_647` |
| [int64](int64.md) | Signed 64-bit integer | 8 bytes | `-2^63 ..= 2^63 - 1` |
| [uint8](uint8.md) | Unsigned 8-bit byte integer | 1 byte | `0 ..= 255` |
| [uint16](uint16.md) | Unsigned 16-bit integer | 2 bytes | `0 ..= 65_535` |
| [uint32](uint32.md) | Unsigned 32-bit integer | 4 bytes | `0 ..= 4_294_967_295` |
| [uint64](uint64.md) | Unsigned 64-bit integer | 8 bytes | `0 ..= 2^64 - 1` |
| [float32](float32.md) | Single-precision IEEE 754 float | 4 bytes | `±3.4028235e38` |
| [float64](float64.md) | Double-precision IEEE 754 float | 8 bytes | `±1.7976931348623157e308` |
| [bool](bool.md) | Boolean truth value | 1 byte | `true` or `false` |
| [char](char.md) | 8-bit / Unicode character code unit | 1 byte (char scalar) | Single-quoted literal `'A'` |
| [string](string.md) | Immutable UTF-8 ARC heap string | Heap reference (ARC) | Quoted literal `"..."` |
| [tuple](tuple.md) | First-class heterogeneous tuple | 8-byte ARC handle | `(a, b)` or `tuple(a, b)` |
| [void](void.md) | Unit / empty return type | 0 bytes | N/A (not instantiable) |
| [array](array.md) | Homogeneous heap-allocated array (`Type[]`) | ARC reference | `[e1, e2]` or `new Type[len]` |

---

## References

### Uses / Redirects To
- [Primitive `int8`](int8.md) — Signed 8-bit integer
- [Primitive `int16`](int16.md) — Signed 16-bit integer
- [Primitive `int32`](int32.md) — Signed 32-bit integer
- [Primitive `int64`](int64.md) — Signed 64-bit integer
- [Primitive `uint8`](uint8.md) — Unsigned 8-bit byte integer
- [Primitive `uint16`](uint16.md) — Unsigned 16-bit integer
- [Primitive `uint32`](uint32.md) — Unsigned 32-bit integer
- [Primitive `uint64`](uint64.md) — Unsigned 64-bit integer
- [Primitive `float32`](float32.md) — Single-precision IEEE 754 float
- [Primitive `float64`](float64.md) — Double-precision IEEE 754 float
- [Primitive `bool`](bool.md) — Boolean truth value
- [Primitive `char`](char.md) — 8-bit / Unicode character code unit
- [Primitive `string`](string.md) — Immutable UTF-8 ARC heap string
- [Primitive `tuple`](tuple.md) — First-class heterogeneous tuple
- [Primitive `void`](void.md) — Unit / empty return type
- [Primitive `array`](array.md) — Homogeneous heap-allocated array (`Type[]`)
- [Static Type System](../types.md) — Composite & nominal type rules.

### Used By / Referenced From
- [Language Specs Index](../README.md) — Parent index.
- [Static Type System](../types.md) — Type hierarchy root.
- [Lexical Grammar](../lexical.md) — Keyword tokens for primitives.
- [Variables & Types Guide](../../../guide/04_variables_and_types.md) — Beginner tutorial.
