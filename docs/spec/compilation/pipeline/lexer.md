# Lexical Analysis Phase (`LexerPhase`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/lexing/lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), [`crates/solix-compilation/src/phases/standard.rs`](../../../../crates/solix-compilation/src/phases/standard.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`LexerPhase` transforms UTF-8 source strings registered in `CompilationContext::sources` into flat `Vec<Token>` streams stored in `CompilationContext::tokens`. Each `Token` pairs a `TokenKind` tag with a compact `Span` encoding `(source_id, start, end)` byte offsets, enabling zero-copy lexeme slicing throughout parsing, semantic analysis, and diagnostic rendering.

To balance throughput with strict reproducibility, `LexerPhase` skips files whose `context.ast[source_index]` is already populated (for example, external dependencies deserialized from `SLXAST01`) and engages `rayon` data parallelism only when four or more pending source files require tokenization. Regardless of thread scheduling order, results are sorted by `source_index` before mutating `context.tokens` or emitting diagnostics, guaranteeing bit-for-bit identical token streams and error ordering across sequential and parallel runs.

> [!NOTE]
> The exact `Token` and `Span` bit layouts are specified in [Spans & Tokens](../inputs/spans_and_tokens.md), and the formal lexical grammar for keywords, operators, and literals is specified in [Language Lexical Spec](../../language/lexical.md).

## Parallel Execution and Rayon Determinism

When `LexerPhase::run` executes in [`standard.rs`](../../../../crates/solix-compilation/src/phases/standard.rs), it first injects the embedded built-in compiler prelude (`BUILTIN_PRELUDE_NAME` / `BUILTIN_PRELUDE_SOURCE` from `prelude.slx`, providing `solix.core.Exception`, `RuntimeException`, and VM runtime exceptions) whenever no registered or external source already defines `class Exception`. It then ensures `context.tokens` has length at least `context.sources.len()` and builds `pending_indices` by scanning `0..sources_count`. At this stage it enforces the 16-bit `source_id` ceiling (`u16::try_from(source_index)`), returning `LexingError::source_limit_exceeded()` (`E0018`) immediately if more than `65,536` sources are registered. Any source whose `context.ast[source_index]` is already `Some(...)` is omitted from `pending_indices`, avoiding redundant tokenization of pre-deserialized external package headers.

If `pending_indices.len() < PARALLEL_FRONTEND_THRESHOLD` (where `PARALLEL_FRONTEND_THRESHOLD` is `4`), `LexerPhase` iterates sequentially over `pending_indices` and calls `lex_source(source_id, &context.sources[source_index])`. When four or more pending files are present, it dispatches `pending_indices.par_iter()` via `rayon`, running `lex_source` independently on each thread-safe `&str` slice and tagging each outcome with its `source_index`. Before committing any state, the collected `Vec<(usize, Result<Vec<Token>, Vec<LexingError>>)>` is sorted via `results.sort_by_key(|(source_index, _)| *source_index)`. Each `Ok(tokens)` is then written to `context.tokens[source_index]` and each `Err(errors)` is converted into `CompilationDiagnostic` entries tagged with `with_source_id(source_id)` in ascending `source_index` order.

> [!IMPORTANT]
> Sorting `rayon` worker outcomes by `source_index` before writing `context.tokens` or pushing into `accumulated_diagnostics` is a mandatory determinism invariant: parallel builds must produce the exact same diagnostic sequence as single-threaded builds.

## Stateful Scanning and Tokenization Mechanics

Single-buffer tokenization is implemented by `tokenize_source(source_id, source)` and the internal `LexerState` cursor in [`lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs). `LexerState` pre-allocates `tokens` with capacity `source.len() / 8 + 16` and begins by stripping an optional UTF-8 Byte Order Mark (`0xEF, 0xBB, 0xBF`) by advancing `cursor` to byte offset `3`.

In its main loop, `LexerState` skips ASCII whitespace (`' '`, `'\t'`, `'\r'`, `'\n'`), sets `start_cursor = cursor`, advances one byte, and dispatches by character class. Identifiers and keywords (`[A-Za-z_][A-Za-z0-9_]*`) are scanned greedily and classified via `lookup_keyword(identifier_lexeme)`. Punctuation and multi-character operators use single-byte and two-byte lookahead (`match_byte`, `peek`, `peek_next`), including `[]` as `TokenKind::PunctuationArrayBrackets`, `...` as `TokenKind::PunctuationEllipsis`, `::` as `TokenKind::PunctuationDoubleColon`, `=>` as `TokenKind::OperatorFatArrow`, and compound assignment/shift operators (`<<`, `>>`, `+=`, `-=`, `*=`, `/=`, `%=`, `++`, `--`, `&&`, `||`, `==`, `!=`, `<=`, `>=`).

Comments are consumed without emitting tokens into the stream: `//` consumes until `'\n'` or EOF, while `/* ... */` consumes until the closing `*/` pair. If `/*` reaches EOF without a closing `*/`, `LexerState` records `LexingError::unterminated_comment` (`E0013`) spanning the unclosed comment. After the main loop finishes, `tokenize_source` appends a zero-width `TokenKind::Eof` token at `cursor`.

## Literal Rules and Lexical Diagnostics

Numeric, string, and character literals perform structural validation during scanning while deferring value-range overflow and escape-sequence semantic checks to [`ParserPhase`](parser.md):

* **Numeric Literals (`handle_number`):** Hexadecimal (`0x`/`0X`) and binary (`0b`/`0B`) literals scan digits and `_` separators via `consume_digits_with_underscores`, rejecting missing digits or leading, consecutive, or trailing underscores with `E0014` (`MalformedHexLiteral`) or `E0015` (`MalformedBinaryLiteral`). Decimal literals accept integer, fractional (`.`), and scientific exponent (`e`/`E` with optional `+`/`-`) forms plus optional `L`/`l` or `f`/`F` suffixes. A leading `0` followed immediately by another digit or underscore (such as `0123`) is flagged as `E0016` (`LeadingZeroIntegerLiteral`), while malformed underscores or incomplete exponents emit `E0017` (`MalformedNumericLiteral`). Notably, `1..2` or `1.method()` does not consume `.` as a decimal point because `handle_number` checks `peek_next()` to distinguish range/member access from `1.f` or `1.e+2`.
* **String and Character Literals:** Both `"..."` and `'...'` support backslash escapes (`\`) and reject unescaped `\n` or `\r` line breaks, emitting `E0011` (`UnterminatedStringLiteral`) or `E0012` (`UnterminatedCharacterLiteral`) when unclosed.
* **Unrecognized Bytes & Source Limits:** Any byte not matched by identifier, literal, comment, or operator rules emits a `TokenKind::Unknown` token and records `E0000` (`UnknownToken`), allowing the lexer to continue scanning the rest of the file for additional errors. Exceeding `65,536` source files (`u16::MAX + 1`) aborts with `E0018` (`SourceLimitExceeded`).

| Code | `LexingError` Variant | Trigger Condition |
| :--- | :--- | :--- |
| `E0000` | `UnknownToken` | Unrecognized byte outside valid token classes |
| `E0011` | `UnterminatedStringLiteral` | String literal hits newline or EOF before closing `"` |
| `E0012` | `UnterminatedCharacterLiteral` | Character literal hits newline or EOF before closing `'` |
| `E0013` | `UnterminatedBlockComment` | Block comment `/*` reaches EOF without closing `*/` |
| `E0014` | `MalformedHexLiteral` | `0x`/`0X` literal lacks hex digits or has invalid `_` placement |
| `E0015` | `MalformedBinaryLiteral` | `0b`/`0B` literal lacks binary digits or has invalid `_` placement |
| `E0016` | `LeadingZeroIntegerLiteral` | Decimal integer starts with `0` followed by digits or `_` |
| `E0017` | `MalformedNumericLiteral` | Decimal/float literal has invalid `_` placement or incomplete exponent |
| `E0018` | `SourceLimitExceeded` | More than `65,536` sources registered in `CompilationContext` |

> [!WARNING]
> `lex_context` and `LexerPhase` continue scanning after encountering `E0000` or malformed literals within a file, accumulating all lexical diagnostics before returning `Err`. Full diagnostic formatting and recovery hints are documented in [Lexer Errors](../diagnostics/lexer_errors.md).

---

## References

### Uses / Redirects To
- [Pipeline Index](README.md) — Lists `LexerPhase` ordering across all compilation profiles.
- [Spans & Tokens](../inputs/spans_and_tokens.md) — Defines `Token`, `TokenKind`, and `Span` bit-packed coordinate structures.
- [Language Lexical Spec](../../language/lexical.md) — Specifies the normative lexical grammar for Solix identifiers, keywords, and literals.
- [Attribute Annotations](../../language/attributes/README.md) — Consumes `TokenKind::PunctuationAt` (`"@"`) for declarative `@Attr(...)` annotations.
- [Lexer Errors](../diagnostics/lexer_errors.md) — Documents diagnostic messages and resolution guidance for `E0000`–`E0018`.

### Used By / Referenced From
- [Pipeline Index](README.md) — Lists `LexerPhase` as the token producer for all downstream compiler profiles.
- [Parser Phase](parser.md) — Consumes `context.tokens[source_id]` produced by `LexerPhase`.
- [LSP Semantic Tokens](../../toolchain/services/lsp/editing_and_highlighting.md) — Maps `Token` streams and `Span` offsets to IDE syntax highlighting.
