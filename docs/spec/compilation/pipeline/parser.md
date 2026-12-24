# Syntax Parsing & Recovery Phase (`ParserPhase`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/standard.rs`](../../../../crates/solix-compilation/src/phases/standard.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`ParserPhase` consumes the `Token` streams produced by [`LexerPhase`](lexer.md) and constructs a `ProgramAst` for each pending source file in `CompilationContext::ast`. Implemented as a hand-written recursive-descent parser paired with precedence climbing for expressions, it validates top-level module ordering (`package`, `import`, `alias`, and declarations), enforces per-declaration modifier rules, splits nested generic `>>` tokens transparently, and guards against stack exhaustion with a bounded expression nesting depth (`MAXIMUM_EXPRESSION_DEPTH = 32`).

To serve both strict batch builds and interactive IDE workflows from a single grammar implementation, `parser.rs` exposes strict entrypoints (`parse_source`, `parse_context`) alongside resilient entrypoints (`parse_source_resilient`, `parse_context_resilient`). In strict mode, any file with syntax errors clears `context.ast[source_index]` to `None` and returns `Err(errors)`. In resilient mode, `parse_context_resilient` always populates `context.ast[source_index] = Some(ast)` alongside accumulated `ParsingError` diagnostics, allowing the language server to provide completions, hover info, and go-to-definition even while the user is mid-edit.

> [!NOTE]
> The AST node definitions and statement/expression forms produced by `ParserPhase` are specified in [Statements Index](../../language/statements/README.md) and [Expressions Index](../../language/expressions/README.md), while AST traversal traits are documented in [AST Visitor](ast_visitor.md).

## Parallel Execution, Determinism, and `extern import` Hook

`ParserPhase::run` in [`standard.rs`](../../../../crates/solix-compilation/src/phases/standard.rs) mirrors `LexerPhase` for deterministic parallel execution. It resizes `context.ast` to `context.sources.len()`, verifies each `source_index` fits in `u16` (emitting `ParsingError::SourceLimitExceeded`, `E0159`, otherwise), and collects `pending_indices` for slots where `context.ast[source_index]` is `None`. When `pending_indices.len() >= PARALLEL_FRONTEND_THRESHOLD` (`4`), `ParserPhase` parses pending files in parallel via `rayon::par_iter()`, sorts the resulting `(source_index, Result<ProgramAst, Vec<ParsingError>>)` pairs by `source_index`, and writes `context.ast[source_index]` and `accumulated_diagnostics` in ascending `source_index` order.

After all pending user files are parsed, `ParserPhase::run` iterates over `context.ast` with an index cursor (`while ast_cursor < context.ast.len()`) to discover `extern import` statements. For each newly encountered external package root name (tracked in `resolved_packages`), it calls `resolve_extern_import` in [`DependencyResolutionPhase`](dependency_resolution.md), which resolves the package via `ModuleSolver`, updates `visible_packages`, and mounts its external AST into `context.ast`.

## Recursive-Descent Structure, Lookahead, and Expression Parsing

`TokenCursor` wraps `&[Token]` with checked lookahead (`peek`, `peek_next`, `peek_nth`) and tracks `pending_greater_thans: usize` so closing nested generic type arguments such as `List<List<int32>>` can consume `TokenKind::OperatorShiftRight` (`>>`) as two separate `OperatorGreaterThan` tokens without complicating the lexer.

`ParserState::parse_program` drives top-level parsing in a loop until `TokenKind::Eof`, enforcing structural invariants across the file:

* **Module Header Ordering:** A `package` statement may appear at most once (`DuplicatePackageStatement`) and must precede imports and declarations (`PackageStatementNotFirst`). Any `import` or `extern import` appearing after a declaration records `ImportAfterDeclaration` while still appending the statement to `program.imports` for downstream recovery.
* **Modifier and Top-Level Validation:** `parse_top_level_element` parses leading modifiers (`public`, `private`, `protected`, `internal`, `static`, `const`, `virtual`, `override`, `abstract`, `final`, `inline`, `extern`, `weak`, `native`). Only a lone `extern` modifier is permitted before `import` (`extern import`); any other modifier on `package`, `import`, or `alias` emits `ModifierOnModuleStatement`. Stray closing delimiters or clause keywords (`catch`, `finally`, `case`, `default`, `}`, `)`, `]`) emit `InvalidTopLevelToken`, and constructor syntax outside a class emits `ConstructorOutsideClass`.
* **Expression Precedence & Depth Guard:** `parse_expression` enforces `MAXIMUM_EXPRESSION_DEPTH = 32` via `expression_nesting_depth`, emitting `ExpressionNestingDepthExceeded` (`E0148`) if exceeded. Assignment operators (`=`, `+=`, `-=`, `*=`, `/=`, `%=`) are right-associative and validate l-value targets (`InvalidAssignmentTarget`), delegating downward through ternary (`?:`), binary precedence climbing, unary (`parse_unary`), postfix (`parse_postfix`), and primary expressions (`parse_primary`).

## Resilient LSP Recovery (`parse_context_resilient`) and Error Synchronization

Interactive editing frequently produces incomplete statements, missing semicolons, or unclosed braces. `parse_source_resilient` executes `ParserState::parse_program()` and returns `(ast, state.errors)` unconditionally, and `parse_context_resilient` iterates over all sources in `CompilationContext` and writes `context.ast[source_index] = Some(ast)` for every file regardless of whether `errors` is non-empty.

Inside `ParserState`, three mechanisms prevent cascading false-positive diagnostics and preserve partial AST structure:

1. **Diagnostic Deduplication (`record_error`):** Before pushing a `ParsingError` to `self.errors`, `record_error` checks whether an error with the exact same `(error_code, source_span)` has already been recorded, suppressing duplicate reports at the same token coordinate.
2. **Top-Level and Declaration Synchronization (`synchronize` / `synchronize_after`):** When a top-level or member parse fails, `synchronize` advances past the offending token until it reaches either a consumed `;` or a synchronization token (`is_sync_token`) such as `class`, `interface`, `enum`, `package`, `import`, `alias`, control-flow keywords, declaration modifiers, `~` inside a class body, or `}`. `synchronize_after(start_position)` avoids skipping a valid synchronization token if the cursor has already advanced past `start_position`.
3. **Brace-Balanced Block Synchronization (`synchronize_in_block`):** Inside statement blocks, `synchronize_in_block` tracks `inner_brace_depth`. It skips balanced `{ ... }` sub-blocks completely and stops only at depth `0` upon consuming `;`, encountering a statement-starting keyword (`if`, `while`, `do`, `for`, `switch`, `try`, `throw`, `return`, `break`, `continue`, `const`, `assert`, `exit`), or reaching the enclosing block's closing `}` without consuming it.

`ParserState` also includes `levenshtein_distance` (stack-allocated for ASCII identifiers up to 32 bytes) to power typo suggestions in parser diagnostics.

> [!IMPORTANT]
> `parse_context_resilient` executes sequentially per source file and always populates `context.ast[source_index]` with `Some(ast)`. Downstream [`BinderPhase`](binder/README.md) passes can therefore resolve symbols and types across valid declarations in the same file even when another method or class contains syntax errors.

## Diagnostics (`E0101`–`E0200`)

`ParserPhase` emits diagnostics spanning `E0101` (`ExpectedSemicolon`) through `E0200` (`InvalidOperatorModifier`), including `E0148` (`ExpressionNestingDepthExceeded`) and `E0159` (`SourceLimitExceeded`). Each `ParsingError` carries a `miette::SourceSpan` so `CompilationDiagnostic::with_source_id` binds the error to its originating file.

> [!WARNING]
> In strict compilation profiles (`standard()`, `for_profile()`, `check()`), any `ParsingError` causes `ParserPhase::run` to leave `context.ast[source_index]` as `None` and halt the pipeline before `BinderPhase`. The complete `E0101`–`E0200` thematic lookup tables and syntax recovery examples live in [Parser Errors](../diagnostics/parser_errors.md).

---

## References

### Uses / Redirects To
- [Pipeline Index](README.md) — Documents `ParserPhase` ordering and profile behavior.
- [Lexer Phase](lexer.md) — Produces the `Token` streams consumed by `ParserPhase`.
- [Dependency Resolution](dependency_resolution.md) — Handles `resolve_extern_import` calls triggered by `ParserPhase`.
- [AST Visitor](ast_visitor.md) — Provides immutable traversal over the `ProgramAst` produced by `ParserPhase`.
- [Statements Index](../../language/statements/README.md) — Specifies declaration and statement AST structures.
- [Expressions Index](../../language/expressions/README.md) — Specifies expression AST structures and operator precedence.
- [Attribute Annotations](../../language/attributes/README.md) — Documents `parse_attributes` and `AttributeAnnotation` (including optional generic `type_args` `<TypeArg, ...>`) / `AttributeArg` attachment across declarations, members, variants, parameters, and `{ ... }` block statements (`BlockStatement::attributes`).
- [Parser Errors](../diagnostics/parser_errors.md) — Documents `E0101`–`E0200` syntax error diagnostics.

### Used By / Referenced From
- [Pipeline Index](README.md) — Lists `ParserPhase` as Phase 2 of the compilation pipeline.
- [Binder Index](binder/README.md) — Consumes `context.ast` produced by `ParserPhase` for semantic analysis.
