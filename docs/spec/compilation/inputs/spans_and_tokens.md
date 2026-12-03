# Source Spans & Lexical Token Streams

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/span.rs`](../../../../crates/solix-common/src/span.rs), [`crates/solix-common/src/tokens.rs`](../../../../crates/solix-common/src/tokens.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`Span` and `Token` are the foundational lexical coordinate types defined in `solix-common` and shared across every stage of the compiler, from lexical analysis and parsing through semantic binding, bytecode source-map emission, and LSP diagnostics. Both types are `Copy`, `Eq`, and compiled under `#![forbid(unsafe_code)]`, allowing AST nodes and diagnostic payloads to carry exact file-and-byte origin metadata without heap-allocated path strings.

Each `Span` stores a `u16` file identifier (`id`) paired with half-open `[start, end)` `u32` UTF-8 byte offsets from the beginning of that file. The lexer pairs each `Span` with a `TokenKind` discriminant inside `Token { kind, span }`, and `CompilationContext::get_lexeme` recovers the exact source slice on demand using `span.id`, `span.start`, and `span.end`, as explained in [Source File Mapping & Diagnostics Origin](source_mapping.md).

> [!NOTE]
> `Span::length` uses saturating subtraction (`self.end.saturating_sub(self.start)`), and `Span::is_empty` returns `self.start >= self.end`, ensuring inverted or zero-width synthetic spans never underflow or panic during diagnostic formatting.

Reserving keywords is handled deterministically through a single immutable `LazyLock<HashMap<&'static str, TokenKind>>` lookup table (`KEYWORDS`) containing 58 entries: 14 primitive type keywords and 44 language control-flow and declaration keywords. Identifiers matched by the lexer are tested with `lookup_keyword` so case-sensitive reserved words promote directly to their dedicated `TokenKind` variants while all other identifiers remain `TokenKind::Identifier`.

## Exact `Span` Struct Contract and Operations

In `crates/solix-common/src/span.rs`, `Span` is a 12-byte (packed-layout 8-byte payload) `Copy` struct deriving `Debug`, `Clone`, `Copy`, `PartialEq`, `Eq`, `PartialOrd`, `Ord`, `Hash`, `Default`, `Serialize`, and `Deserialize`:

```rust
pub struct Span {
    pub id: u16,
    pub start: u32,
    pub end: u32,
}
```

The `id` field indexes the originating source file in `CompilationContext::source_names` and `CompilationContext::sources`. `start` is the inclusive byte offset from byte `0` of that file, and `end` is the exclusive byte offset. `Span::new(id, start, end)` is a `const fn` constructor, while `Span::length(&self)` and `Span::is_empty(&self)` are `const fn` queries computing `end.saturating_sub(start)` and `start >= end`, respectively.

When the parser merges sub-expressions or declaration headers into a compound AST node span, `Span::combine(self, other)` constructs a new `Span` preserving `self.id`, taking the minimum of `self.start` and `other.start`, and taking the maximum of `self.end` and `other.end`. For rich terminal and IDE diagnostic rendering, `Span::to_source_span(&self)` (and `impl From<Span> for miette::SourceSpan`) converts the range into a `miette::SourceSpan` starting at `self.start as usize` with byte length `self.length() as usize`. `Span` implements `Display` as `"{id}:{start}-{end}"`.

## `Token` and `TokenKind` Taxonomy

In `crates/solix-common/src/tokens.rs`, `Token` pairs a `TokenKind` with its origin `Span`:

```rust
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}
```

`Token` derives `Debug`, `Clone`, `Copy`, `PartialEq`, `Eq`, and `Default`, and exposes `const fn new(kind, span)`. `TokenKind` derives `Debug`, `Clone`, `Copy`, `PartialEq`, `Eq`, `Hash`, `Default` (defaulting to `TokenKind::Eof`), `Serialize`, and `Deserialize`.

`TokenKind` partitions every terminal symbol in the Solix grammar into six categories. Special and unknown sentinels cover `Eof` and `Unknown`. Literals and identifiers cover `Identifier`, `Number`, `String`, and `Char`. The 14 primitive type keywords cover `void`, `bool`, `int8`, `int16`, `int32`, `int64`, `uint8`, `uint16`, `uint32`, `uint64`, `float32`, `float64`, `char`, and `tuple`. The 44 language keywords cover control flow (`if`, `else`, `for`, `while`, `do`, `return`, `break`, `continue`, `switch`, `case`, `default`), exception handling (`try`, `catch`, `finally`, `throw`), declarations and modifiers (`const`, `class`, `enum`, `final`, `static`, `inline`, `alias`, `import`, `public`, `native`, `protected`, `private`, `internal`, `package`, `operator`, `extends`, `virtual`, `override`, `weak`, `abstract`, `interface`, `implements`, `extern`), and built-in expressions or statements (`new`, `super`, `instanceof`, `sizeof`, `assert`, `exit`). Operators cover arithmetic, compound assignment, increment/decrement, relational, logical, bitwise, shift, ternary `?`, and lambda `=>`. Punctuation covers `;`, `,`, `.`, `:`, `::`, parentheses, braces, brackets, `[]`, `&`, and `...`. Comments cover `CommentSingleLine` (`//`) and `CommentMultiLine` (`/* */`).

`TokenKind` provides `const fn` category predicates—`is_keyword`, `is_primitive`, `is_operator`, `is_punctuation`, and `is_comment`—where `is_keyword` returns `true` for both primitive types and language keywords. `as_static_str` and `Display` return the canonical textual representation for every variant (such as `"<EOF>"`, `"int32"`, `"=>"`, or `"::"`).

---

## References

### Uses / Redirects To
- [Inputs Index](README.md) — Parent category overview indexing all compiler input and context contracts.
- [Source File Mapping & Diagnostics Origin](source_mapping.md) — Explains how `Span.id` resolves to `CompilationContext::sources` and how external AST spans are remapped.
- [Pipeline Index](../pipeline/README.md) — Documents `LexerPhase` and `ParserPhase` that produce and consume `Vec<Token>`.

### Used By / Referenced From
- [Inputs Index](README.md) — Indexes this specification as the normative reference for `Span`, `Token`, and `TokenKind`.
- [Toolchain Check Command](../../toolchain/commands/check.md) — Reports diagnostics anchored by `Span` coordinates during semantic checks.
- [Toolchain Compile Command](../../toolchain/commands/compile.md) — Emits source maps derived from `Span` coordinates when `debug_symbols` is enabled.
