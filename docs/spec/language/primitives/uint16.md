# Primitive Type: `uint16`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/lexing/lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `uint16` primitive is Solix's unsigned 16-bit integer type, spanning the exact closed domain `0` through `65_535` (`0x0000` through `0xFFFF`). Designed for systems, networking, and binary-protocol workloads—such as TCP/UDP port numbers, length-prefixed framing headers, UTF-16 code units, and 16-bit audio or sensor samples—`uint16` provides deterministic two-byte range guarantees with zero ambiguity across host architectures. As a non-nullable scalar value type (`PrimitiveKind::UInt16`) in [the Static Type System](../types.md), `uint16` variables are always initialized before read, copied by value across assignments and call frames, and completely isolated from heap allocation.

In the compiler pipeline, `uint16` undergoes a coordinated sequence from tokens to typed AST nodes. The [lexer](../../compilation/pipeline/lexer.md) emits the dedicated keyword token `PrimitiveUint16` for `uint16` while scanning numeric constants as generic `Number` tokens. The [parser](../../compilation/pipeline/parser.md) constructs `TypeAnnotation::Primitive` nodes in declarations, signatures, and `cast`/`sizeof`/`default` expressions, and decodes numeric literals into `LiteralValue::Int` or `LiteralValue::UInt`. During semantic analysis in [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md), Pass 3 checks contextual literal compatibility (`0..=65_535`), enforces lossless widening paths into 32-bit and 64-bit types, and rejects silent narrowing from signed or wider integers.

> [!NOTE]
> While `uint16` values pack into **2 bytes** inside class fields and `uint16[]` array elements on the heap, the register VM executes `uint16` computations inside unboxed 32-bit `Value::I32` registers using unsigned 32-bit division, remainder, logical right shift, and unsigned comparisons (`DivU32`, `ModU32`, `Lshr`, `LtU32`–`GteU32`) as defined in the [Runtime Value Model](../../runtime/execution/value_model.md).

At runtime, `uint16` imposes zero Automatic Reference Counting (`ARC`) cost: the emitter omits `IncRef` and `DecRef` instructions, `ClassLayout` excludes `uint16` fields from GC reference-offset tables, and the cycle collector never visits `uint16` values. Explicit narrowing casts (`cast(expr, uint16)`) lower to `CastCheck` with tag `6`, masking values cleanly to 16 unsigned bits (`raw as u16 as i32`), while arithmetic division or modulo by zero traps deterministically with `R0003` (`DivideByZero`).

## Syntax and Lexical Grammar

The keyword `uint16` is unconditionally reserved in `lookup_keyword` and produces `TokenKind::PrimitiveUint16`, while its C-family contextual alias `ushort` is lexed as an `Identifier` and mapped to `PrimitiveKind::UInt16` by [`resolve_type_annotation`](../../compilation/pipeline/binder/type_resolver.md). `uint16` cannot appear as a user-defined identifier, and it forms a valid `base_type` in any type annotation, including multidimensional array declarations (`uint16[]`), typed tuples (`tuple<uint16, string>`), generic parameters (`Optional<uint16>`), and callable function pointer signatures (`void(*)(uint16)`).

```ebnf
uint16_type      ::= "uint16" ;
type_annotation  ::= base_type [ "(*)" "(" [ type_list ] ")" ] { "[]" } ;
base_type        ::= uint16_type | other_primitive_kw | qualified_ident [ "<" type_list ">" ] ;
uint16_literal   ::= decimal_lit | hex_lit | binary_lit ;
decimal_lit      ::= "0" | NON_ZERO_DEC { DEC | "_" } [ "L" | "l" ] ;
hex_lit          ::= ( "0x" | "0X" ) HEX { HEX | "_" } [ "L" | "l" ] ;
binary_lit       ::= ( "0b" | "0B" ) ( "0" | "1" ) { "0" | "1" | "_" } [ "L" | "l" ] ;
```

Numeric literals written for `uint16` adhere to the numeric scanning rules of [Lexical Grammar](../lexical.md). Underscore grouping (such as `65_535` or `0xFF_00`) improves readability and is stripped before magnitude parsing, whereas leading, trailing, or consecutive underscores trigger `E0017` (`MalformedNumericLiteral`). Decimal integers beginning with `0` followed by digits or underscores trigger `E0016` (`LeadingZeroIntegerLiteral`), empty `0x` prefixes trigger `E0014` (`MalformedHexLiteral`), and empty `0b` prefixes trigger `E0015` (`MalformedBinaryLiteral`).

During parsing, literals exceeding 64-bit integer capacity raise `E0150` (`IntegerLiteralOverflow`). Syntax errors around `uint16` type positions—such as missing type names or malformed `cast(value, uint16)` arguments—emit `E0105` (`ExpectedTypeName`), `E0110` (`ExpectedTypeInCast`), or `E0169` (`ExpectedCommaInCast`).

## Contextual Rules, Modifiers, and Type Semantics

`uint16` is permitted in local variables, `const` bindings, class instance and `static` fields, method/function parameters and return types, `switch` expressions, `sizeof(uint16)`, `default(uint16)`, and `cast(expr, uint16)`. It is disallowed as a type operand to `instanceof` (`E0270` `InvalidTypeForInstanceOf`), cannot hold `null`, and cannot appear in `throw` (`E0316`) or `catch` (`E0315`) exception clauses. Reading a local `uint16` variable along any control-flow path prior to definite initialization emits `E0272` (`UninitializedVariableUsed`).

Modifier rules mirror Solix's value-primitive discipline. On class fields, `uint16` combines legally with a single access modifier (`public`, `protected`, `private`, or `internal`) and optional `static`, `const`, or `extern`. Local `uint16` variables permit only `const` (`E0117` `ModifierOnLocalVariable` forbids visibility modifiers on locals). Placing `weak` on a `uint16` field fails Pass 2 hierarchy validation with `E0229` (`InvalidWeakModifier`) because value types have no heap reference identity. Declaring a `const uint16` field or local without a compile-time constant expression initializer emits `E0287` (`InvalidExpressionInConstantContext`), and reassigning a `const uint16` emits `E0210` (`CannotAssignToConst`). Non-applicable or duplicate modifiers trigger `E0172`, `E0173`, `E0273`, `E0274`, `E0275`, `E0174` (`static` on free functions), or `E0280` (`static` on constructors/destructors).

> [!IMPORTANT]
> Binary arithmetic (`+`, `-`, `*`, `/`, `%`) on two `uint16` operands promotes the resulting expression type to `int32` in Pass 3 type checking. Storing the result back into a `uint16` variable or passing it to a `uint16` parameter requires an explicit `cast(expr, uint16)`.

Contextual literal coercion accepts any non-negative `LiteralValue::Int` or `LiteralValue::UInt` in `0..=65_535` wherever `uint16` is expected—variable initializers, assignments, field initializers, default parameters, return statements, and single-literal binary operations. Negated literals (such as `-1`) and literals greater than `65_535` (such as `65_536`) are incompatible with `uint16` and emit `E0203` (`TypeMismatch`), `E0240` (`FieldInitializerTypeMismatch`), `E0239` (`ArgumentTypeMismatch`), `E0213` (`ReturnTypeMismatch`), or `E0286` (`ParameterDefaultValueMismatch`).

For non-literal expressions, `Type::is_widening_convertible_to` enables implicit lossless widening from `uint8` into `uint16`, and from `uint16` into `uint32`, `uint64`, `int32`, `int64`, `float32`, and `float64`. Notice that `uint16` does **not** widen implicitly to `int16` (`-32768..=32767`) or `int8` (`-128..=127`), nor can `int8` or `int16` widen to `uint16` (due to negative values); all such signed/unsigned or narrowing conversions require `cast(expr, TargetType)`. Both operands of any binary `uint16` expression evaluate strictly left to right, and `uint16` supports unary `+`, `-`, `~`, `++`, `--`, bitwise `&`, `|`, `^`, `<<`, `>>`, relational operators (`==`, `!=`, `<`, `<=`, `>`, `>=`), array indexing, and array size expressions. Logical `!` and boolean conditions reject `uint16` (`E0203` / `E0249`).

## Ownership, Lowering, and Runtime Behavior

`uint16` is classified as a non-reference value type (`is_reference_type() == false`, `is_gc_managed_reference_type() == false`). Therefore, [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md) emits zero `IncRef` or `DecRef` instructions for `uint16` registers or fields, and `ClassLayout` excludes `uint16` offsets from garbage-collected reference scanning. Destructors never run on `uint16` values, and cycle collection ignores them completely.

On the [Virtual Heap](../../runtime/memory/virtual_heap.md), `uint16` stores compactly while keeping register execution uniform. In [Object Layout](../../runtime/memory/object_layout.md), a `uint16` field has `byte_size() == 2` and `field_type_tag == 4`, with `ClassLayout` advancing field offsets by `field_size.max(4)` (4 bytes). Field loads (`GetField` with `flags = 8`) and stores (`SetField` with `field_tag = 4`) dispatch to `execute_get_field_slow` (`read_u16`, zero-extended to `Value::I32`) and `execute_set_field_slow` (`write_u16`, masking the low 16 bits). In `uint16[]` arrays, elements pack tightly at **2 bytes per element** (`elem_size = 2`, `elem_type_tag = 6`) and decode via `decode_array_element_slow` (`raw_word as u16 as i32`) into `Value::I32`. Inside VM register frames and NaN-boxed 64-bit slots, `uint16` lives as an immediate `Value::I32` (`TAG_I32`).

> [!WARNING]
> Because `uint16` arithmetic promotes to `int32` in the binder and runs in 32-bit `Value::I32` VM registers, intermediate operations do not wrap at `65_535` until explicitly narrowed via `cast(expr, uint16)` or stored into a `uint16` field or `uint16[]` array slot.

In [Bytecode Emitter](../../compilation/pipeline/emitter/bytecode_emitter.md), `uint16` literals emit `LoadI32`, `sizeof(uint16)` emits `LoadI32` with `2`, and `default(uint16)` emits `LoadI32` with `0`. Arithmetic and comparison lowering uses `AddI32`, `SubI32`, `MulI32`, unsigned `DivU32` and `ModU32`, bitwise `Band`/`Bor`/`Bxor`/`Bnot`/`Shl`/`Lshr` (unsigned logical right shift), and unsigned comparisons `LtU32`, `LteU32`, `GtU32`, `GteU32`. Explicit `cast(expr, uint16)` emits `CastCheck` with tag `6`, truncating to `raw as u16 as i32`, or `ConvFToI` when converting from floating-point values. In [Interpreter Dispatch](../../runtime/execution/interpreter.md) and Cranelift JIT execution, `/ 0` and `% 0` in `DivU32`/`ModU32` raise `R0003` (`DivideByZero`), and negative shift counts raise `R0026` (`InvalidOperand`) per [Runtime Traps](../../runtime/errors/runtime_traps.md).

## Verified Examples and Anti-Patterns

The valid example below illustrates `uint16` constants, `uint8`-to-`uint16` lossless widening, packed `uint16[]` array storage, unsigned bit shifts, `sizeof(uint16)`, and explicit narrowing with `cast(..., uint16)`.

```solix
package app.prim_uint16;

public class Main {
    public static uint16 pack_port_and_flags(uint8 service_flag, uint16 base_port) {
        uint16 widened_flag = service_flag;
        uint16 combined = cast((widened_flag << 8) | (base_port & 0x00FF), uint16);
        return combined;
    }

    public static int32 main() {
        const uint16 default_http_port = 8080;
        uint16 max_port = 65_535;
        uint16 empty_port = default(uint16);

        uint16[] port_table = new uint16[3];
        port_table[0] = default_http_port;
        port_table[1] = Main::pack_port_and_flags(0x1F, max_port);
        port_table[2] = empty_port;

        int32 width_bytes = sizeof(uint16);
        int32 check_sum = port_table[0] + port_table[1] + port_table[2] + width_bytes;
        return check_sum - 16273;
    }
}
```

In this valid program, `service_flag` (`uint8`) widens implicitly to `uint16` without a cast, `65_535` coerces contextually into `max_port`, and `port_table` allocates a 2-byte-per-element array on the heap. Because `(widened_flag << 8) | (base_port & 0x00FF)` yields an `int32`-typed bitwise result, `cast(..., uint16)` restores the `uint16` return type cleanly.

```solix
// Anti-Pattern: out-of-range literal, signed-to-uint16 coercion, and weak modifier
package app.prim_uint16_invalid;

public class BadPortConfig {
    // Triggers E0229 (InvalidWeakModifier): value types cannot be 'weak'.
    private weak uint16 weak_port = 80;

    public static int32 main() {
        // Triggers E0203 (TypeMismatch): 65536 exceeds uint16 maximum (65535).
        uint16 overflow_port = 65_536;

        // Triggers E0203 (TypeMismatch): signed int16 cannot implicitly convert to uint16.
        int16 signed_offset = -10;
        uint16 bad_port = signed_offset;

        // Triggers E0210 (CannotAssignToConst): const bindings are immutable.
        const uint16 fixed_port = 443;
        fixed_port = 8443;

        return 0;
    }
}
```

Each invalid pattern fails semantic binding cleanly: `weak uint16` triggers `E0229` in Pass 2, `65_536` and `int16`-to-`uint16` assignment trigger `E0203` in Pass 3, and reassigning `fixed_port` triggers `E0210`.

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Catalogs all built-in primitive types and compares `uint16` against `int16` and `uint32`.
- [Static Type System](../types.md) — Defines `uint16` widening rules (`uint8 -> uint16 -> uint32/uint64/int32/int64/float32/float64`).
- [Lexical Grammar](../lexical.md) — Specifies numeric literal bases, underscores, and `E0014`–`E0017` lexical diagnostics.
- [Explicit Cast Expression](../expressions/cast.md) — Describes explicit `cast(expr, uint16)` conversion and 16-bit masking.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Explains contextual literal range checks (`0..=65535`) and binary promotion.
- [Runtime Value Model](../../runtime/execution/value_model.md) — Documents `Value::I32` immediate representation and NaN-boxing.
- [Runtime Traps](../../runtime/errors/runtime_traps.md) — Details `R0003` (`DivideByZero`) and `R0026` (`InvalidOperand`) trap semantics.

### Used By / Referenced From
- [Primitives Index](README.md) — Indexes `uint16` in the unsigned integer primitive family.
- [Static Type System](../types.md) — References `uint16` as a widening target from `uint8` and source for `uint32`/`int32` and wider types.
- [Literal Expression](../expressions/literal.md) — Uses `uint16` range bounds (`0..=65535`) for contextual literal narrowing.
- [Binary Expressions](../expressions/binary.md) — Selects `DivU32`, `ModU32`, `Lshr`, and `LtU32`–`GteU32` opcodes for `uint16` expressions.
