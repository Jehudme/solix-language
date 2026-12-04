# Primitive Type: `uint8`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/lexing/lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `uint8` primitive is Solix's unsigned 8-bit integer type, representing exact whole numbers across the closed interval `0` through `255` (`0x00` through `0xFF`). Because Solix enforces explicit bit-width discipline across all scalar types rather than platform-dependent integer widths, `uint8` serves as the canonical currency for raw binary octets, pixel channels, network packet headers, cryptographic buffers, and compact byte arrays (`uint8[]`). For C-family familiarity, [`resolve_type_annotation`](../../compilation/pipeline/binder/type_resolver.md) also accepts the contextual alias `ubyte` and lowers it identically to `PrimitiveKind::UInt8`. As a non-nullable value primitive defined by `PrimitiveKind::UInt8` in [the Static Type System](../types.md), a `uint8` binding always holds a concrete numeric state, copies strictly by value on assignment or parameter passing, and never participates in heap allocation or Automatic Reference Counting.

Across the compilation pipeline, `uint8` moves through distinct lexical, syntactic, and semantic transformations before execution. During [lexical analysis](../../compilation/pipeline/lexer.md), `uint8` is scanned as the reserved keyword token `PrimitiveUint8`, while numeric constants such as `255`, `0xFF`, or `0b1111_1111` are tokenized generically as `Number` tokens. The [parser](../../compilation/pipeline/parser.md) accepts `uint8` anywhere a `type_annotation` is valid and decodes integer literals into `LiteralValue::Int` or `LiteralValue::UInt` AST nodes. During Pass 3 of semantic binding in [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md), contextual literal coercion (`coerce_literal_node_type`) narrows in-range integer literals (`0..=255`) directly to `uint8` without requiring an explicit `cast`, while rejecting negative or out-of-range constants and enforcing strict widening vs narrowing boundaries against sibling integer and floating-point types.

> [!NOTE]
> Although `uint8` occupies only **1 byte** in packed class instance fields and `uint8[]` heap arrays, the register virtual machine loads and computes `uint8` values in unboxed 32-bit signed-carrier slots (`Value::I32`) using unsigned division, remainder, logical right shift, and unsigned relational opcodes (`DivU32`, `ModU32`, `Lshr`, `LtU32`–`GteU32`) documented in the [Runtime Value Model](../../runtime/execution/value_model.md).

In runtime execution, `uint8` values incur zero heap retain/release overhead (`IncRef` and `DecRef` are never emitted for `uint8` bindings) and are excluded from cycle-collector tracing. Bytecode emission lowers `uint8` constants via `LoadI32`, evaluates expressions left to right, masks explicit `cast(expr, uint8)` operations through `CastCheck` with primitive tag `5`, and routes arithmetic or bitwise instructions cleanly to both the fast-path interpreter and Cranelift JIT registers.

## Syntax and Lexical Grammar

In Solix source grammar, `uint8` is a reserved primitive keyword matched unconditionally by `lookup_keyword` during lexing, meaning it cannot be repurposed as a variable, class, field, or method identifier; its C-family convenience alias `ubyte` is lexed as an `Identifier` and resolved contextually to `PrimitiveKind::UInt8` in type annotations by `type_resolver.rs`. In type positions, `uint8` forms a `base_type` terminal that may stand alone or compose into homogeneous array types (`uint8[]`, `uint8[][]`), typed tuple elements (`tuple<uint8, uint8>`), generic type arguments (`List<uint8>`), or function pointer signatures (`uint8(*)(uint8, uint8)`). It also participates in built-in type-parameterized expressions (`cast(expr, uint8)`, `default(uint8)`, and `sizeof(uint8)`).

```ebnf
uint8_type       ::= "uint8" ;
type_annotation  ::= base_type [ "(*)" "(" [ type_list ] ")" ] { "[]" } ;
base_type        ::= uint8_type | other_primitive_kw | qualified_ident [ "<" type_list ">" ] ;
uint8_literal    ::= decimal_lit | hex_lit | binary_lit ;
decimal_lit      ::= "0" | NON_ZERO_DEC { DEC | "_" } [ "L" | "l" ] ;
hex_lit          ::= ( "0x" | "0X" ) HEX { HEX | "_" } [ "L" | "l" ] ;
binary_lit       ::= ( "0b" | "0B" ) ( "0" | "1" ) { "0" | "1" | "_" } [ "L" | "l" ] ;
```

Numeric literals assigned to `uint8` follow the general integer lexical rules in [Lexical Grammar](../lexical.md). Decimal literals must not contain leading zeros followed by additional digits or underscores (such as `08` or `0_5`), which fail lexing with `E0016` (`LeadingZeroIntegerLiteral`). Hexadecimal (`0x` or `0X`) and binary (`0b` or `0B`) prefixes must be followed by at least one valid digit in their radix, failing with `E0014` (`MalformedHexLiteral`) or `E0015` (`MalformedBinaryLiteral`) otherwise. Underscore separators are permitted only between digits; leading, trailing, or consecutive underscores trigger `E0017` (`MalformedNumericLiteral`).

When a literal token passes lexing, the parser strips underscores, strips any optional `L` or `l` suffix, and parses the magnitude into a 64-bit integer (`LiteralValue::Int` for signed-range decimals, or `LiteralValue::UInt` for hex, binary, and large decimals). Any integer literal whose magnitude exceeds `u64::MAX` triggers `E0150` (`IntegerLiteralOverflow`) during parsing. Syntax recovery for malformed `uint8` declarations or `cast` forms emits `E0105` (`ExpectedTypeName`), `E0110` (`ExpectedTypeInCast`), or `E0169` (`ExpectedCommaInCast`), while attempting to write `dot`-separated paths in surrounding type annotations produces `E0157` (`DotNotAllowedInTypePath`).

## Contextual Rules, Modifiers, and Type Semantics

A `uint8` type annotation is valid in local variable declarations, class instance and `static` field declarations, method and free-function parameter and return types, `enum`-adjacent integer conversions, `switch` discriminants, and generic instantiations. By contrast, `uint8` is forbidden as the left-hand or target type of an `instanceof` expression because `instanceof` operates exclusively on reference types (and dynamic tuple indexing); passing `uint8` to `instanceof` emits `E0270` (`InvalidTypeForInstanceOf`). Similarly, `uint8` values cannot be initialized with or assigned `null`, nor thrown as exceptions (`E0316` `ThrowTypeNotException`) or caught in `catch` clauses (`E0315` `CatchTypeNotException`).

Modifier interactions on `uint8` declarations enforce strict storage and ownership boundaries. Class fields of type `uint8` accept one visibility modifier (`public`, `private`, `protected`, or `internal`), optionally combined with `static`, `const`, or `extern`; local `uint8` variables accept only `const` (`E0117` `ModifierOnLocalVariable` rejects visibility modifiers on locals). Applying `weak` to a `uint8` field is always rejected during Pass 2 type hierarchy validation with `E0229` (`InvalidWeakModifier`), because `weak` tracks non-owning heap object generations and cannot apply to unboxed value primitives. Marking a `uint8` local or field `const` requires a compile-time constant expression initializer (`E0287` `InvalidExpressionInConstantContext` if omitted or non-constant) and forbids subsequent reassignment (`E0210` `CannotAssignToConst`). Duplicate or conflicting modifiers trigger `E0172`, `E0173`, `E0273`, `E0274`, or `E0275`.

> [!IMPORTANT]
> Binary arithmetic (`+`, `-`, `*`, `/`, `%`) between two `uint8` expressions promotes the expression result type to `int32` during semantic type checking, unless one operand is a wider numeric type (`uint32`, `uint64`, `int64`, `float32`, or `float64`). Assigning the sum of two `uint8` variables back into a `uint8` binding therefore requires an explicit `cast(sum_expr, uint8)`.

Coercion and compatibility rules for `uint8` distinguish contextual literals from typed expressions. A bare integer literal without context defaults to `int32` (decimal) or `uint32` (hex/binary within 32 bits), but in any typed context expecting `uint8`—variable initialization, assignment, field initialization, default parameter values, return statements, or single-literal binary operations—any non-negative literal in `0..=255` coerces implicitly to `uint8`. Negative literals (`-1`) and out-of-range literals (`256`) fail literal compatibility, triggering `E0203` (`TypeMismatch`), `E0240` (`FieldInitializerTypeMismatch`), `E0239` (`ArgumentTypeMismatch`), `E0213` (`ReturnTypeMismatch`), or `E0286` (`ParameterDefaultValueMismatch`).

For already-typed `uint8` expressions, `Type::is_widening_convertible_to` permits lossless implicit widening to `uint16`, `uint32`, `uint64`, `int16`, `int32`, `int64`, `float32`, and `float64`. Notice that `uint8` cannot widen implicitly to `int8` because values `128..=255` exceed `int8`'s signed maximum (`127`); converting `uint8` to `int8`, or narrowing any wider numeric type (`int32`, `uint16`, `float64`) down to `uint8`, requires an explicit `cast(expr, uint8)` expression. Enum variants are implicitly assignable to `uint8`, and reading an uninitialized local `uint8` variable before definite assignment raises `E0272` (`UninitializedVariableUsed`).

All binary expressions involving `uint8` evaluate their left operand completely before evaluating their right operand, and `uint8` expressions support all unary numeric operators (`+`, `-`, `~`, `++`, `--`), bitwise operators (`&`, `|`, `^`, `<<`, `>>`), relational comparisons (`==`, `!=`, `<`, `<=`, `>`, `>=`), array indexing (`buffer[byte_index]`), and array length expressions (`new uint8[byte_count]`). Applying logical negation `!` to a `uint8` expression fails type checking with `E0203` (`expected 'bool'`), because Solix conditions and `!` require strict `bool` operands (`E0249` `LogicalConditionNotBoolean`).

## Ownership, Lowering, and Runtime Behavior

Because `Type::is_reference_type()` returns `false` for `PrimitiveKind::UInt8`, `uint8` values bypass Automatic Reference Counting entirely. The bytecode emitter never inserts `IncRef` (`0xC0`) or `DecRef` (`0xC1`) around `uint8` locals, parameters, or return values, and [Class Layout](../../compilation/pipeline/binder/layout.md) omits `uint8` field offsets from both `reference_field_offsets` and `weak_field_offsets`. Consequently, `uint8` bindings never enter the cycle collector's candidate buffer and have trivial destruction semantics.

In memory, `uint8` balances compact storage against uniform register execution. Within [Object Layout](../../runtime/memory/object_layout.md), a `uint8` class field carries `byte_size() == 1` and `field_type_tag == 2`, while the class layout allocator advances `current_field_offset` by at least 4 bytes (`field_size.max(4)`); `GetField` and `SetField` route `field_tag == 2` through `execute_get_field_slow` (`read_u8`, zero-extending to `Value::I32`) and `execute_set_field_slow` (`write_u8`, masking the low 8 bits). In heap-allocated `uint8[]` arrays, elements pack densely at **1 byte per element** (`elem_size = 1`, `elem_type_tag = 5`) and decode via `decode_array_element_slow` (`raw_word as u8 as i32`) into `Value::I32`. In active VM registers and NaN-boxed 64-bit slots, `uint8` resides as `Value::I32` (tagged with `TAG_I32 = 0x7FFE_0000_0000_0000` when boxed via `to_raw_u64`).

> [!TIP]
> Storing large byte buffers as `uint8[]` rather than `int32[]` cuts [Virtual Heap](../../runtime/memory/virtual_heap.md) consumption by 75% (1 byte per element versus 4 bytes) while keeping register arithmetic in fast unboxed 32-bit VM and JIT slots.

During lowering in [Bytecode Emitter](../../compilation/pipeline/emitter/bytecode_emitter.md), `uint8` constants emit `LoadI32`, `sizeof(uint8)` emits `LoadI32` with constant `1`, and `default(uint8)` emits `LoadI32` with `0`. Arithmetic and bitwise operations select 32-bit unsigned-aware opcodes (`AddI32`, `SubI32`, `MulI32`, `DivU32`, `ModU32`, `Band`, `Bor`, `Bxor`, `Bnot`, `Shl`, `Lshr`, `EqI32`, `NeqI32`, `LtU32`, `LteU32`, `GtU32`, `GteU32`). Explicit `cast(expr, uint8)` emits `CastCheck` with primitive tag `5`, which truncates and zero-extends (`raw as u8 as i32`) at runtime, or `ConvFToI` followed by masking semantics when converting from floating-point registers. At runtime in [Interpreter Dispatch](../../runtime/execution/interpreter.md), dividing or taking modulo by `0` in `DivU32` or `ModU32` raises [Runtime Trap](../../runtime/errors/runtime_traps.md) `R0003` (`DivideByZero`), while negative shift counts in `Shl` or `Lshr` raise `R0026` (`InvalidOperand`).

## Verified Examples and Anti-Patterns

The following complete `.slx` program demonstrates valid `uint8` declarations, hexadecimal and binary literal coercion, widening into `int32`, `sizeof(uint8)` and `default(uint8)`, dense `uint8[]` byte array allocation, bitwise masking, and explicit narrowing with `cast(..., uint8)`.

```solix
package app.prim_uint8;

public class Main {
    public static uint8 blend_channel(uint8 base_channel, uint8 mask_bits) {
        uint8 masked = cast(base_channel & mask_bits, uint8);
        return masked;
    }

    public static int32 main() {
        const uint8 max_alpha = 255;
        uint8 red_channel = 0xC0;
        uint8 green_channel = 0b0011_1100;
        uint8 zero_byte = default(uint8);

        uint8[] pixel_bytes = new uint8[4];
        pixel_bytes[0] = red_channel;
        pixel_bytes[1] = green_channel;
        pixel_bytes[2] = Main::blend_channel(max_alpha, 0x0F);
        pixel_bytes[3] = zero_byte;

        int32 byte_width = sizeof(uint8);
        int32 widened_sum = pixel_bytes[0] + pixel_bytes[2] + byte_width;
        return widened_sum - 208;
    }
}
```

In this valid example, literals `255`, `0xC0`, `0b0011_1100`, and `0x0F` all lie within `0..=255` and coerce contextually to `uint8`. Indexing `pixel_bytes` reads packed 1-byte elements from the `VirtualHeap`, and `pixel_bytes[0] + pixel_bytes[2]` promotes to `int32` automatically so `widened_sum` adds without casts. In `blend_channel`, the bitwise `&` expression produces an `int32`-carrier type that is explicitly narrowed back to `uint8` via `cast(..., uint8)`.

```solix
// Anti-Pattern: invalid null, out-of-range literal, weak modifier, and arithmetic narrowing
package app.prim_uint8_invalid;

public class BadByteHolder {
    // Triggers E0229 (InvalidWeakModifier): 'weak' requires a reference type.
    private weak uint8 invalid_weak_byte = 1;

    public static int32 main() {
        // Triggers E0203 (TypeMismatch): value primitives cannot be null.
        uint8 nullable_byte = null;

        // Triggers E0203 (TypeMismatch): 256 exceeds uint8 maximum (255).
        uint8 overflow_byte = 256;

        // Triggers E0203 (TypeMismatch): uint8 + uint8 yields int32, requiring cast(..., uint8).
        uint8 first_byte = 10;
        uint8 second_byte = 20;
        uint8 uncast_sum = first_byte + second_byte;

        return 0;
    }
}
```

Every construct in the anti-pattern triggers a compile-time diagnostic before bytecode generation. Declaring `weak uint8` violates Pass 2 reference-field rules (`E0229`), assigning `null` or `256` fails Pass 3 type checking (`E0203`), and assigning `first_byte + second_byte` (`int32`) directly to `uint8` without `cast(..., uint8)` also triggers `E0203` because implicit narrowing is prohibited.

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Lists all 16 built-in Solix primitive types and contrasts value vs ARC reference storage.
- [Static Type System](../types.md) — Defines `type_annotation` grammar, widening chains, and non-nullable primitive invariants.
- [Lexical Grammar](../lexical.md) — Specifies integer radix prefixes, underscore separator placement, and `E0014`–`E0017` lexical diagnostics.
- [Explicit Cast Expression](../expressions/cast.md) — Documents `cast(expr, uint8)` syntax and narrowing masking behavior.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Details contextual literal coercion (`0..=255`) and binary promotion rules.
- [Runtime Value Model](../../runtime/execution/value_model.md) — Explains `Value::I32` register storage and 64-bit NaN-boxing encoding.
- [Runtime Traps](../../runtime/errors/runtime_traps.md) — Documents `R0003` (`DivideByZero`) and `R0026` (`InvalidOperand`) runtime traps.

### Used By / Referenced From
- [Primitives Index](README.md) — Indexes `uint8` as the canonical 1-byte unsigned primitive type.
- [Static Type System](../types.md) — References `uint8` in numeric widening chains (`uint8` to `uint16`/`uint32`/`uint64`/`int16`–`int64`/`float32`–`float64`).
- [Literal Expression](../expressions/literal.md) — Relies on `uint8` target ranges (`0..=255`) during contextual integer literal coercion.
- [Array Creation Expression](../expressions/array_creation.md) — Uses `uint8` element sizing (`1` byte) when allocating dense `uint8[]` byte buffers.
