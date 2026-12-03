# Lexical Grammar

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/tokens.rs`](../../../crates/solix-common/src/tokens.rs), [`crates/solix-compilation/src/phases/lexing/lexer.rs`](../../../crates/solix-compilation/src/phases/lexing/lexer.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../crates/solix-compilation/src/phases/parser/parser.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The Solix lexical grammar defines how raw UTF-8 source buffers are segmented into terminal [`Token`](../../../crates/solix-common/src/tokens.rs) values consumed by the recursive-descent parser and IDE tooling. Driven by [`tokenize_source`](../../../crates/solix-compilation/src/phases/lexing/lexer.rs) inside the [Lexer Pipeline Stage](../compilation/pipeline/lexer.md), the scanner strips optional UTF-8 Byte Order Marks, skips ASCII whitespace and comments, recognizes identifiers, `58` reserved keywords, numeric, character, and string literals, operators, and delimiters, and tags every token with a zero-copy byte [`Span`](../compilation/inputs/spans_and_tokens.md).

Solix separates lexical scanning from literal value decoding intentionally so tokenization remains single-pass, deterministic, and allocation-free per token. Rather than storing heap-allocated strings inside every `Token`, the lexer records only the `TokenKind` tag and byte offsets (`source_id`, `start`, `end`), deferring numeric magnitude validation, radix parsing, and string/character escape decoding to dedicated routines in [`parser.rs`](../../../crates/solix-compilation/src/phases/parser/parser.rs). This design lets batch compilation (`solix build`), static checking (`solix check`), formatting ([Formatter Tool](../toolchain/tools/formatter.md)), and [LSP Semantic Tokens](../toolchain/services/lsp/semantic_tokens.md) operate over one unified token vocabulary without duplicating grammar rules.

Once produced, the token stream enters `TokenCursor` in the [Parser Pipeline Stage](../compilation/pipeline/parser.md), where contextual identifiers (`true`, `false`, `null`, `this`, `cast`, and `as` inside `import` statements) are disambiguated by syntactic position and consecutive closing angle brackets in nested generics (`List<List<int32>>`) are split transparently from `OperatorShiftRight` (`>>`) tokens. During semantic binding and emission, decoded literal tokens become typed compile-time constants or immutable UTF-8 heap strings (`BlockTag::String`) before executing on the runtime VM.

> [!NOTE]
> The literals `true`, `false`, and `null`, the receiver keyword `this`, the explicit cast operator `cast`, and the import alias keyword `as` are **not** entries in `KEYWORDS`; [`lexer.rs`](../../../crates/solix-compilation/src/phases/lexing/lexer.rs) emits them as `TokenKind::Identifier`, and [`parser.rs`](../../../crates/solix-compilation/src/phases/parser/parser.rs) interprets them contextually.

> [!IMPORTANT]
> Lexical diagnostics cover codes `E0000` and `E0011`–`E0018` in [Lexer Errors](../compilation/diagnostics/lexer_errors.md), whereas numeric overflow (`E0150`), invalid escape sequences (`E0151`), and empty or multi-character `char` literals (`E0152`, `E0153`) are emitted during parser literal decoding in [Parser Errors](../compilation/diagnostics/parser_errors.md).

## Syntax and Lexical Grammar

Every `.slx` compilation unit is scanned from byte `0` (or byte `3` when a UTF-8 BOM `0xEF 0xBB 0xBF` is present) to EOF according to the following normative EBNF productions derived directly from `tokenize_source`, `LexerState`, and `TokenKind`:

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

Whitespace (`0x20`, `0x09`, `0x0D`, `0x0A`) and comments act solely as token delimiters and are discarded from the parser's token stream rather than emitted as `CommentSingleLine` or `CommentMultiLine` tokens. Single-line comments (`//`) consume every byte up to (but not including) `\n` or EOF. Block comments (`/* ... */`) do **not** nest: the scanner advances until the first `*/` pair, and if EOF is reached before closing `*/`, it records `E0013` (`UnterminatedBlockComment`) spanning from the opening `/*` to EOF.

Numeric scanning in `handle_number` enforces strict radix, underscore, and dot disambiguation rules in a single pass. Hexadecimal (`0x` or `0X`) and binary (`0b` or `0B`) literals require at least one radix digit and forbid leading, trailing, or consecutive underscores (`_`), emitting `E0014` (`MalformedHexLiteral`) or `E0015` (`MalformedBinaryLiteral`) when violated; octals (`0o`) are not a supported literal prefix, and multi-digit decimal integers starting with `0` (such as `07` or `0_5`) trigger `E0016` (`LeadingZeroIntegerLiteral`). Decimal literals permit underscores strictly between digits (`1_000_000`), reject leading, trailing, or consecutive underscores and incomplete exponents (`E0017` `MalformedNumericLiteral`), and accept an optional `L`/`l` suffix on integers or `f`/`F` suffix on floats and exponents. When a `.` follows decimal digits, `handle_number` treats it as part of a floating-point token (`1.0`, `1.`, `1.f`, `1.e5`) unless it is immediately followed by `..` or an alphabetic/underscore member name (excluding standalone `f`/`F` or `e`/`E` exponent starts), ensuring `42.to_string()` leaves `.` as `PunctuationDot` for member access.

String (`"..."`) and character (`'...'`) literals are strictly single-line tokens: encountering unescaped `\n`, `\r`, or EOF before the closing delimiter terminates scanning immediately and emits `E0011` (`UnterminatedStringLiteral`) or `E0012` (`UnterminatedCharacterLiteral`). Within the lexer, encountering any backslash skips the following byte so `\"` or `\'` does not prematurely close the literal, while actual escape decoding runs in `parse_string_literal` and `parse_char_literal`. Any byte that cannot start a valid identifier, literal, comment, operator, or punctuation token emits `TokenKind::Unknown` alongside `E0000` (`UnknownToken`), allowing the lexer to accumulate all lexical errors across the buffer before aborting compilation.

Maximal-munch punctuation scanning distinguishes multi-character tokens deterministically while preserving compatibility with downstream type syntax. Adjacent `[` and `]` with no intervening whitespace collapse into `TokenKind::PunctuationArrayBrackets` (`[]`), which serves both array type declarations (`int32[]`) and empty array literals (`[]`) or zero-capture lambdas (`[]() => ...`). Three consecutive dots emit `PunctuationEllipsis` (`...`), `::` emits `PunctuationDoubleColon`, `=>` emits `OperatorFatArrow`, and `>>` emits `OperatorShiftRight`. Because `List<List<int32>>` produces `OperatorShiftRight` at the lexical layer, `TokenCursor` in `parser.rs` tracks `pending_greater_thans` whenever `match_token(TokenKind::OperatorGreaterThan)` encounters `>>`, splitting it into two logical `>` closers without requiring whitespace in source code.

## Contextual Rules, Modifiers, and Type Semantics

Identifiers are strictly case-sensitive and restricted to ASCII letters, ASCII digits, and `_`, beginning with `[A-Za-z_]`. After scanning a maximal identifier slice, `lookup_keyword` queries the immutable `KEYWORDS` `HashMap<&'static str, TokenKind>` containing exactly `58` entries: `14` primitive type keywords (`void`, `bool`, `int8`, `int16`, `int32`, `int64`, `uint8`, `uint16`, `uint32`, `uint64`, `float32`, `float64`, `char`, `tuple`) and `44` language keywords covering declarations (`package`, `import`, `extern`, `alias`, `class`, `interface`, `enum`, `const`, `operator`, `extends`, `implements`), all `14` modifiers (`public`, `private`, `protected`, `internal`, `static`, `inline`, `native`, `virtual`, `override`, `abstract`, `final`, `weak`, `const`, `extern`), control flow (`if`, `else`, `for`, `while`, `do`, `switch`, `case`, `default`, `break`, `continue`, `return`, `try`, `catch`, `finally`, `throw`, `assert`, `exit`), and expression keywords (`new`, `super`, `instanceof`, `sizeof`). Because lookup is exact and lowercase-only, identifiers such as `IF`, `Class`, or `Int32` remain user `TokenKind::Identifier` tokens.

Several high-frequency Solix words remain contextual `TokenKind::Identifier` tokens rather than reserved `KEYWORDS` entries so existing APIs and variable names stay unencumbered. Inside expression primary parsing (`parse_primary`), exact identifier lexemes `"true"` and `"false"` yield `LiteralValue::Bool`, `"null"` yields `LiteralValue::Null`, and `"cast"` followed immediately by `(` parses an explicit `Expression::Cast`. Inside method and expression binding (`pass3_type_checking.rs`), `"this"` resolves to the enclosing instance receiver (failing with `E0260` inside `static` methods or free functions). Inside `import` directives, `"as"` introduces a module alias without preventing parameters or fields from being named `as` elsewhere in user programs.

All `14` modifier keywords appear directly in `KEYWORDS` and are consumed in any order by `parse_modifiers()` immediately preceding top-level or class-member declarations; `string` is intentionally **not** a keyword in `KEYWORDS`, resolving instead via `TypeAnnotation::Named` to `std.string` in [`type_resolver.rs`](../../../crates/solix-compilation/src/phases/binder/type_resolver.rs). Similarly, numeric literals carry no signedness or bit-width keyword inside the token itself other than optional `L`/`l` or `f`/`F` suffixes: `parse_numeric_literal` strips `_` separators, parses floating-point tokens (containing `.`, `e`/`E`, or trailing `f`/`F`) into `LiteralValue::Float(f64)`, parses `0x`/`0b` tokens (stripping `l`/`L`) as unsigned 64-bit `LiteralValue::UInt(u64)`, and parses decimal integers (stripping `l`/`L`) as `LiteralValue::Int(i64)` or `LiteralValue::UInt(u64)` if above `i64::MAX`, recording `E0150` (`IntegerLiteralOverflow`) whenever a value exceeds `u64::MAX`.

During Pass 3 type evaluation, uncontextualized literals take canonical default types: `LiteralValue::Int` selects `int32` when within `i32::MIN..=i32::MAX` and `int64` otherwise; `LiteralValue::UInt` selects `uint32` when at most `u32::MAX` and `uint64` otherwise; `LiteralValue::Float` defaults to `float64`; `LiteralValue::Char` has type `char`; `LiteralValue::String` has type `std.string`; `LiteralValue::Bool` has type `bool`; and `LiteralValue::Null` has `Type::Null`. When a literal (or unary-negated numeric literal) initializes a typed declaration, matches a parameter/return type, or pairs with a typed numeric sibling in a binary expression (evaluated left-to-right), `is_literal_compatible_with_type` contextually narrows it without an explicit `cast` provided the constant fits within the target scalar range (for example `uint8 mask = 0xFF;` or `float32 ratio = 0.5f;`). Escape sequences inside `'...'` and `"..."` must decode cleanly through `decode_escape_sequence` (`\n`, `\t`, `\r`, `\\`, `\'`, `\"`, `\0`, `\xHH`, and `\u{H..HHHHHH}` with `1..=6` hex digits forming a valid Unicode scalar value, otherwise `E0151`); character literals must contain zero extra characters after decoding their single scalar (`E0152` if empty `''`, `E0153` if more than one character `'ab'`).

## Ownership, Lowering, and Runtime Behavior

Because every `Token` stores only `kind: TokenKind` and `span: Span` (`source_id: u16`, `start: u32`, `end: u32`), the entire lexical phase executes inside `#![forbid(unsafe_code)]` with zero per-token string allocations and zero heap-retained AST text copies. The `u16` `source_id` index establishes a hard compilation ceiling of `65,536` source files per `CompilationContext`, enforced proactively in `lex_context` (`E0018`) and `parse_context` (`E0159`). When downstream phases such as symbol discovery, type checking, or `miette` diagnostic rendering need human-readable text, they slice the immutable source buffer `&source_text[span.start..span.end]` directly in `O(1)` time.

During bytecode emission ([Bytecode Emitter](../compilation/pipeline/emitter/bytecode_emitter.md)), decoded literal tokens lower directly into constant-pool entries or immediate instruction operands without runtime parsing overhead. Scalar numeric, boolean, and character literals occupy immediate 64-bit `Value` registers (`I32`, `I64`, `U64`, `F64`, `Bool`, `Char`) as specified in the [Runtime Value Model](../runtime/execution/value_model.md) and carry zero ARC retain or release instructions. String literals lower into constant UTF-8 byte slices materialized on `VirtualHeap` under `BlockTag::String`; as documented in `Type::is_gc_managed_reference_type()`, string buffers are managed by the string allocator without tracing outgoing reference-field offsets, keeping literal string initialization immune to cycle-collector overhead and stack-unwinding leaks.

## Verified Examples and Anti-Patterns

The following valid Solix program demonstrates UTF-8 comments, hexadecimal and binary literals with underscore separators and `L` suffixes, floating-point exponents with `f` suffixes, string and character escape sequences (`\n`, `\x41`, `\u{2605}`), contextual identifiers (`true`, `false`, `null`, `cast`), and nested generic `>>` closing brackets:

```solix
package app.lexical_demo;

public class Box<ItemType> {
    public ItemType stored_value;

    public Box(ItemType initial_value) {
        this.stored_value = initial_value;
    }
}

public class Main {
    /*
     * Demonstrates valid numeric radices, escapes, contextual keywords,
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

Every construct in `Main::main` scans cleanly into `Token` spans before `parse_numeric_literal` and `parse_char_literal`/`parse_string_literal` validate constant magnitudes and escape sequences. Note that `Box<Box<int32>>` requires no space between the two closing `>` characters because `TokenCursor` splits `OperatorShiftRight` automatically, while `cast(hex_mask & 0x00FF, int32)` exercises contextual `cast` parsing paired with `TokenKind::Identifier`.

```solix
// Anti-Pattern: each line triggers a verified lexical or parser-literal diagnostic
package app.lexical_errors;

public class Main {
    public static int32 main() {
        // E0016 (LeadingZeroIntegerLiteral): decimal integers cannot start with 0
        // int32 bad_octal = 0755;

        // E0014 (MalformedHexLiteral) and E0015 (MalformedBinaryLiteral): missing radix digits or trailing '_'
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

        // E0150 (IntegerLiteralOverflow): exceeds u64::MAX
        // uint64 huge_val = 99999999999999999999999999;

        // E0000 (UnknownToken): unrecognized '@' byte
        // int32 invalid_sym = @;
        return 0;
    }
}
```

The commented lines above separate scanner-phase diagnostics (`E0000`, `E0011`–`E0017`), which abort lexing before parsing begins, from parser-phase literal decoding diagnostics (`E0150`–`E0153`), which trigger after a `Number`, `String`, or `Char` token has already been formed.

---

## References

### Uses / Redirects To
- [Primitives Index](primitives/README.md) — Documents all `16` primitive types (`int8`..`uint64`, `float32`, `float64`, `bool`, `char`, `string`, `tuple`, `void`, `array`) mapped from lexical tokens and literals.
- [Lexer Pipeline Stage](../compilation/pipeline/lexer.md) — Details `lex_context` and `tokenize_source` execution inside the compilation pipeline.
- [Spans & Tokens](../compilation/inputs/spans_and_tokens.md) — Defines the zero-copy `Span` structure and source-file coordinate mapping.
- [Lexer Errors](../compilation/diagnostics/lexer_errors.md) — Catalogs diagnostics `E0000` and `E0011`–`E0018` emitted during lexical scanning.
- [Parser Pipeline Stage](../compilation/pipeline/parser.md) — Explains `TokenCursor` lookahead, `>>` generic bracket splitting, and literal decoding (`E0150`–`E0153`).
- [Parser Errors](../compilation/diagnostics/parser_errors.md) — Catalogs parser literal and syntax diagnostics `E0101`–`E0200`.
- [Runtime Value Model](../runtime/execution/value_model.md) — Specifies how scalar and string literal constants materialize in 64-bit VM `Value` slots.
- [Formatter Tool](../toolchain/tools/formatter.md) — Describes canonical formatting of Solix comments, whitespace, and tokens.

### Used By / Referenced From
- [Language Specs Index](README.md) — Lists this specification as the foundational lexical entry point of the language tier.
- [Static Type System](types.md) — Builds type-annotation syntax and literal typing rules atop these terminal tokens.
- [Literal Expression](expressions/literal.md) — Defines expression-level typing and constant lowering for numeric, `char`, `string`, `bool`, and `null` tokens.
- [Declarations Index](statements/declarations/README.md) — Relies on identifier, keyword, and modifier token classifications for all declaration grammars.
- [Lexer Pipeline Stage](../compilation/pipeline/lexer.md) — Implements the compiler scanner conforming to this lexical grammar.
- [LSP Semantic Tokens](../toolchain/services/lsp/semantic_tokens.md) — Maps `TokenKind` classifications into editor syntax-highlighting categories.
