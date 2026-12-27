# Lexical Grammar

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/tokens.rs`](../../../crates/solix-common/src/tokens.rs), [`crates/solix-compilation/src/phases/lexing/lexer.rs`](../../../crates/solix-compilation/src/phases/lexing/lexer.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../crates/solix-compilation/src/phases/parser/parser.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The Solix lexical grammar defines how UTF-8 `.slx` source files are segmented into terminal tokens—identifiers, `58` reserved keywords, numeric, character, and string literals, operators, and punctuation—after stripping optional UTF-8 Byte Order Marks (`0xEF 0xBB 0xBF`), ASCII whitespace, and comments. Separating lexical scanning from literal value decoding keeps tokenization single-pass and deterministic across batch builds (`solix build`), static checks (`solix check`), formatting ([Formatter Tool](../toolchain/tools/formatter.md)), and editor highlighting ([LSP Semantic Tokens](../toolchain/services/lsp/editing_and_highlighting.md)).

> [!IMPORTANT]
> Lexical scanning reports codes `E0000` and `E0011`–`E0018` in [Lexer Errors](../compilation/diagnostics/lexer_errors.md), whereas literal magnitude overflow (`E0150`), invalid escape sequences (`E0151`), and empty or multi-character `char` literals (`E0152`, `E0153`) are reported during literal decoding in [Parser Errors](../compilation/diagnostics/parser_errors.md).

## Syntax and Lexical Grammar

Every `.slx` compilation unit is scanned from byte `0` (or byte `3` when a UTF-8 BOM is present) to EOF according to the following EBNF grammar:

```ebnf
input_unit        ::= [ utf8_bom ] { whitespace | line_comment | block_comment | token } ;
utf8_bom          ::= "\xEF\xBB\xBF" ;
whitespace        ::= " " | "\t" | "\r" | "\n" ;
line_comment      ::= "//" { any_byte_except_lf } ;
block_comment     ::= "/*" { any_byte } "*/" ;

token             ::= identifier | keyword | numeric_lit | char_lit | string_lit | operator | punctuation ;

identifier        ::= ( ASCII_ALPHA | "_" ) { ASCII_ALPHANUMERIC | "_" } ;

numeric_lit       ::= hex_lit | binary_lit | decimal_lit ;
hex_lit           ::= "0" ( "x" | "X" ) hex_digits [ "L" | "l" ] ;
binary_lit        ::= "0" ( "b" | "B" ) bin_digits [ "L" | "l" ] ;
decimal_lit       ::= dec_digits [ "." dec_digits_opt ] [ exponent ] [ "f" | "F" | "L" | "l" ] ;
exponent          ::= ( "e" | "E" ) [ "+" | "-" ] dec_digits ;

hex_digits        ::= HEX_DIGIT { [ "_" ] HEX_DIGIT } ;
bin_digits        ::= ( "0" | "1" ) { [ "_" ] ( "0" | "1" ) } ;
dec_digits        ::= DEC_DIGIT { [ "_" ] DEC_DIGIT } ;
dec_digits_opt    ::= [ dec_digits ] ;

char_lit          ::= "'" ( escape_seq | char_unit ) "'" ;
string_lit        ::= '"' { escape_seq | string_unit } '"' ;
escape_seq        ::= "\\" ( "n" | "t" | "r" | "\\" | "'" | '"' | "0"
                           | "x" HEX_DIGIT HEX_DIGIT
                           | "u{" HEX_DIGIT [ HEX_DIGIT [ HEX_DIGIT [ HEX_DIGIT [ HEX_DIGIT [ HEX_DIGIT ] ] ] ] ] "}" ) ;

operator          ::= "=" | "?" | "+" | "-" | "*" | "/" | "%"
                    | "+=" | "-=" | "*=" | "/=" | "%=" | "++" | "--"
                    | "==" | "!=" | "<" | ">" | "<=" | ">="
                    | "&&" | "||" | "!" | "~" | "|" | "^" | "<<" | ">>" | "=>" ;

punctuation       ::= ";" | "," | "." | ":" | "::" | "(" | ")" | "{" | "}" | "[" | "]" | "[]" | "&" | "..." ;
```

### Whitespace, Comments & Delimiters

ASCII whitespace (`0x20`, `0x09`, `0x0D`, `0x0A`) and comments act strictly as token separators. Single-line comments (`//`) extend to `\n` or EOF. Block comments (`/* ... */`) do **not** nest: scanning stops at the first `*/`, and reaching EOF without a closing `*/` emits `E0013` (`UnterminatedBlockComment`).

Maximal-munch scanning forms multi-character punctuation tokens deterministically: adjacent `[` and `]` without intervening whitespace form `[]` (used in array types, empty array literals, and zero-capture lambdas), `...` forms the ellipsis token, `::` forms scope resolution, `=>` forms the lambda arrow, and `>>` forms right shift. Inside nested generic argument lists such as `List<List<int32>>`, `>>` is split transparently into two closing `>` tokens so no whitespace is required between closing angle brackets. Any unrecognized byte emits `E0000` (`UnknownToken`).

### Numeric, Character & String Literals

Numeric literals enforce strict radix and separator hygiene:

- **Hexadecimal (`0x`/`0X`) and Binary (`0b`/`0B`):** Require at least one digit and forbid leading, trailing, or consecutive `_` separators (`E0014` `MalformedHexLiteral`, `E0015` `MalformedBinaryLiteral`). Octal `0o` prefixes are not supported.
- **Leading Zeros:** Multi-digit decimal integers beginning with `0` (such as `07` or `0_5`) fail with `E0016` (`LeadingZeroIntegerLiteral`).
- **Decimal & Float Separators:** Underscores are valid strictly between digits (`1_000_000`); leading, trailing, or consecutive underscores and incomplete exponents fail with `E0017` (`MalformedNumericLiteral`). A trailing `.` after digits begins a floating-point literal (`1.0`, `1.`, `1.f`, `1.e5`) unless immediately followed by `..` or an alphabetic/underscore member name (excluding `f`/`F` suffix or `e`/`E` exponent), allowing method calls such as `42.to_string()`.
- **Overflow & Suffixes:** Integer literals accept an optional `L`/`l` suffix and float literals accept `f`/`F`; integer values exceeding `2^64 - 1` emit `E0150` (`IntegerLiteralOverflow`).
- **Strings & Characters:** Both `"..."` and `'...'` are strictly single-line; unescaped `\n`, `\r`, or EOF before the closing quote emits `E0011` (`UnterminatedStringLiteral`) or `E0012` (`UnterminatedCharacterLiteral`). Supported escapes are `\n`, `\t`, `\r`, `\\`, `\'`, `\"`, `\0`, `\xHH`, and `\u{H..HHHHHH}` (`1..=6` hex digits forming a valid Unicode scalar; invalid escapes emit `E0151`). Character literals must decode to exactly one character (`E0152` if empty `''`, `E0153` if multi-character `'ab'`).

## Reserved Keywords & Contextual Identifiers

Identifiers are strictly case-sensitive ASCII sequences matching `[A-Za-z_][A-Za-z0-9_]*`. Solix reserves exactly **`58` lowercase keywords** (`14` primitive type keywords and `44` language keywords); capitalized variants such as `IF`, `Class`, or `Int32` remain ordinary user identifiers.

| Category | Count | Reserved Keywords |
| :--- | :--- | :--- |
| **Primitive Types** | 14 | `void`, `bool`, `char`, `tuple`, `int8`, `int16`, `int32`, `int64`, `uint8`, `uint16`, `uint32`, `uint64`, `float32`, `float64` |
| **Access Visibility Modifiers** | 4 | `public`, `private`, `protected`, `internal` |
| **Storage, Ownership, Dispatch & Linkage Modifiers** | 10 | `static`, `const`, `virtual`, `override`, `abstract`, `final`, `inline`, `extern`, `weak`, `native` |
| **Module & Type Declarations** | 9 | `package`, `import`, `alias`, `class`, `interface`, `enum`, `operator`, `extends`, `implements` |
| **Control Flow & Error Handling** | 17 | `if`, `else`, `for`, `while`, `do`, `switch`, `case`, `default`, `break`, `continue`, `return`, `try`, `catch`, `finally`, `throw`, `assert`, `exit` |
| **Expressions & Allocation** | 4 | `new`, `super`, `instanceof`, `sizeof` |

> [!NOTE]
> **Contextual Identifiers (Not Reserved Keywords):** The words `true`, `false`, `null`, `this`, `cast` (when immediately followed by `(`), `as` (inside `import ... as Alias;`), `string`, and the C-family primitive aliases (`byte`, `short`, `int`, `long`, `ubyte`, `ushort`, `uint`, `ulong`, `float`, `double`) are lexed as ordinary identifiers and interpreted contextually by grammar position and type resolution.

## Default Literal Types & Contextual Narrowing

Uncontextualized literals receive canonical default types: decimal integers in `-2_147_483_648 ..= 2_147_483_647` infer `int32` and larger signed integers infer `int64`; hexadecimal and binary literals infer `uint32` up to `4_294_967_295` and `uint64` above; floating-point literals default to `float64`; character literals have type `char`; string literals have type `string`; `true`/`false` have type `bool`; and `null` has the null reference type. When a numeric literal (or unary-negated numeric literal) initializes a typed binding, argument, return value, or pairs with a typed numeric sibling in a binary expression, it narrows contextually without an explicit `cast` whenever its constant value fits within the target scalar's range.

A compilation unit collection supports up to `65,536` source files (`E0018` / `E0159` if exceeded).

> [!NOTE]
> **Compiler & Runtime Lowering:** Zero-copy `Span` tokenization, nested `>>` angle-bracket splitting, and literal decoding are documented in the [Lexer Pipeline Stage](../compilation/pipeline/lexer.md), [Spans & Tokens](../compilation/inputs/spans_and_tokens.md), and [Parser Pipeline Stage](../compilation/pipeline/parser.md). How scalar and string literal constants materialize in 64-bit VM registers and immutable heap buffers is specified in the [Runtime Value Model](../runtime/execution/value_model.md).

## Verified Examples and Anti-Patterns

The following valid Solix program demonstrates comments, hexadecimal and binary literals with `_` separators and `L` suffixes, floating-point exponents with `f` suffixes, escape sequences (`\n`, `\x41`, `\u{2605}`), contextual identifiers (`true`, `null`, `cast`), and nested generic `>>` closing brackets:

```solix
package app.lexical_demo;

public class Box<T> {
    public T stored_value;

    public Box(T initial_value) {
        this.stored_value = initial_value;
    }
}

public class Main {
    /*
     * Demonstrates valid numeric radices, escapes, contextual identifiers,
     * and nested generic closing brackets (`>>`).
     */
    public static int32 main() {
        uint32 hex_mask = 0xFF00_00FF;
        uint64 bit_flags = 0b1010_0101L;
        float32 scale_factor = 1.25e-1f;
        char letter_code = '\x41';
        string banner_text = "Star \u{2605}\nDone";
        bool active_flag = true;
        Box<Box<int32>> nested_box = new Box<Box<int32>>(null);

        if (active_flag && letter_code == 'A' && nested_box != null) {
            int32 scaled_bits = cast(bit_flags, int32) + cast(scale_factor, int32);
            return cast(hex_mask & 0x00FF, int32) + scaled_bits - banner_text.length;
        }
        return 0;
    }
}
```

```solix
// Anti-Pattern: each line triggers a verified lexical or literal-decoding diagnostic
package app.lexical_errors;

public class Main {
    public static int32 main() {
        // E0016 (LeadingZeroIntegerLiteral): decimal integers cannot start with 0
        // int32 bad_octal = 0755;

        // E0014 (MalformedHexLiteral) and E0015 (MalformedBinaryLiteral): missing digits or trailing '_'
        // int32 bad_hex = 0x;
        // int32 bad_bin = 0b1010_;

        // E0017 (MalformedNumericLiteral): consecutive underscores or missing exponent digits
        // float64 bad_exp = 1__0.0e+;

        // E0011 (UnterminatedStringLiteral) and E0012 (UnterminatedCharacterLiteral)
        // string open_str = "missing quote;
        // char open_char = 'A;

        // E0151 (InvalidEscapeSequence), E0152 (EmptyCharacterLiteral), E0153 (MultiCharacterLiteral)
        // string bad_esc = "\q";
        // char empty_char = '';
        // char multi_char = 'ab';

        // E0150 (IntegerLiteralOverflow): exceeds 2^64 - 1
        // uint64 huge_val = 99999999999999999999999999;

        // E0000 (UnknownToken): unrecognized '$' byte
        // int32 invalid_sym = @;
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Primitives Index](primitives/README.md) — Documents all `16` primitive types (`int8`..`uint64`, `float32`, `float64`, `bool`, `char`, `string`, `tuple`, `void`, `array`) mapped from lexical tokens and literals.
- [Lexer Pipeline Stage](../compilation/pipeline/lexer.md) — Details lexical scanner execution inside the compilation pipeline.
- [Spans & Tokens](../compilation/inputs/spans_and_tokens.md) — Defines zero-copy byte spans and source-file coordinate mapping.
- [Lexer Errors](../compilation/diagnostics/lexer_errors.md) — Catalogs diagnostics `E0000` and `E0011`–`E0018` emitted during lexical scanning.
- [Parser Pipeline Stage](../compilation/pipeline/parser.md) — Explains generic `>>` bracket splitting and literal decoding (`E0150`–`E0153`).
- [Parser Errors](../compilation/diagnostics/parser_errors.md) — Catalogs parser literal and syntax diagnostics `E0101`–`E0200`.
- [Runtime Value Model](../runtime/execution/value_model.md) — Specifies how scalar and string literal constants materialize in VM values.
- [Formatter Tool](../toolchain/tools/formatter.md) — Describes canonical formatting of Solix comments, whitespace, and tokens.

### Used By / Referenced From
- [Language Specs Index](README.md) — Lists this specification as the foundational lexical entry point of the language tier.
- [Static Type System](types.md) — Builds type-annotation syntax and literal typing rules atop these terminal tokens.
- [Literal Expression](expressions/literal.md) — Defines expression-level typing for numeric, `char`, `string`, `bool`, and `null` tokens.
- [Declarations Index](statements/declarations/README.md) — Relies on identifier, keyword, and modifier token classifications for all declaration grammars.
- [Lexer Pipeline Stage](../compilation/pipeline/lexer.md) — Implements the compiler scanner conforming to this lexical grammar.
- [LSP Semantic Tokens](../toolchain/services/lsp/editing_and_highlighting.md) — Maps token classifications into editor syntax-highlighting categories.
