# Compiler Inputs Specifications Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/CompilationContext.rs`](../../../../../crates/solix-compilation/src/CompilationContext.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Indexes the data structures and customization hooks passed into `CompilationPipeline`.

## Input Specifications

| Spec | Scope |
| :--- | :--- |
| [Compilation Options](compilation_options.md) | Configuration flags & solver inputs |
| [Source Mapping](source_mapping.md) | File ID mapping & span remapping |
| [Spans & Tokens](spans_and_tokens.md) | Immutable byte spans and `Token` streams |
| [Phase Plugins](phase_plugins.md) | Custom `CompilationPhase` trait & abort rules (`E9001`) |
| [Compiler Telemetry](telemetry.md) | Per-phase timing & size metrics |

---

## References

### Uses / Redirects To
- [Compilation Options (`CompilationOptions`)](compilation_options.md) — Defines compiler input configuration (`profile`, `codes`, `package_name`, `entry_point`, `
- [Source File Mapping & Diagnostics Origin](source_mapping.md) — Associates compiled AST spans and bytecode source maps with `SourceId` indices and file pa
- [Source Spans & Lexical Token Streams](spans_and_tokens.md) — Defines byte-offset `Span { start, end, source_id }` coordinates and `Token { kind, span }
- [Pluggable Compilation Phases (`CompilationPhase`)](phase_plugins.md) — Defines the `CompilationPhase` trait and `PhaseDecision` control flow (`Continue`, `Abort`
- [Compiler Phase Telemetry (`CompilerTelemetry`)](telemetry.md) — Captures per-phase wall-clock timing (`PhaseMetric`), AST/symbol counts, and bytecode size

### Used By / Referenced From
- [Compilation Index](../README.md) — Parent compilation domain.
- [Pipeline Index](../pipeline/README.md) — Consumes these inputs.
