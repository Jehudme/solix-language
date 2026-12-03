# Core Types & Exceptions Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/core/`](../../../../../libraries/solixlib/src/core/) |
| **Last Verified** | `2026-12-03` |

## Summary
Core primitives helpers, `String`, `StringBuilder`, `Optional`, `Result`, common traits, and exception hierarchy (`solix.core`).

## Module Types

| Spec | Description |
| :--- | :--- |
| [primitives](primitives.md) | Static `Primitives` conversion & formatting helpers. |
| [string](string.md) | Immutable UTF-8 `String` class & formatting API. |
| [string_builder](string_builder.md) | Mutable `StringBuilder` accumulator. |
| [optional](optional.md) | Null-safe `Optional<ItemType>` container. |
| [result](result.md) | Typed `Result<ValueType, ErrorType>` outcome container. |
| [interfaces](interfaces.md) | `IStringable`, `IHashable`, `IEquatable`, `IComparable`, `ICloneable`. |
| [exceptions](exceptions.md) | Base `Exception` and 24 concrete standard exception subclasses. |

---

## References

### Uses / Redirects To
- [primitives](primitives.md) — Static `Primitives` conversion & formatting helpers.
- [string](string.md) — Immutable UTF-8 `String` class & formatting API.
- [string_builder](string_builder.md) — Mutable `StringBuilder` accumulator.
- [optional](optional.md) — Null-safe `Optional<ItemType>` container.
- [result](result.md) — Typed `Result<ValueType, ErrorType>` outcome container.
- [interfaces](interfaces.md) — `IStringable`, `IHashable`, `IEquatable`, `IComparable`, `ICloneable`.
- [exceptions](exceptions.md) — Base `Exception` and 24 concrete standard exception subclasses.
- [Packaging Native Companion](../packaging/native_companion.md) — Native `__native_solixlib` backing boundary.

### Used By / Referenced From
- [Solixlib Index](../README.md) — Parent stdlib tree.
- [Collections Index](../collections/README.md) — Implements core interfaces & `Optional`.
- [Error Handling Guide](../../../guide/08_error_handling.md) — `try`/`catch` showcase.
