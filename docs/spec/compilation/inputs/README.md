# Compiler Inputs Specifications Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/CompilationContext.rs`](../../../../crates/solix-compilation/src/CompilationContext.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The compiler inputs subsystem defines every configuration struct, source-tracking table, lexical coordinate primitive, plugin hook, and telemetry record consumed or populated by `CompilationPipeline`. Rather than passing ad-hoc global state between compiler stages, `solix-compilation` centralizes all inputs and intermediate artifacts inside `CompilationContext`, which is compiled under `#![forbid(unsafe_code)]` with deterministic value semantics so repeated builds produce identical results across host operating systems.

Before any compilation phase executes, user-supplied settings in [Compilation Options](compilation_options.md) establish the build profile, target kind, linking mode, JIT policy, and initial source map. During context initialization, [Source File Mapping & Diagnostics Origin](source_mapping.md) sorts source keys lexicographically to assign deterministic `u16` `source_id` indices, ensuring that [Source Spans & Lexical Token Streams](spans_and_tokens.md) anchor every token, AST node, and diagnostic to an unambiguous file and byte range.

> [!NOTE]
> Downstream pipeline stages consume `CompilationContext` sequentially under the control flow rules documented in [Pipeline Index](../pipeline/README.md). Custom tooling and lints can also attach typed state to the `extensions` blackboard and emit `E9001` diagnostics through [Pluggable Compilation Phases](phase_plugins.md), while [Compiler Phase Telemetry](telemetry.md) captures per-phase wall-clock durations and throughput metrics automatically.

## Input Specifications

| Spec | Scope |
| :--- | :--- |
| [Compilation Options](compilation_options.md) | `CompilationOptions` fields, `BuildProfile`, `LinkMode`, and builder defaults |
| [Source Mapping](source_mapping.md) | Deterministic `u16` `source_id` ordering, `E0018` limit, and AST span remapping |
| [Spans & Tokens](spans_and_tokens.md) | Byte-offset `Span { id, start, end }`, `Token`, and `TokenKind` keyword table |
| [Phase Plugins](phase_plugins.md) | `CompilationPhase` trait, `PhaseDecision`, `extensions` blackboard, and `E9001` |
| [Compiler Telemetry](telemetry.md) | `CompilerTelemetry` and `PhaseMetric` timing and size instrumentation |

---

## References

### Uses / Redirects To
- [Compilation Options (`CompilationOptions`)](compilation_options.md) — Defines `CompilationOptions`, `BuildProfile`, `LinkMode`, and profile-driven optimization defaults consumed by `CompilationContext::new`.
- [Source File Mapping & Diagnostics Origin](source_mapping.md) — Specifies deterministic `u16` `source_id` allocation, incremental invalidation, dependency graphs, and external `ProgramAst` span remapping.
- [Source Spans & Lexical Token Streams](spans_and_tokens.md) — Defines `Span { id, start, end }`, `Token { kind, span }`, and the `TokenKind` terminal taxonomy shared across lexing, parsing, binding, and diagnostics.
- [Pluggable Compilation Phases (`CompilationPhase`)](phase_plugins.md) — Documents the `CompilationPhase` trait, `PhaseDecision` flow control, the `extensions` `TypeId` blackboard, and `E9001` custom diagnostics.
- [Compiler Phase Telemetry (`CompilerTelemetry`)](telemetry.md) — Details `PhaseMetric` and `CompilerTelemetry` instrumentation recorded by `CompilationPipeline::execute`.

### Used By / Referenced From
- [Compilation Index](../README.md) — Parent compilation architecture index routing to inputs, pipeline stages, bundling, outputs, and diagnostics.
- [Pipeline Index](../pipeline/README.md) — Sequential compilation phases that read `CompilationOptions` and mutate `CompilationContext` state.
