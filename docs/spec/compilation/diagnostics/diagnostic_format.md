# Diagnostic Representation & Display Hygiene

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/diagnostics/mod.rs`](../../../../crates/solix-compilation/src/diagnostics/mod.rs), [`crates/solix-compilation/src/diagnostics/compilation.rs`](../../../../crates/solix-compilation/src/diagnostics/compilation.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Every compile-time error and plugin diagnostic in Solix flows through `CompilationDiagnostic`, a unified enumeration defined in `crates/solix-compilation/src/diagnostics/compilation.rs`. Rather than forcing callers such as the CLI driver, build orchestrator, or language server to handle four unrelated error enums separately, `CompilationDiagnostic` wraps `LexingError`, `ParsingError`, `BindingError`, `EmissionError`, custom plugin diagnostics, and source-located wrappers behind a single `thiserror::Error` and `miette::Diagnostic` interface.

Mechanically, each variant preserves its underlying `miette` metadata—diagnostic code, severity, help hint, and labeled `SourceSpan`—via `#[error(transparent)]` and `#[diagnostic(transparent)]` attributes. When a diagnostic originates from a specific file in a multi-file compilation unit, it is wrapped in `LocatedDiagnostic` via `CompilationDiagnostic::with_source_id(source_id)`, binding a `u16` source table index to the error without erasing its standardized `E0xxx` code or span. For details on how `Span` values map byte offsets to source IDs, see [Spans & Tokens](../inputs/spans_and_tokens.md).

> [!IMPORTANT]
> User-facing error templates and `Display` implementations **MUST** render clean, human-readable prose without leaking Rust `{:?}` debug structures, internal `SourceSpan` offsets, or obsolete manifest filenames. Unit tests across `lexing.rs`, `parsing.rs`, and `binding.rs` explicitly assert that formatted error strings never contain `"SourceSpan"` or `"offset:"`.

## Unified Wrapper Contracts

`CompilationDiagnostic` defines six variants in `crates/solix-compilation/src/diagnostics/compilation.rs`, each enforcing `#![forbid(unsafe_code)]` and implementing `Debug`, `Clone`, `PartialEq`, and `Eq`. The four core pipeline variants—`Lex(LexingError)`, `Parse(ParsingError)`, `Bind(BindingError)`, and `Emit(EmissionError)`—delegate `error_code()` and `source_span()` directly to their wrapped stage error. Notice that `Emit(EmissionError)` returns `None` from `source_span()` because bytecode emission and binary container errors operate on serialized module structures rather than raw token spans, whereas `Lex`, `Parse`, and `Bind` always return `Some(SourceSpan)`.

The `Custom` variant enables user-defined or third-party `CompilationPhase` implementations to emit diagnostics without modifying core compiler enums. Constructed via `CompilationDiagnostic::custom(code, message, span)`, it stores a `code: String`, a `message: String`, and an optional `SourceSpan` converted from `solix_common::span::Span`. Its `miette` diagnostic code is fixed to `solix::custom`, while `CompilationDiagnostic::error_code()` returns the caller-supplied `code` string (such as `"L001"`, `"W1001"`, or `"E9001"`).

The `Located(LocatedDiagnostic)` variant pairs a `source_id: u16` with a boxed `CompilationDiagnostic`. Its `Diagnostic` implementation forwards `code()`, `severity()`, `help()`, `url()`, `source_code()`, `labels()`, `related()`, and `diagnostic_source()` to the inner diagnostic. Calling `CompilationDiagnostic::source_id()` returns `Some(loc.source_id)` for `Located` diagnostics, `Some(lex_err.token().span.id)` for unwrapped `Lex` diagnostics, and `None` for unwrapped `Parse`, `Bind`, `Emit`, and `Custom` diagnostics.

## Phase Lifecycle and Error Accumulation

Custom and standard phases implement the `CompilationPhase` trait in `crates/solix-compilation/src/phases/phase.rs`, returning `Result<(), Vec<CompilationDiagnostic>>` from `run`. When `run` returns `Err(diagnostics)`, the pipeline invokes `on_failure(&mut context, &diagnostics)`, which returns `PhaseDecision::Halt` by default or `PhaseDecision::Continue` for non-fatal warning or lint phases. When a phase returns `PhaseDecision::Continue`, its diagnostics are accumulated in `CompilationContext` alongside diagnostics from subsequent phases; when a phase returns `PhaseDecision::Halt`, pipeline execution stops immediately and returns all accumulated diagnostics to the caller.

---

## References

### Uses / Redirects To
- [Diagnostics Index](README.md) — Provides the master category overview and links to all stage-specific error catalogs.
- [Spans & Tokens](../inputs/spans_and_tokens.md) — Specifies the `Span` and `Token` structures used to construct `SourceSpan` labels and `source_id` coordinates.
- [Lexer Errors](lexer_errors.md) — Documents all `LexingError` variants wrapped by `CompilationDiagnostic::Lex`.
- [Parser Errors](parser_errors.md) — Documents all `ParsingError` variants wrapped by `CompilationDiagnostic::Parse`.
- [Binder Errors](binder_errors.md) — Documents all `BindingError` variants wrapped by `CompilationDiagnostic::Bind`.
- [Emission Errors](emission_errors.md) — Documents all `EmissionError` variants wrapped by `CompilationDiagnostic::Emit` and custom phase `E9001` halts.

### Used By / Referenced From
- [Diagnostics Index](README.md) — References this specification as the foundational diagnostic representation contract.
- [LSP Diagnostics](../../toolchain/services/lsp/diagnostics_and_actions.md) — Consumes `CompilationDiagnostic::error_code()`, `source_id()`, and `source_span()` to publish IDE diagnostics.
