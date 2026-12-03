# Literal Expressions

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs), [`crates/solix-compilation/src/phases/lexing/lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Literal expressions represent compile-time constant values written directly in source code across seven variants of [`LiteralValue`](../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs): signed 64-bit integers (`Int(i64)`), unsigned 64-bit integers (`UInt(u64)`), IEEE-754 double-precision floating-point values (`Float(f64)`), decoded UTF-8 strings (`String(String)`), decoded Unicode scalar characters (`Char(char)`), booleans (`Bool(bool)`), and the null reference constant (`Null`). Every literal parses at the `parse_primary` level into `Expression::Literal { span, value }` and serves as an atomic operand for arithmetic, comparisons, constant initializers, `switch` `case` labels, and reference nullability checks.

Solix deliberately splits lexical scanning from literal decoding and contextual type narrowing so each compiler phase maintains a clean, zero-allocation responsibility boundary. During [Lexing](../../compilation/pipeline/lexer.md), `LexerState` validates token boundaries—rejecting leading-zero decimal integers (`E0016`), malformed radices (`E0014`, `E0015`), bad underscore placement (`E0017`), and unterminated quotes (`E0011`, `E0012`)—while recording only `TokenKind` and `Span`. During [Parsing](../../compilation/pipeline/parser.md), `parse_numeric_literal`, `parse_string_literal`, and `parse_char_literal` strip numeric `_` separators, parse radices and exponents (`E0150` on overflow), and decode escape sequences (`E0151`–`E0153`).

During Pass 3 semantic binding in [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), literals receive canonical default types when evaluated standalone—`int32` or `int64` for signed integers, `uint32` or `uint64` for unsigned/radix integers, `float64` for floats, `std.string` for strings, `char` for characters, `bool` for booleans, and `Type::Null` for `null`—and transparently undergo lossless range-checked narrowing via `coerce_literal_node_type` whenever initialized into narrower target types (such as `uint8`, `int16`, `float32`, or `char[]`). Finally, [`Emitter::emit_literal`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) lowers scalar literals directly into register immediates (`LoadI32`, `LoadBool`, `LoadNull`) or [Constant Pool](../../compilation/pipeline/emitter/constant_pool.md) loads (`LoadConst`, `LoadF64`) with zero runtime parsing overhead.

> [!NOTE]
> Complete character-level scanner rules, radix underscore constraints, and escape-sequence tables are documented in [Lexical Grammar](../lexical.md); this specification details expression-level parsing, semantic narrowing, and runtime lowering of literal constants.

> [!IMPORTANT]
> Literal `null` evaluates to `Type::Null`, which is assignable **only** to reference types (`class`, `interface`, `array`, `tuple`, `FunctionPointer`). Assigning `null` to any scalar primitive or `enum` triggers `E0203` (`TypeMismatch`), and throwing `null` (`throw null;`) fails with `E0298` (`CannotThrowNull`).

## Syntax and Lexical Grammar

Literal expressions originate from `TokenKind::Number`, `TokenKind::String`, `TokenKind::Char`, and the contextual `TokenKind::Identifier` lexemes `"true"`, `"false"`, and `"null"` inside `parse_primary`:

```ebnf
literal         ::= number_lit | string_lit | char_lit | "true" | "false" | "null" ;

number_lit      ::= hex_lit | binary_lit | decimal_lit ;
hex_lit         ::= "0" ( "x" | "X" ) hex_digits [ "L" | "l" ] ;
binary_lit      ::= "0" ( "b" | "B" ) bin_digits [ "L" | "l" ] ;
decimal_lit     ::= dec_digits [ "." [ dec_digits ] ] [ exponent ] [ "f" | "F" | "L" | "l" ] ;
exponent        ::= ( "e" | "E" ) [ "+" | "-" ] dec_digits ;

hex_digits      ::= HEX_DIGIT { [ "_" ] HEX_DIGIT } ;
bin_digits      ::= ( "0" | "1" ) { [ "_" ] ( "0" | "1" ) } ;
dec_digits      ::= DEC_DIGIT { [ "_" ] DEC_DIGIT } ;

char_lit        ::= "'" ( escape_seq | single_char ) "'" ;
string_lit      ::= '"' { escape_seq | string_char } '"' ;
escape_seq      ::= "\\" ( "n" | "t" | "r" | "\\" | "'" | '"' | "0"
                         | "x" HEX_DIGIT HEX_DIGIT
                         | "u{" HEX_DIGIT { HEX_DIGIT } "}" ) ;
```

In [`lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), `handle_number` enforces strict formatting invariants before handing tokens to the parser. Hexadecimal (`0x`/`0X`) and binary (`0b`/`0B`) literals require at least one digit and forbid leading, trailing, or consecutive `_` separators (`E0014` `MalformedHexLiteral`, `E0015` `MalformedBinaryLiteral`). Octal `0o` prefixes are unsupported, and multi-digit decimal integers starting with `0` (such as `075` or `0_5`) fail immediately with `E0016` (`LeadingZeroIntegerLiteral`). Decimal literals allow `_` strictly between digits and reject malformed underscores or empty exponents with `E0017` (`MalformedNumericLiteral`). When `.` follows decimal digits, `handle_number` attaches it to the floating-point token (`1.5`, `2.`, `1.f`, `1.e3`) unless followed by `..` or an identifier character, ensuring expressions such as `42.to_string()` keep `.` as `PunctuationDot`.

During parser literal decoding in [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_numeric_literal` removes all `_` characters and checks first for float markers (`.`, `e`, `E`, `f`, `F`), stripping trailing `f`/`F` and parsing as `f64`. Next, `0x`/`0b` literals strip optional `l`/`L` suffixes and parse via `u64::from_str_radix` into `LiteralValue::UInt` (emitting `E0150` `IntegerLiteralOverflow` if above `u64::MAX`), while decimal integers strip optional `l`/`L` and parse as `i64` into `LiteralValue::Int`—falling back to `u64` (`LiteralValue::UInt`) for magnitudes between `i64::MAX + 1` and `u64::MAX`, or emitting `E0150` when exceeding `u64::MAX`. Note that optional `L`/`l` and `f`/`F` suffixes are stripped during parsing rather than locking the node's semantic width; Pass 3 assigns width from value range and target context.

String (`"..."`) and character (`'...'`) literals cannot span unescaped line breaks (`\n` or `\r`); reaching EOL or EOF before the closing quote emits `E0011` (`UnterminatedStringLiteral`) or `E0012` (`UnterminatedCharacterLiteral`). Inside `decode_escape_sequence`, Solix supports `\n`, `\t`, `\r`, `\\`, `\'`, `\"`, `\0`, two-hex-digit `\xHH`, and braced Unicode escapes `\u{...}` accepting `1` to `6` hexadecimal digits forming a valid Unicode scalar (`char::from_u32`); invalid escapes emit `E0151` (`InvalidEscapeSequence`). Character literals additionally enforce exact single-character content after escape decoding, emitting `E0152` (`EmptyCharacterLiteral`) for `''` and `E0153` (`MultiCharacterLiteral`) for `'ab'`.

## Contextual Rules, Modifiers, and Type Semantics

Uncontextualized literals receive deterministic default types in `TypeCheckingVisitor::evaluate_expression_type_internal`. `LiteralValue::Int(val)` defaults to `int32` when `val` lies in `i32::MIN..=i32::MAX` (`-2147483648..=2147483647`) and `int64` otherwise. `LiteralValue::UInt(val)` defaults to `uint32` when `val <= u32::MAX` and `uint64` otherwise. `LiteralValue::Float` defaults to `float64`, `LiteralValue::Char` has type `char`, `LiteralValue::Bool` has type `bool`, `LiteralValue::String` has type `std.string`, and `LiteralValue::Null` has `Type::Null`. Because `parse_primary` parses `-2147483648` as `Unary('-', Literal(Int(2147483648)))` (or `UInt(9223372036854775808)` for `i64::MIN`), Pass 3 special-cases unary minus on those exact minimum-value boundary magnitudes so `-2147483648` evaluates directly to `int32` and `-9223372036854775808` evaluates directly to `int64` rather than overflowing.

Whenever a literal (or unary-negated numeric literal) appears in a typed context, Pass 3 calls `coerce_literal_node_type` (guarded by `is_literal_compatible_with_type`) to narrow or adapt the literal without requiring an explicit [`cast(expr, TargetType)`](cast.md). Integer literals coerce seamlessly to `int8` (`-128..=127`), `uint8` (`0..=255`), `int16` (`-32768..=32767`), `uint16` (`0..=65535`), `int32`, `uint32`, `int64`, `uint64`, `float32`, or `float64` whenever their mathematical value falls inside the target type's valid range. Floating-point literals (`LiteralValue::Float`) coerce cleanly to `float32` as well as `float64`, string literals coerce to `char[]` when `char[]` is explicitly expected, and `ArrayLiteral` elements recursively undergo contextual literal coercion. The same helper also triggers inside binary expressions: if one side is a typed numeric expression and the other side is a compatible literal (or negated literal), the literal adopts the sibling operand's numeric type automatically.

All literal expressions satisfy `is_constant_expression` (`true`) and `evaluate_integer_constant` (for `Int`/`UInt`), making them valid inside `const` field and `const` local initializers as well as `switch` `case` labels. However, literals are never l-values (`!is_lvalue`), so targeting a literal with `=` (`E0106` `InvalidAssignmentTarget`) or `++`/`--` (`E0107` `InvalidIncrementTarget`) fails during parsing. Likewise, writing a bare literal followed by `;` as an [Expression Statement](../statements/expression_statement.md) fails Pass 3 with `E0324` (`InvalidExpressionStatement`) because literals produce no observable side effects.

## Ownership, Lowering, and Runtime Behavior

In [`Emitter::emit_literal`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), bytecode emission dispatches on both the parsed `LiteralValue` and its coerced semantic `Type` stored in `node_types` (unwrapped through aliases via `unwrap_alias()`):

For `LiteralValue::Int` and `LiteralValue::UInt`, if Pass 3 coerced the literal to `float32` or `float64`, the emitter interns the converted `f64` value into the [Constant Pool](../../compilation/pipeline/emitter/constant_pool.md) (`pool.add_f64`) and emits `OpCode::LoadF64` (Format B). If coerced to `int64` or `uint64`—or if the literal magnitude falls outside `i32::MIN..=i32::MAX`—it interns the 64-bit bit pattern (`pool.add_i64`) and emits `OpCode::LoadConst` (Format B). All remaining integer literals within signed 32-bit range (`i32::MIN..=i32::MAX`, including `uint32` values up to `i32::MAX`) emit a single immediate instruction `OpCode::LoadI32` with zero constant-pool lookup. `LiteralValue::Float` always interns into `pool.add_f64` and emits `OpCode::LoadF64`; `LiteralValue::Char` emits `OpCode::LoadI32` with its Unicode scalar codepoint (`u32`); `LiteralValue::Bool` emits `OpCode::LoadBool` with immediate `1` or `0`; and `LiteralValue::Null` emits `OpCode::LoadNull`.

At runtime in the [Runtime Value Model](../../runtime/execution/value_model.md), numeric, character, boolean, and null literals reside unboxed in 64-bit `Value` register slots inside the active `CallFrame` and incur zero `VirtualHeap` allocation and zero ARC retain or release instructions. By contrast, `LiteralValue::String` interns its decoded UTF-8 byte string into the module string constant pool (`pool.add_string`) and loads via `OpCode::LoadConst` as a `BlockTag::String` reference on `VirtualHeap`. Because `std.string` returns `false` from `Type::is_gc_managed_reference_type()`, string constants carry no outgoing reference pointers and are excluded from cycle-collector object scanning, while local variables holding strings still participate in standard deterministic scope-exit `DecRef` cleanup.

## Verified Examples and Anti-Patterns

The valid example below illustrates decimal, underscore-delimited, hexadecimal, and binary integers, boundary minimum integers, floating-point exponents, contextual `uint8` and `float32` narrowing, character and Unicode string escapes, `char[]` coercion, and `null` reference initialization:

```solix
package app.literal_demo;

import solix.io.Console;

public class Main {
    public static const int32 MAX_BUFFER_BYTES = 4_096;

    public static int32 main() {
        uint8 byte_mask = 0xFF;
        uint16 bit_pattern = 0b1010_0101;
        int32 min_signed_32 = -2147483648;
        int64 wide_counter = 5_000_000_000L;
        float32 half_ratio = 5.0e-1f;
        char glyph_char = '\u{0041}';
        char[] raw_letters = "ABC";
        string greeting_msg = "Line1\nLine2\t\"Solix\"";
        string optional_label = null;
        bool ready_flag = true;

        if (ready_flag && optional_label == null && byte_mask == 255) {
            int64 combined_sum = wide_counter + cast(bit_pattern, int64) + cast(min_signed_32 == -2147483648 ? 1 : 0, int64);
            Console::println(greeting_msg);
            return cast(combined_sum - 5_000_000_000, int32) + raw_letters.length + cast(half_ratio * 2.0f, int32) + (glyph_char == 'A' ? 1 : 0);
        }
        return MAX_BUFFER_BYTES;
    }
}
```

The anti-pattern below shows lexical, parser, and semantic failures triggered by malformed literals: leading zeros in decimal integers (`E0016`), 64-bit integer overflow (`E0150`), empty or multi-character `char` literals (`E0152`, `E0153`), assigning `null` to a scalar primitive (`E0203`), and throwing `null` (`E0298`):

```solix
// Anti-Pattern: leading-zero decimals, overflow, invalid char literals, and null scalar/throw misuse
package app.literal_invalid;

public class Main {
    public static int32 main() {
        // int32 octal_attempt = 075;                 // E0016: LeadingZeroIntegerLiteral
        // uint64 too_large = 999999999999999999999;  // E0150: IntegerLiteralOverflow
        // char empty_char = '';                      // E0152: EmptyCharacterLiteral
        // char multi_char = 'ab';                    // E0153: MultiCharacterLiteral
        // int32 bad_null_scalar = null;              // E0203: TypeMismatch (cannot assign null to int32)
        // throw null;                                // E0298: CannotThrowNull
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Expressions Index](README.md) — Places literal constants at the primary atom tier of the expression grammar.
- [Lexical Grammar](../lexical.md) — Specifies scanner rules for numeric radices, underscores, single-line strings, and escape sequences.
- [Static Type System](../types.md) — Specifies default scalar types, `Type::Null` assignability, and contextual narrowing rules.
- [Unary Expressions](unary.md) — Documents unary minus boundary folding for `-2147483648` and `-9223372036854775808`.
- [Constant Pool](../../compilation/pipeline/emitter/constant_pool.md) — Documents deduplicated storage for 64-bit integer, `f64`, and UTF-8 string constants.
- [Runtime Value Model](../../runtime/execution/value_model.md) — Specifies unboxed scalar `Value` slots versus `BlockTag::String` heap handles.

### Used By / Referenced From
- [Expressions Index](README.md) — Indexes literal expressions as primary constant atoms.
- [Expression Statement](../statements/expression_statement.md) — Rejects standalone pure literal statements with `E0324`.
- [Switch Statement](../statements/control_flow/switch.md) — Accepts constant integer, character, and string literals as `case` labels.
- [Binary Expressions](binary.md) — Applies sibling literal coercion when combining typed numeric expressions with literal operands.
