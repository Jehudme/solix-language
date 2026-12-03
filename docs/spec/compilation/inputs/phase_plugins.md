# Pluggable Compilation Phases (`CompilationPhase`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/phase.rs`](../../../../crates/solix-compilation/src/phases/phase.rs), [`crates/solix-compilation/src/pipeline.rs`](../../../../crates/solix-compilation/src/pipeline.rs), [`crates/solix-compilation/src/CompilationContext.rs`](../../../../crates/solix-compilation/src/CompilationContext.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`CompilationPhase` is the modular trait boundary in `solix-compilation` that decouples individual compiler stages—both built-in and user-defined—from the `CompilationPipeline` executor. Every phase operates against a shared `&mut CompilationContext` and returns either `Ok(())` or a vector of `CompilationDiagnostic` values, allowing custom static analyzers, linters, and instrumentation hooks to participate in the same execution loop as lexing, parsing, binding, and emission.

Mechanically, `CompilationPipeline::execute` iterates over its ordered `Vec<Box<dyn CompilationPhase>>`, times each phase for [Compiler Phase Telemetry](telemetry.md), invokes `phase.run(context)`, and branches on `PhaseDecision` returned by `on_success` or `on_failure`. Returning `PhaseDecision::Continue` advances to the next phase (even after recording non-fatal diagnostics in `on_failure`), whereas returning `PhaseDecision::Halt` stops the pipeline immediately and returns all accumulated diagnostics if any were emitted.

> [!WARNING]
> Custom phases that report failures using `CompilationDiagnostic::custom("E9001", ...)` rely on the default `on_failure` implementation, which returns `PhaseDecision::Halt` and aborts downstream stages. See [Emission & Custom Phase Diagnostics](../diagnostics/emission_errors.md) for `E9001` handling rules.

To let custom phases exchange structured state without modifying `CompilationContext` itself, `CompilationContext` provides a `TypeId`-keyed `extensions` blackboard (`HashMap<TypeId, Box<dyn Any + Send + Sync>>`). Phases insert, borrow, mutate, or remove arbitrary `Send + Sync + 'static` values by Rust type, keeping plugin state isolated from core compiler artifacts.

## `CompilationPhase` Trait and `PhaseDecision` Control Flow

In `crates/solix-compilation/src/phases/phase.rs`, `PhaseDecision` and `CompilationPhase` are defined as `#![forbid(unsafe_code)]` contracts:

```rust
pub enum PhaseDecision {
    Continue,
    Halt,
}

pub trait CompilationPhase: Send + Sync + Debug {
    fn name(&self) -> &'static str;
    fn run(&mut self, context: &mut CompilationContext) -> Result<(), Vec<CompilationDiagnostic>>;
    fn on_success(&mut self, context: &mut CompilationContext) -> PhaseDecision {
        PhaseDecision::Continue
    }
    fn on_failure(
        &mut self,
        context: &mut CompilationContext,
        diagnostics: &[CompilationDiagnostic],
    ) -> PhaseDecision {
        PhaseDecision::Halt
    }
}
```

When `phase.run(context)` returns `Ok(())`, `CompilationPipeline::execute` calls `phase.on_success(context)`. If `on_success` returns `PhaseDecision::Halt`, pipeline execution terminates early with `Ok(())` (assuming no prior phase accumulated errors), enabling semantic-only or custom-short-circuit workflows. When `phase.run(context)` returns `Err(diagnostics)`, `execute` invokes `phase.on_failure(context, &diagnostics)` and appends `diagnostics` to `accumulated_diagnostics`. If `on_failure` returns `PhaseDecision::Continue`, subsequent phases still run, and `execute` returns `Err(accumulated_diagnostics)` at the end of the pipeline.

## Pipeline Presets and Custom Phase Injection

`CompilationPipeline` in `crates/solix-compilation/src/pipeline.rs` exposes six preset constructors alongside `empty()`, `add_phase()`, and `push_phase()`. `CompilationPipeline::standard()` (also `Default::default()`) chains seven built-in phases in order: `DependencyResolutionPhase`, `LexerPhase`, `ParserPhase`, `BinderPhase`, `AstInlinerPhase`, `EmitterPhase`, and `BytecodeOptimizerPhase`. `CompilationPipeline::for_profile(profile)` returns `standard()` for `BuildProfile::Release`, and omits `AstInlinerPhase` and `BytecodeOptimizerPhase` for `BuildProfile::Debug` and `BuildProfile::Test`.

For non-emitting workflows, `CompilationPipeline::check()` runs `DependencyResolutionPhase`, `LexerPhase`, `ParserPhase`, and `BinderPhase`; `CompilationPipeline::lsp()` runs `LexerPhase`, `ParserPhase`, and `BinderPhase`; `CompilationPipeline::syntax_only()` runs `LexerPhase` and `ParserPhase`; and `CompilationPipeline::lex_only()` runs `DependencyResolutionPhase` and `LexerPhase`. Callers inject custom phases either by building a `CompilationPipeline` directly and passing it to [Compilation Options](compilation_options.md) via `with_pipeline`, or by calling `CompilationOptions::with_phase(phase)` to append onto the default standard pipeline.

## The `extensions` Type-Map Blackboard

`CompilationContext` exposes `pub extensions: HashMap<TypeId, Box<dyn Any + Send + Sync>>` together with four typed accessor methods in `crates/solix-compilation/src/CompilationContext.rs`. `insert_extension<ExtensionType: Send + Sync + 'static>(&mut self, value: ExtensionType)` stores a value keyed by `TypeId::of::<ExtensionType>()`, overwriting any previous value of the same concrete type. `get_extension<ExtensionType: 'static>(&self)` and `get_extension_mut<ExtensionType: 'static>(&mut self)` downcast the boxed trait object to `Option<&ExtensionType>` and `Option<&mut ExtensionType>`, respectively, while `remove_extension<ExtensionType: 'static>(&mut self)` extracts and returns `Option<ExtensionType>`.

Because keys are Rust `TypeId`s rather than string names, plugin authors should wrap shared payloads in distinct newtype structs so independent phases never collide on common standard types such as `String` or `Vec<String>`.

## Custom Diagnostics and Abort Semantics (`E9001`)

Custom phases report compiler-compatible errors by constructing `CompilationDiagnostic::custom(code, message, span)`—canonically using `"E9001"` for fatal custom phase failures documented in [Emission & Custom Phase Diagnostics](../diagnostics/emission_errors.md). Because `CompilationPhase::on_failure` defaults to `PhaseDecision::Halt`, returning `Err(vec![CompilationDiagnostic::custom("E9001", ...)])` immediately stops the pipeline before bytecode emission, populates `context.telemetry` for all phases that ran, and surfaces the `E9001` diagnostic from `CompilationPipeline::execute`.

---

## References

### Uses / Redirects To
- [Inputs Index](README.md) — Parent category overview indexing all compiler input and context contracts.
- [Compilation Options (`CompilationOptions`)](compilation_options.md) — Documents `with_pipeline` and `with_phase` used to register custom `CompilationPhase` implementations.
- [Compiler Phase Telemetry (`CompilerTelemetry`)](telemetry.md) — Explains how `CompilationPipeline::execute` records `PhaseMetric` durations for every phase, including custom plugins.
- [Pipeline Index](../pipeline/README.md) — Details the built-in phases (`DependencyResolutionPhase` through `BytecodeOptimizerPhase`) that custom phases compose with.
- [Emission & Custom Phase Diagnostics](../diagnostics/emission_errors.md) — Catalogs `E9001` (`CustomPhaseError`) and bytecode emission diagnostics.

### Used By / Referenced From
- [Inputs Index](README.md) — Indexes this specification as the normative reference for `CompilationPhase`, `PhaseDecision`, and `extensions`.
- [Toolchain Check Command](../../toolchain/commands/check.md) — Executes the non-emitting `check()` phase pipeline.
- [Toolchain Compile Command](../../toolchain/commands/compile.md) — Executes profile-selected compilation phases through `CompilationPipeline`.
