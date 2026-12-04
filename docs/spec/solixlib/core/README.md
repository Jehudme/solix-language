# Core Types & Exceptions Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/core/`](../../../../libraries/solixlib/src/core/) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix.core` package forms the foundational layer of the Solix Standard Library (`solixlib`), supplying the primitive numeric utilities, immutable and mutable text representations, null-safe and typed-outcome wrappers, behavioral interfaces, and standard exception hierarchy that every higher-level module builds upon. Because `solix.core` sits at the root of the standard library dependency graph, its types are imported throughout `solix.collections`, `solix.io`, `solix.json`, `solix.compress`, `solix.crypto`, `solix.math`, `solix.net`, `solix.system`, and `solix.time`.

Architecturally, `solix.core` separates pure Solix bytecode abstractions from native FFI-backed operations. Higher-level containers such as `Optional<T>`, `Result<T, E>`, `StringBuilder`, the five core behavioral interfaces (`IStringable`, `IHashable`, `IEquatable<T>`, `IComparable<T>`, `ICloneable<T>`), and the 25-class `Exception` hierarchy execute entirely in managed Solix bytecode under deterministic Automatic Reference Counting (ARC). By contrast, `Primitives` and `String` delegate performance-critical bitwise intrinsics, IEEE-754 bit-casting, UTF-8 transcoding, locale-independent case folding, numeric parsing, and `std::format`-style template interpolation to the Rust companion library `__native_solixlib` (`solixlib_native`).

> [!NOTE]
> Native callbacks declared with `private static native` in `Primitives.slx` and `String.slx` bind at runtime into [`string_prim.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/string_prim.rs) through the C-ABI registration table described in [Native Companion (`__native_solixlib`)](../packaging/native_companion.md).

## Module Types

| Spec | Primary Declarations | Backing Model | Description |
| :--- | :--- | :--- | :--- |
| [`primitives`](primitives.md) | `Primitives`, type aliases (`int`, `long`, `short`, `byte`, `ubyte`, `ushort`, `uint`, `ulong`, `float`, `double`) | Hybrid (Pure Solix + `__native_solixlib`) | Numeric range constants, IEEE-754 special values and raw bit conversions, 32/64-bit bitwise intrinsics, generic hashing fallback, and ASCII character classification utilities. |
| [`string`](string.md) | `String` | Hybrid (Pure Solix + `__native_solixlib`) | Immutable UTF-8 string wrapper implementing all five core interfaces, providing slicing, searching, replacement, splitting, parsing, UTF-8 byte conversion, `C++`-style formatting (`E0331`), and operator overloads. |
| [`string_builder`](string_builder.md) | `StringBuilder` | Pure Solix | Mutable `char[]`-backed text accumulator with exponential capacity growth up to `1073741824` characters, fluent `append` chaining, in-place `insert`/`delete_range`/`replace`/`reverse`, and `IStringable` conversion. |
| [`optional`](optional.md) | `Optional<T>` | Pure Solix | Null-safe single-value container distinguishing present values from empty states, supporting factory constructors (`of`, `empty`, `of_nullable`), checked accessors, fallback suppliers, and functional `if_present`/`filter` combinators. |
| [`result`](result.md) | `Result<T, E>` | Pure Solix | Typed success-or-failure outcome container pairing `ok_value` and `error_value` fields with `ok`/`err` factories, state predicates, and checked or fallback unwrapping. |
| [`interfaces`](interfaces.md) | `IStringable`, `IHashable`, `IEquatable<T>`, `IComparable<T>`, `ICloneable<T>` | Pure Solix | Five foundational behavioral contracts governing stringification, 32-bit hashing, structural equality, total ordering, and object cloning across `solixlib`. |
| [`exceptions`](exceptions.md) | `Exception` and 24 concrete subclasses | Pure Solix | Root `Exception` class with `message` and causal `cause` chaining, branching into unchecked `RuntimeException` types, checked `IOException` hierarchy, and domain errors (`TimeoutException`, `SecurityException`, `CryptoException`, `ProcessException`). |

---

## References

### Uses / Redirects To
- [`primitives`](primitives.md) — Documents the `Primitives` utility class, primitive type aliases, IEEE-754 constants, bitwise intrinsics, and character helpers.
- [`string`](string.md) — Documents the immutable `String` class, its native-backed formatting and parsing methods, operator overloads, and `E0331` diagnostics.
- [`string_builder`](string_builder.md) — Documents the mutable `StringBuilder` buffer, capacity growth strategy, and in-place editing operations.
- [`optional`](optional.md) — Documents the generic `Optional<T>` container, factory methods, and functional combinators.
- [`result`](result.md) — Documents the generic `Result<T, E>` outcome type and unwrapping contracts.
- [`interfaces`](interfaces.md) — Documents the five core behavioral interfaces (`IStringable`, `IHashable`, `IEquatable<T>`, `IComparable<T>`, `ICloneable<T>`).
- [`exceptions`](exceptions.md) — Documents the `Exception` base class and all 24 concrete standard exception subclasses.
- [Native Companion (`__native_solixlib`)](../packaging/native_companion.md) — Explains the Rust `cdylib` FFI boundary backing native methods in `Primitives` and `String`.

### Used By / Referenced From
- [Solixlib Index](../README.md) — Lists `solix.core` as the foundational package domain of the standard library.
- [Collections Index](../collections/README.md) — Depends on `solix.core` interfaces, `Optional<T>`, and runtime exceptions across all 16 collection types.
- [Error Handling Guide](../../../guide/08_error_handling.md) — Demonstrates `try`/`catch`/`finally` control flow using `solix.core.Exception` and `IllegalArgumentException`.
