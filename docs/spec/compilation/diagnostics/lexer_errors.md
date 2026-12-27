# Lexer Diagnostics (`E0000`–`E0018`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/diagnostics/lexing.rs`](../../../../crates/solix-compilation/src/diagnostics/lexing.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Lexical diagnostics (`E0000` and `E0011`–`E0018`) are emitted by `LexingError` in `crates/solix-compilation/src/diagnostics/lexing.rs` during the first compiler stage (`LexerPhase`). Before the parser can construct an abstract syntax tree, the lexer scans raw UTF-8 source text into a linear stream of `Token` values, each carrying a `TokenKind` and a `Span` anchored to a `u16` source file identifier. Whenever the scanner encounters malformed character sequences, unclosed delimiters, or invalid numeric prefixes, it records a `LexingError` bound directly to the offending `Token` and `SourceSpan`.

Separating lexical validation from syntactic parsing keeps the parser grammar deterministic and prevents cascading parse failures caused by unterminated literals or unrecognized symbols. Each `LexingError` variant implements `miette::Diagnostic` with a `solix::lexer::*` code, a concise `#[label(...)]` span annotation, and an actionable `#[help(...)]` remediation message. For the unified wrapper contract and `Display` hygiene rules, see [Diagnostic Format](diagnostic_format.md); for token span representation, see [Spans & Tokens](../inputs/spans_and_tokens.md).

> [!NOTE]
> Escape-sequence validation (`E0151`), 64-bit integer overflow (`E0150`), and empty or multi-character literal checks (`E0152`–`E0153`) are deferred to [Parser Errors](parser_errors.md) so the lexer remains a fast, single-pass scanner.

## Lexical Error Model

Every `LexingError` variant stores both a `token: Token` and a `span: SourceSpan` (converted from `token.span.to_source_span()`). Because `token.span.id` preserves the originating `u16` source index, `CompilationDiagnostic::source_id()` can extract the file index directly from `LexingError::token().span.id` even before wrapping in `LocatedDiagnostic`. The only exception is `E0018` (`SourceLimitExceeded`), which uses `LexingError::source_limit_exceeded()` to construct a sentinel `TokenKind::Unknown` with `Span::default()` when the 65,536-file index capacity is exhausted.

## Error Code Catalog

### `E0000` — UnknownToken

`E0000` (`solix::lexer::unknown_token`) is emitted when the lexer encounters a character or byte sequence at the current cursor position that cannot begin any valid Solix keyword, identifier, operator, literal, or punctuation token. The compiler enforces strict lexical recognition so stray Unicode symbols, unsupported operators, or accidental control characters are caught immediately rather than silently skipped or misinterpreted by the parser. To resolve `E0000`, remove the unrecognized character or replace it with valid Solix syntax.

### `E0011` — UnterminatedStringLiteral

`E0011` (`solix::lexer::unterminated_string`) is emitted when an opening double quote `"` begins a string literal that reaches the end of the line or end of the file without a matching unescaped closing `"`. Standard Solix string literals are single-line constructs, so an unclosed quote would otherwise consume subsequent statements and corrupt the remainder of the token stream. To resolve `E0011`, add a closing `"` on the same line (or escape an embedded quote with `\"`).

### `E0012` — UnterminatedCharacterLiteral

`E0012` (`solix::lexer::unterminated_char`) is emitted when an opening single quote `'` begins a character literal that reaches the end of the line or end of the file without a matching closing `'`. Because character literals represent single scalar values bounded by single quotes, an unclosed `'` cannot be tokenized as a valid literal. To resolve `E0012`, add a closing `'` before the end of the line, or use double quotes `"` if you intended a string literal.

### `E0013` — UnterminatedBlockComment

`E0013` (`solix::lexer::unterminated_comment`) is emitted when a `/*` block comment opener reaches the end of the source file without a matching `*/` terminator. The span highlights the opening `/*` sequence where the comment began so developers can locate the unclosed region immediately. To resolve `E0013`, add a closing `*/` before the end of the file.

### `E0014` — MalformedHexLiteral

`E0014` (`solix::lexer::malformed_hex`) is emitted when a `0x` (or `0X`) hexadecimal prefix is not followed by at least one valid hexadecimal digit (`0`–`9`, `a`–`f`, `A`–`F`). Requiring explicit digits after the base prefix prevents ambiguous tokens such as bare `0x` from being misparsed as a zero followed by an identifier. To resolve `E0014`, supply one or more hexadecimal digits immediately after `0x`.

### `E0015` — MalformedBinaryLiteral

`E0015` (`solix::lexer::malformed_binary`) is emitted when a `0b` (or `0B`) binary prefix is not followed by at least one binary digit (`0` or `1`). Enforcing at least one valid bit digit after the prefix ensures binary literals are unambiguous during scanning. To resolve `E0015`, supply one or more `0` or `1` digits immediately after `0b`.

### `E0016` — LeadingZeroIntegerLiteral

`E0016` (`solix::lexer::leading_zero_integer`) is emitted when a decimal integer literal begins with `0` followed by additional decimal digits (such as `0755` or `007`). Solix prohibits C-style octal literals because leading zeros frequently mislead developers into expecting base-10 values when octal was parsed. To resolve `E0016`, remove the leading zero for a decimal literal, or use `0x` for hexadecimal or `0b` for binary.

### `E0017` — MalformedNumericLiteral

`E0017` (`solix::lexer::malformed_number`) is emitted when a numeric literal violates digit-separator or scientific-exponent syntax, such as containing leading, trailing, or consecutive underscores (`_`), or an exponent marker (`e` / `E`) without at least one following digit. Restricting underscores to separating valid digits and requiring complete exponents guarantees unambiguous numeric parsing. To resolve `E0017`, place underscores only between digits and ensure any scientific exponent includes at least one digit.

### `E0018` — SourceLimitExceeded

`E0018` (`solix::lexer::source_limit_exceeded`) is emitted when a compilation unit registers more than 65,536 source files. Because `Span` stores the originating source file index in a compact `u16` field to keep token and AST memory overhead small, exceeding `65,536` sources overflows the representable index space. To resolve `E0018`, consolidate source files or split the project into separately compiled library packages.

---

## References

### Uses / Redirects To
- [Diagnostics Index](README.md) — Lists all compiler diagnostic categories and code ranges.
- [Diagnostic Format](diagnostic_format.md) — Specifies `CompilationDiagnostic::Lex`, `SourceSpan` mapping, and `Display` hygiene rules.
- [Spans & Tokens](../inputs/spans_and_tokens.md) — Defines the `Token` and `u16`-indexed `Span` structures referenced by `LexingError`.
- [Parser Errors](parser_errors.md) — Documents deferred literal diagnostics (`E0150`–`E0153`) and `SourceLimitExceeded` (`E0159`) handled during parsing.

### Used By / Referenced From
- [Diagnostics Index](README.md) — Indexes `E0000` and `E0011`–`E0018` under the lexer subsystem.
- [LSP Diagnostics](../../toolchain/services/lsp/diagnostics_and_actions.md) — Maps `E0000`–`E0018` codes to IDE diagnostic entries and documentation links.
