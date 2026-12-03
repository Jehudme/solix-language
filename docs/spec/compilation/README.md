# Compilation Specifications Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/`](../../../crates/solix-compilation/), [`crates/solix-common/`](../../../crates/solix-common/) |
| **Last Verified** | `2026-12-03` |

## Summary

The Compilation Specifications Index organizes the normative contracts governing how Solix transforms project manifests, dependency graphs, and `.slx` source files into deterministic `.slxb` bytecode binaries and `.slxp` distribution packages. Everything from initial `manifest.yaml` parsing in `solix-common` through the multi-phase compiler pipeline in `solix-compilation` is partitioned into seven focused specification domains so each stage's data structures, invariants, and failure modes remain isolated and verifiable against the Rust implementation.

Compilation begins with [Project Configuration](project_config/README.md), where `ProjectManifest` validates project metadata, self-contained build profiles, target kinds, optimization presets, and transitive dependency visibility. From there, [Dependency System](dependency_system/README.md) resolves version constraints, enforces SHA-256 integrity gates, and populates the visible-package dictionary, while [Compiler Inputs](inputs/README.md) constructs `CompilationOptions`, source maps, and phase telemetry hooks.

> [!NOTE]
> For an end-to-end architectural narrative explaining how these seven subsystems interlock across crate boundaries, see the [Compilation Architecture](../../architecture/compilation.md) monograph.

Once inputs and dependencies are mounted, the [Compiler Pipeline](pipeline/README.md) executes lexing, resilient parsing, six-pass semantic binding, bytecode optimization, and emission. The resulting artifacts are governed by [Binary Outputs](outputs/README.md) for `.slxb`, `.slxasm`, and `.slxast` layouts, [Project Bundling](bundling/README.md) for `solix build` orchestration and `.slxp` packaging, and [Diagnostics](diagnostics/README.md) for structured `miette` error reporting across `E0000`–`E0405` and `E9001`.

## Compilation Domains

| Group | Scope | Entrypoint |
| :--- | :--- | :--- |
| **Project Configuration** | `manifest.yaml` schema, self-contained profiles, `TargetKind`, `optimization_level` presets, dependency visibility, and `E0401`–`E0405` | [project_config/README.md](project_config/README.md) |
| **Dependency System** | Version requirement parsing, `ModuleSolver`, SHA-256 verification, and `--no-verify` policy | [dependency_system/README.md](dependency_system/README.md) |
| **Compiler Inputs** | `CompilationOptions`, source maps, spans/tokens, custom phases, and phase telemetry | [inputs/README.md](inputs/README.md) |
| **Compiler Pipeline** | Dependency import, lexer, parser, AST visitor, binder, optimizers, and bytecode emitter | [pipeline/README.md](pipeline/README.md) |
| **Project Bundling** | `solix build` orchestrator, `.slxp` containers, `res://` staging, native bridges, and cross-compilation | [bundling/README.md](bundling/README.md) |
| **Binary Outputs** | `.slxb` containers, content-addressed symbols, `.slxasm` disassembly, and `.slxast` metadata | [outputs/README.md](outputs/README.md) |
| **Diagnostics** | Unified `miette` rendering and `E0000`–`E0405` / `E9001` error catalogs | [diagnostics/README.md](diagnostics/README.md) |

---

## References

### Uses / Redirects To
- [Project Config Index](project_config/README.md) — Specifies `manifest.yaml` parsing, self-contained profiles, target kinds, optimization presets, visibility boundaries, and `E0401`–`E0405` diagnostics.
- [Dependency System Index](dependency_system/README.md) — Specifies semantic version constraint resolution, `ModuleSolver`, and cryptographic SHA-256 dependency verification.
- [Compiler Inputs Index](inputs/README.md) — Specifies `CompilationOptions`, source file management, span/token tracking, and pipeline telemetry contracts.
- [Pipeline Index](pipeline/README.md) — Specifies the sequential compiler phases from dependency ingestion through lexing, parsing, binding, optimization, and emission.
- [Bundling Index](bundling/README.md) — Specifies `ProjectBuilder`, `.slxp` ZIP container assembly, resource staging, and native cross-compilation bridges.
- [Outputs Index](outputs/README.md) — Specifies `.slxb` binary sections, content-addressed symbol mangling, `.slxasm` disassembly, and `SLXAST01` export metadata.
- [Diagnostics Index](diagnostics/README.md) — Specifies `miette`-backed diagnostic rendering and the complete `E0000`–`E0405` and `E9001` error catalogs.

### Used By / Referenced From
- [Compilation Architecture](../../architecture/compilation.md) — Parent domain monograph that delegates formal subsystem contracts to these seven specification directories.
- [Specifications Hub](../README.md) — Top-level specification portal indexing `compilation` alongside the other five Solix architectures.
- [Project Config Index](project_config/README.md) — Direct child category covering project configuration and manifest validation.
- [Dependency System Index](dependency_system/README.md) — Direct child category covering dependency resolution and verification.
- [Compiler Inputs Index](inputs/README.md) — Direct child category covering compiler configuration inputs and source tracking.
- [Pipeline Index](pipeline/README.md) — Direct child category covering the core compilation phases.
- [Bundling Index](bundling/README.md) — Direct child category covering packaging and native build orchestration.
- [Outputs Index](outputs/README.md) — Direct child category covering emitted binary and metadata formats.
- [Diagnostics Index](diagnostics/README.md) — Direct child category covering compiler and manifest error catalogs.
