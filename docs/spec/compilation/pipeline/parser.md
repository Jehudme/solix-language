# Syntax Parsing & Recovery Phase (`ParserPhase`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/parser/parser.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Parses `ProgramAst` via recursive descent + Pratt operator precedence, validates per-declaration modifiers, enforces top-level `package`/`import`/`class` ordering, and supports `parse_context_resilient` for multi-error LSP recovery (`E0101`–`E0200`).

## Phase Contract
* Parses `ProgramAst` via recursive descent + Pratt operator precedence, validates per-declaration modifiers, enforces top-level `package`/`import`/`class` ordering, and supports `parse_context_resilient` for multi-error LSP recovery (`E0101`–`E0200`).

---

## References

### Uses / Redirects To
- [Pipeline Index](README.md) — Parent compiler pipeline.
- [Lexer Phase](lexer.md) — Token producer.
- [AST Visitor](ast_visitor.md) — Traverses produced AST.
- [Statements Index](../../language/statements/README.md) — Statement AST forms.
- [Expressions Index](../../language/expressions/README.md) — Expression AST forms.
- [Parser Errors](../diagnostics/parser_errors.md) — `E0101`–`E0200` diagnostics.

### Used By / Referenced From
- [Pipeline Index](README.md) — Phase 3.
- [Binder Index](binder/README.md) — Semantic consumer.
