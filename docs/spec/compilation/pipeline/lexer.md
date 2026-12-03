# Lexical Analysis Phase (`LexerPhase`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/lexing/` |
| **Last Verified** | `2026-12-03` |

## Summary
Scans normalized UTF-8 buffers into `Vec<Token>` + spans, handling hex/binary/octal/float numbers, escapes, comments, and reporting `E0000` / `E0011`–`E0018` diagnostics cleanly.

## Phase Contract
* Scans normalized UTF-8 buffers into `Vec<Token>` + spans, handling hex/binary/octal/float numbers, escapes, comments, and reporting `E0000` / `E0011`–`E0018` diagnostics cleanly.

---

## References

### Uses / Redirects To
- [Pipeline Index](README.md) — Parent compiler pipeline.
- [Spans & Tokens](../inputs/spans_and_tokens.md) — Token & Span representation.
- [Language Lexical Spec](../../language/lexical.md) — Token grammar rules.
- [Lexer Errors](../diagnostics/lexer_errors.md) — `E0000`–`E0018` diagnostics.

### Used By / Referenced From
- [Pipeline Index](README.md) — Phase 2.
- [Parser Phase](parser.md) — Consumes token stream.
- [LSP Semantic Tokens](../../toolchain/services/lsp/semantic_tokens.md) — Maps tokens to IDE highlights.
