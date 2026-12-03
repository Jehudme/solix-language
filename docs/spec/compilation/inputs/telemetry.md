# Compiler Phase Telemetry (`CompilerTelemetry`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/telemetry.rs`](../../../../crates/solix-compilation/src/telemetry.rs), [`crates/solix-compilation/src/pipeline.rs`](../../../../crates/solix-compilation/src/pipeline.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`CompilerTelemetry` and `PhaseMetric` record wall-clock stage latencies, source and token counts, emitted instruction counts, final binary container sizes, and overall compilation throughput for every run of `CompilationPipeline::execute`. Both structs live in `crates/solix-compilation/src/telemetry.rs` under `#![forbid(unsafe_code)]` and derive `serde::Serialize` and `serde::Deserialize` so CLI flags such as `--time` and automated benchmark harnesses can inspect or export structured build metrics directly.

Mechanically, `CompilationPipeline::execute` starts a total wall-clock timer before the first phase and wraps each individual `phase.run(context)` call in a per-phase `std::time::Instant` timer. Each executed phase appends a `PhaseMetric { name, duration_us }` entry to a local vector, and once the phase loop finishes—whether by completion or early `PhaseDecision::Halt`—the pipeline aggregates `context.sources`, `context.tokens`, and `context.emission_artifacts` into `context.telemetry`.

> [!NOTE]
> When summing `source_bytes`, `CompilationPipeline::execute` explicitly excludes any entry whose `source_name` equals `"<inliner_synthetic>"` so AST inliner scratch buffers do not inflate reported input byte counts or throughput.

If total elapsed time is `0` microseconds (for example in trivial empty pipelines), `throughput_mb_s` is clamped to `0.0` rather than dividing by zero. Because `context.telemetry` is populated before `execute` returns `Ok(())` or `Err(accumulated_diagnostics)`, callers retain full per-phase timing visibility even when a compilation fails mid-pipeline.

## `PhaseMetric` and `CompilerTelemetry` Struct Contracts

In `crates/solix-compilation/src/telemetry.rs`, `PhaseMetric` and `CompilerTelemetry` are defined with the following exact fields:

```rust
pub struct PhaseMetric {
    pub name: String,
    pub duration_us: u64,
}

pub struct CompilerTelemetry {
    pub package_name: String,
    pub total_time_us: u64,
    pub source_bytes: usize,
    pub total_tokens: usize,
    pub total_instructions: usize,
    pub binary_size_bytes: usize,
    pub throughput_mb_s: f64,
    pub phases: Vec<PhaseMetric>,
}
```

`PhaseMetric` records the canonical `name` returned by `CompilationPhase::name()` alongside `duration_us`, the elapsed execution time of `phase.run(context)` in microseconds (`as_micros() as u64`). `CompilerTelemetry` derives `Default` and `PartialEq` and pairs `package_name` (cloned from `context.options.package_name`) with `total_time_us`, `source_bytes`, `total_tokens`, `total_instructions`, `binary_size_bytes`, `throughput_mb_s`, and the ordered `phases` vector.

## Measurement Mechanics and Throughput Calculation

At the end of `CompilationPipeline::execute` in `crates/solix-compilation/src/pipeline.rs`, `total_time_us` is captured from `total_timer.elapsed().as_micros() as u64`. `source_bytes` sums `code.len()` over `(context.sources, context.source_names)` for every entry whose name is not `"<inliner_synthetic>"`, while `total_tokens` sums `stream.len()` across all token vectors in `context.tokens`.

If `context.emission_artifacts` is `Some(artifacts)`, `total_instructions` sums `func.instructions.len()` across `artifacts.program.functions`, and `binary_size_bytes` records `artifacts.program.to_bytes().len()`; for non-emitting pipelines such as `CompilationPipeline::check()` or `lsp()`, both fields default to `0`. Finally, `throughput_mb_s` is computed as `(source_bytes as f64 / 1_000_000.0) / (total_time_us as f64 / 1_000_000.0)` whenever `total_time_us > 0`, and `0.0` otherwise, before storing `Some(CompilerTelemetry { ... })` on `context.telemetry`.

---

## References

### Uses / Redirects To
- [Inputs Index](README.md) — Parent category overview indexing all compiler input and context contracts.
- [Pluggable Compilation Phases (`CompilationPhase`)](phase_plugins.md) — Defines `CompilationPhase::name()` and `PhaseDecision` flow control instrumented by `CompilationPipeline::execute`.
- [Pipeline Index](../pipeline/README.md) — Documents the standard compilation stages whose timings appear in `CompilerTelemetry::phases`.

### Used By / Referenced From
- [Inputs Index](README.md) — Indexes this specification as the normative reference for `CompilerTelemetry` and `PhaseMetric`.
- [Toolchain Check Command](../../toolchain/commands/check.md) — Consumes `CompilerTelemetry` when reporting `--time` diagnostics on check runs.
- [Toolchain Compile Command](../../toolchain/commands/compile.md) — Consumes `CompilerTelemetry` for `--time` reporting and binary size telemetry.
