# Primitive Type: `char`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `char` primitive represents a single character scalar in Solix, classified as `Type::Primitive(PrimitiveKind::Char)` in [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs). It serves as the element result type when indexing a [`string`](string.md) via `text[index]` as well as the static type of single-quoted character literals such as `'A'`, `'\n'`, `'\x41'`, and `'\u{0041}'`.

Solix scans single-quoted character literals in [`lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs) without allocating heap buffers during tokenization, checking only single-line quote termination (`E0012`) and deferring escape decoding and length validation to [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs). The parser decodes standard C-style, two-digit hex (`\xHH`), and braced Unicode (`\u{...}`) escapes (`E0151`) while rejecting empty (`''` -> `E0152`) or multi-character (`'ab'` -> `E0153`) literals.

> [!NOTE]
> `PrimitiveKind::Char.byte_size()` is `1` byte (matching `sizeof(char) == 1` and `1`-byte element packing in `char[]` arrays), whereas in 64-bit VM registers a `char` literal or value is held unboxed as a 32-bit scalar code point inside `Value::I32` without any ARC heap allocation.

During semantic binding, `char` is treated as a non-numeric, non-reference value type that supports equality (`==`, `!=`), relational ordering (`<`, `<=`, `>`, `>=`) against another `char`, `switch` case matching, and explicit conversions via `cast(...)`. Because `char` is distinct from `int8`, `uint8`, and `int32`, accidental arithmetic on characters is blocked at compile time unless explicitly cast.

## Syntax and Lexical Grammar

```ebnf
char_type_spec  ::= "char" ;
char_literal    ::= "'" ( escape_sequence | single_non_newline_char ) "'" ;
escape_sequence ::= "\\" ( "n" | "t" | "r" | "\\" | "'" | '"' | "0"
                         | "x" HEX_DIGIT HEX_DIGIT
                         | "u" "{" HEX_DIGIT { HEX_DIGIT } "}" ) ;
```

In [`tokens.rs`](../../../../crates/solix-common/src/tokens.rs), `char` is a reserved primitive keyword (`TokenKind::PrimitiveChar`). When `handle_character()` in [`lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs) scans an opening `'`, it consumes characters until a matching `'`, treating a preceding `\` as escaping the next byte so `'\''` and `'\\'` stay inside the token. If end-of-file or a newline (`\n` or `\r`) is encountered before the closing quote, the lexer emits `E0012` (`UnterminatedCharacterLiteral`) in [Lexer Errors](../../compilation/diagnostics/lexer_errors.md).

In `parse_char_literal()` inside [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), the parser inspects the slice between the outer single quotes. If the inner slice is empty (`''`), it records `E0152` (`EmptyCharacterLiteral`) and recovers with `'\0'`. If the first character is `\`, `decode_escape_sequence()` validates `\n`, `\t`, `\r`, `\\`, `\'`, `\"`, `\0`, exactly two hexadecimal digits after `\x`, or `1` to `6` hexadecimal digits enclosed in braces after `\u` producing a valid Unicode scalar value (`char::from_u32`); malformed escapes record `E0151` (`InvalidEscapeSequence`). Finally, if any remaining characters follow the decoded single character before the closing `'`, the parser records `E0153` (`MultiCharacterLiteral`) while returning the first decoded character for error recovery.

> [!TIP]
> Indexing a `string` value (`text[index]`) produces a `char` directly, and `solix::core::String` provides interoperability constructors `new String(char[] characters)` and `char_at(int32 index)` documented in [Solixlib String](../../solixlib/core/string.md).

## Contextual Rules, Modifiers, and Type Semantics

The `char` type is valid in variable declarations, parameters, non-constructor return types, class fields, `const` constants, `extern` and `native` FFI signatures, generic type arguments, arrays (`char[]`), and tuples (`(char, int32)`). Because `Type::Primitive(PrimitiveKind::Char).is_reference_type()` returns `false`, `char` cannot be assigned `null` (`E0203` `TypeMismatch`) and cannot be annotated with the [`weak`](../modifiers/weak.md) modifier on class fields (`E0229` `InvalidWeakModifier`).

Within expressions checked by [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), `PrimitiveKind::Char.is_numeric()` and `is_integer()` both return `false`. As a result, `char` does not implicitly widen to or from `int8`, `uint8`, `int32`, or `string` (`Type::is_widening_convertible_to()` returns `false`), and binary arithmetic operators (`+`, `-`, `*`, `/`, `%`) between two `char` values emit `E0203` (`TypeMismatch` expecting `"numeric type"`). However, `+` with one `string` operand and one `char` operand triggers string concatenation, yielding `string`. Bitwise operators (`&`, `|`, `^`, `<<`, `>>`, `~`) reject `char` with `E0288` (`BitwiseOperatorOnNonInteger`).

Relational ordering operators (`<`, `<=`, `>`, `>=`) explicitly permit comparing two `char` values (`pass3_type_checking.rs` checks `left_type == Char && right_type == Char`), returning `bool`, whereas comparing a `char` against an integer with `<` or `>=` emits `E0248` (`BinaryOperatorTypeMismatch`). Equality operators (`==`, `!=`) compare `char` values cleanly and return `bool`. Explicitly converting between `char` and integer scalars (for example `cast('A', int32)` or `cast(65, char)`) is supported via [Cast Expressions](../expressions/cast.md). On [`const`](../modifiers/const.md) declarations, `char` literals satisfy `is_constant_expression`, making `const char` values valid as [`switch`](../statements/control_flow/switch.md) case labels and preventing reassignment (`E0210` / `E0253`).

> [!WARNING]
> Because `char` is distinct from `uint8` and `int32`, using a `char` expression directly as an array subscript (`buffer['a']`) or array allocation length (`new int32['a']`) fails type checking unless explicitly converted to an integer type with `cast(...)`.

## Ownership, Lowering, and Runtime Behavior

Because `char` is an immediate value primitive, local bindings, parameters, and return values require no heap allocation and emit zero ARC `IncRef` or `DecRef` instructions. In [`pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), class fields of type `char` occupy `1` byte (`PrimitiveKind::Char.byte_size() == 1`) with minimum `4`-byte offset alignment, receive field type tag `2` (`u8` / `char` tag in [`ClassLayout`](../../compilation/pipeline/binder/layout.md)), and are excluded from `reference_field_offsets` and `weak_field_offsets`.

During bytecode generation in [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), `LiteralValue::Char(ch)` lowers to `OpCode::LoadI32` with the Unicode scalar code point `*ch as u32`. Similarly, `default(char)` lowers to `LoadI32` with `0` (`'\0'`), and `sizeof(char)` lowers to `LoadI32` with `1`. Relational and equality operations on `char` emit standard integer register comparisons (`EqI32`, `NeqI32`, `LtI32`, `LteI32`, `GtI32`, `GteI32`), meaning all `char` values in VM registers and `Value::I32` slots preserve their full 32-bit scalar code point.

When stored into a `char[]` heap array (`BlockTag::ArrayRef`), [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) encodes element type tag `12` and element size `1` byte in `OpCode::AllocArray`, packing each element as an `8`-bit code unit (`u8`) in the dense array payload; [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs) reads `elem_type_tag == 12` back as `Value::I32(raw_word as i32)`. When indexing a [`string`](string.md) (`text[index]`), `OpCode::GetArray` dispatches to `execute_get_array_special`, bounds-checks the byte offset (`R0004` `IndexOutOfBounds` if out of range), and returns `Value::I32(i32::from(byte_val))`. Because `Value` shares `Value::I32` between `char` and `int32` at runtime, `format_vm_value` in [`builtins.rs`](../../../../crates/solix-runtime/src/native/builtins.rs) prints unboxed `Value::I32` numerically unless converted via `"" + ch` or `solix::core::String`.

## Verified Examples and Anti-Patterns

The valid example below illustrates `char` literal escape sequences, `char` ordering comparisons, string subscripting returning `char`, explicit casting to `int32`, and `char[]` array allocation inside `Main`.

```solix
package app.prim_char;

import solix.io.Console;

public class Main {
    private static const char NEWLINE_MARKER = '\n';

    public static bool is_ascii_upper(char candidate) {
        return candidate >= 'A' && candidate <= 'Z';
    }

    public static int32 main() {
        char letter = 'S';
        char hex_a = '\x41';
        char unicode_z = '\u{005A}';
        string word = "Solix";
        char first_byte = word[0];
        char[] scratch = new char[3];
        scratch[0] = letter;
        scratch[1] = hex_a;
        scratch[2] = Main::NEWLINE_MARKER;

        if (Main::is_ascii_upper(first_byte) && unicode_z == 'Z') {
            int32 code_point = cast(scratch[1], int32);
            Console::println(code_point);
            return 0;
        }
        return 1;
    }
}
```

Supplying an empty character literal, multiple characters inside single quotes, an unrecognized escape sequence, `null` initialization, or direct arithmetic on `char` triggers compile-time errors across lexing, parsing, and Pass 3 type checking.

```solix
// Anti-Pattern: malformed char literals, null assignment, and char arithmetic
package app.prim_char_invalid;

public class InvalidChars {
    public static int32 main() {
        char empty_char = '';           // E0152: EmptyCharacterLiteral
        char two_chars = 'AB';          // E0153: MultiCharacterLiteral
        char bad_escape = '\q';         // E0151: InvalidEscapeSequence
        char null_char = null;          // E0203: TypeMismatch (expected 'char', found 'null')
        int32 bad_math = 'A' + 1;       // E0203: TypeMismatch (char is not numeric)
        return 0;
    }
}
```

Each defect above is diagnosed statically before execution: the parser records `E0152`, `E0153`, and `E0151` during primary literal decoding while recovering with `'\0'`, and Pass 3 reports `E0203` for both `null` assignment and non-numeric `+` arithmetic on `char`.

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Indexes `char` alongside all other scalar and aggregate primitives.
- [Static Type System](../types.md) — Defines value-primitive non-nullability and `cast(...)` rules.
- [Lexical Grammar](../lexical.md) — Specifies single-quoted `char` literal scanning and escape syntax.
- [String Primitive](string.md) — Details string indexing (`text[index]`) returning `char` and string concatenation with `char`.
- [Parser Errors](../../compilation/diagnostics/parser_errors.md) — Documents `E0151`, `E0152`, and `E0153` character literal diagnostics.
- [Solixlib String](../../solixlib/core/string.md) — Documents `String(char[])`, `char_at`, and UTF-8 conversion APIs.
- [Runtime Value Model](../../runtime/execution/value_model.md) — Explains `Value::I32` immediate representation for scalar code points.

### Used By / Referenced From
- [Primitives Index](README.md) — Groups `char` among the 12 unboxed stack/register primitives.
- [Static Type System](../types.md) — References `char` as a distinct non-numeric scalar type.
- [Literal Expression](../expressions/literal.md) — Covers `LiteralValue::Char` expression typing.
- [Array & String Indexing](../expressions/array_access.md) — Produces `char` when indexing a `string`.
- [String Primitive](string.md) — Uses `char` as the subscript element type of `string`.
