# Compilation Pipeline Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/pipeline.rs`](../../../../../crates/solix-compilation/src/pipeline.rs), [`crates/solix-compilation/src/phases/`](../../../../../crates/solix-compilation/src/phases/) |
| **Last Verified** | `2026-12-03` |

## Summary
Specifies the ordered compilation phases executed by `CompilationPipeline::standard()`, `for_profile()`, `check()`, and `lsp()`.

## Pipeline Profiles

* **`standard()` (`Release`):** `DependencyResolution` -> `Lexer` -> `Parser` -> `Binder` -> `AstInliner` -> `Emitter` -> `BytecodeOptimizer`
* **`for_profile(Debug | Test)`:** `DependencyResolution` -> `Lexer` -> `Parser` -> `Binder` -> `Emitter`
* **`check()`:** `DependencyResolution` -> `Lexer` -> `Parser` -> `Binder`
* **`lsp()`:** `Lexer` -> `Parser` -> `Binder`

## Pipeline Phases & Sub-Pipelines

| Stage | Scope | Link |
| :--- | :--- | :--- |
| **Dependency Resolution** | Resolves `import` / `extern import` & precompiled `.slxast` | [dependency_resolution.md](dependency_resolution.md) |
| **Lexer** | Tokenizes UTF-8 sources into `Token` spans (`E0000`–`E0018`) | [lexer.md](lexer.md) |
| **Parser** | Recursive-descent AST construction + resilient recovery (`E0101`–`E0200`) | [parser.md](parser.md) |
| **AST Visitor** | Mutable/immutable AST traversal framework | [ast_visitor.md](ast_visitor.md) |
| **Binder** | Symbol discovery, type hierarchy, type checking, layout & visibility | [binder/README.md](binder/README.md) |
| **Optimizer** | AST inlining, generic monomorphization, bytecode peepholes, loops, escape & DCE | [optimizer/README.md](optimizer/README.md) |
| **Emitter** | 64-bit register bytecode, closures, ARC, exceptions & API export | [emitter/README.md](emitter/README.md) |

---

## References

### Uses / Redirects To
- [Dependency Resolution](dependency_resolution.md) — Phase 1 external package resolution.
- [Lexer](lexer.md) — Phase 2 tokenization.
- [Parser](parser.md) — Phase 3 AST construction.
- [AST Visitor](ast_visitor.md) — AST traversal abstraction.
- [Binder Index](binder/README.md) — Phase 4 semantic analysis & layout.
- [Optimizer Index](optimizer/README.md) — AST & bytecode optimizations.
- [Emitter Index](emitter/README.md) — Register VM bytecode generation.

### Used By / Referenced From
- [Compilation Index](../README.md) — Parent compilation domain.
- [Compilation Architecture](../../../architecture/compilation.md) — Parent domain architecture.
- [Inputs Index](../inputs/README.md) — Inputs driving the pipeline.
