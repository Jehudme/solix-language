# Primitives Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-common/src/tokens.rs`](../../../../crates/solix-common/src/tokens.rs), [`crates/solix-compilation/src/phases/binder/type_resolver.rs`](../../../../crates/solix-compilation/src/phases/binder/type_resolver.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The Solix primitives subsystem defines all `16` built-in value, unit, and aggregate types that form the foundation of the [Static Type System](../types.md) without requiring user-defined `class`, `interface`, or `enum` declarations. Solix partitions these built-ins along a strict value-versus-reference boundary: twelve machine-width scalar primitives—four signed two's complement integers ([`int8`](int8.md), [`int16`](int16.md), [`int32`](int32.md), [`int64`](int64.md)), four unsigned integers ([`uint8`](uint8.md), [`uint16`](uint16.md), [`uint32`](uint32.md), [`uint64`](uint64.md)), two IEEE-754 floating-point types ([`float32`](float32.md), [`float64`](float64.md)), [`bool`](bool.md), and [`char`](char.md)—live unboxed in 64-bit VM registers, copy by value, and can never hold `null`. Alongside them stand the zero-byte unit return type [`void`](void.md) and three built-in reference aggregates—[`string`](string.md), [`tuple`](tuple.md), and [`array`](array.md) (`Type[]`)—whose payloads live on the runtime `VirtualHeap`.

Across the compiler front-end, primitive types connect [Lexical Grammar](../lexical.md) directly to semantic type checking and layout generation. The immutable `KEYWORDS` table in [`crates/solix-common/src/tokens.rs`](../../../../crates/solix-common/src/tokens.rs) reserves `14` primitive type keywords (`void`, `bool`, `int8`, `int16`, `int32`, `int64`, `uint8`, `uint16`, `uint32`, `uint64`, `float32`, `float64`, `char`, `tuple`), while [`resolve_type_annotation`](../../../../crates/solix-compilation/src/phases/binder/type_resolver.rs) lowers both canonical keywords and C-family scalar aliases (`byte`, `short`, `int`, `long`, `ubyte`, `ushort`, `uint`, `ulong`, `float`, `double`), as well as `string` (`std.string`) and nested `Type[]` array annotations, into canonical [`Type`](../../../../crates/solix-common/src/types.rs) variants. During Pass 3 semantic analysis in the [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) stage, untyped literals infer default widths (`int32`, `int64`, `uint32`, `uint64`, `float64`, `char`, `bool`, `std.string`), narrow contextually when constant bounds fit the target scalar, widen strictly along lossless paths in `Type::is_widening_convertible_to`, and require explicit [`cast(expr, TargetType)`](../expressions/cast.md) conversions whenever precision or range could be lost.

> [!IMPORTANT]
> Scalar value primitives and `enum` types return `false` from `Type::is_reference_type()`: assigning `null` to any numeric, `bool`, or `char` binding fails statically with `E0203` (`TypeMismatch`), marking a scalar field `weak` triggers `E0229` (`InvalidWeakModifier`), and using `void` outside a callable return type triggers `E0254` (`VoidTypeNotAllowedHere`).

During bytecode emission and virtual machine execution, primitive classification drives both memory compaction and [ARC Memory Management](../../runtime/memory/arc.md). Because scalar primitives carry no heap identity, the emitter omits `IncRef` and `DecRef` barriers for them, excludes them from `ClassLayout::reference_field_offsets`, and assigns each scalar an exact `field_type_tag` so `VirtualHeap` objects and typed `BlockTag::ArrayRef` arrays pack `1`-byte, `2`-byte, `4`-byte, and `8`-byte payloads compactly while sign- or zero-extending back into `Value::I32`, `Value::I64`, `Value::F64`, or `Value::Bool` registers in the [Runtime Value Model](../../runtime/execution/value_model.md). By contrast, `tuple` and `array` allocate ARC-tracked heap blocks (`BlockTag::Tuple` and `BlockTag::ArrayRef`), whereas `string` uses immutable `BlockTag::String` byte buffers managed outside GC reference-field tracing (`is_gc_managed_reference_type() == false`).

> [!NOTE]
> Implicit numeric widening never permits lossy integer-to-float or cross-sign narrowing transitions: `int64` and `uint64` cannot implicitly widen to `float64` (which preserves only 53 significand bits), and `int32` cannot implicitly widen to `float32` (24 significand bits). All such conversions require an explicit `cast(expr, TargetType)` expression.

## Built-In Primitive Types

| Primitive | Description | Width | Range / Form |
| :--- | :--- | :--- | :--- |
| [int8](int8.md) | Signed 8-bit two's complement integer | 1 byte | `-128 ..= 127` |
| [int16](int16.md) | Signed 16-bit two's complement integer | 2 bytes | `-32_768 ..= 32_767` |
| [int32](int32.md) | Signed 32-bit two's complement integer | 4 bytes | `-2_147_483_648 ..= 2_147_483_647` |
| [int64](int64.md) | Signed 64-bit two's complement integer | 8 bytes | `-2^63 ..= 2^63 - 1` |
| [uint8](uint8.md) | Unsigned 8-bit byte integer | 1 byte | `0 ..= 255` |
| [uint16](uint16.md) | Unsigned 16-bit integer | 2 bytes | `0 ..= 65_535` |
| [uint32](uint32.md) | Unsigned 32-bit integer | 4 bytes | `0 ..= 4_294_967_295` |
| [uint64](uint64.md) | Unsigned 64-bit integer | 8 bytes | `0 ..= 2^64 - 1` |
| [float32](float32.md) | Single-precision IEEE-754 float | 4 bytes | `±3.4028235e38` |
| [float64](float64.md) | Double-precision IEEE-754 float | 8 bytes | `±1.7976931348623157e308` |
| [bool](bool.md) | Boolean truth value | 1 byte | `true` or `false` |
| [char](char.md) | 8-bit ASCII character scalar | 1 byte | Single-quoted literal `'A'` |
| [string](string.md) | Immutable UTF-8 heap string | Heap reference (`BlockTag::String`) | Quoted literal `"..."` |
| [tuple](tuple.md) | First-class heterogeneous tuple | 8-byte ARC handle (`BlockTag::Tuple`) | `(first, second)` or `tuple<...>` |
| [void](void.md) | Unit / empty callable return type | 0 bytes | Return type only (not instantiable) |
| [array](array.md) | Homogeneous heap-allocated array (`Type[]`) | ARC reference (`BlockTag::ArrayRef`) | `[first, second]` or `new Type[len]` |

---

## References

### Uses / Redirects To
- [Primitive `int8`](int8.md) — Normative specification for 1-byte signed two's complement integers (`-128 ..= 127`).
- [Primitive `int16`](int16.md) — Normative specification for 2-byte signed two's complement integers (`-32_768 ..= 32_767`).
- [Primitive `int32`](int32.md) — Normative specification for 4-byte signed integers, default integer literals, and `main()` return values.
- [Primitive `int64`](int64.md) — Normative specification for 8-byte signed integers and extended 64-bit register arithmetic.
- [Primitive `uint8`](uint8.md) — Normative specification for 1-byte unsigned byte integers.
- [Primitive `uint16`](uint16.md) — Normative specification for 2-byte unsigned integers.
- [Primitive `uint32`](uint32.md) — Normative specification for 4-byte unsigned integers.
- [Primitive `uint64`](uint64.md) — Normative specification for 8-byte unsigned integers.
- [Primitive `float32`](float32.md) — Normative specification for single-precision IEEE-754 floating-point scalars.
- [Primitive `float64`](float64.md) — Normative specification for double-precision IEEE-754 floating-point scalars.
- [Primitive `bool`](bool.md) — Normative specification for boolean truth scalars required by conditional control flow.
- [Primitive `char`](char.md) — Normative specification for single-byte character scalars and escape literals.
- [Primitive `string`](string.md) — Normative specification for immutable UTF-8 heap strings backed by `std.string`.
- [Primitive `tuple`](tuple.md) — Normative specification for structural and dynamic heterogeneous tuples.
- [Primitive `void`](void.md) — Normative specification for the zero-byte unit callable return type.
- [Primitive `array`](array.md) — Normative specification for fixed-length homogeneous multidimensional heap arrays.
- [Static Type System](../types.md) — Defines how primitives compose with nominal classes, interfaces, enums, generics, and callable pointers.
- [Binder Type Resolver](../../compilation/pipeline/binder/type_resolver.md) — Documents AST `TypeAnnotation` resolution into `PrimitiveKind` and `Type` variants.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Details literal inference, contextual narrowing, widening rules, and operator type checking.
- [Runtime Value Model](../../runtime/execution/value_model.md) — Specifies the tagged 64-bit `Value` register layout and NaN-boxed storage encoding.

### Used By / Referenced From
- [Language Specs Index](../README.md) — Links to this directory as one of the six normative language specification categories.
- [Language Architecture](../../../architecture/language.md) — Summarizes the scalar-versus-reference primitive partition within the overall language pipeline.
- [Static Type System](../types.md) — Delegates concrete scalar bit widths, literal ranges, and representation details to the primitives subtree.
- [Lexical Grammar](../lexical.md) — Connects reserved primitive keywords and literal tokenization to each primitive type's semantics.
- [Variables & Types Guide](../../../guide/04_variables_and_types.md) — Directs tutorial readers here for exhaustive type ranges and storage semantics.
