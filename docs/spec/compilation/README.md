# Compilation Specifications Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/`](../../../../crates/solix-compilation/), [`crates/solix-common/`](../../../../crates/solix-common/) |
| **Last Verified** | `2026-12-03` |

## Summary
Organizes all normative specifications for project configuration (`manifest.yaml`), dependency solving, compiler inputs, the 7-phase compilation pipeline, project bundling, binary outputs, and diagnostics.

## Compilation Domains

| Group | Scope | Entrypoint |
| :--- | :--- | :--- |
| **Project Configuration** | `manifest.yaml`, self-contained profiles, `target_kind`, `optimization_level`, dependency visibility & `E0401`–`E0405` | [project_config/README.md](project_config/README.md) |
| **Dependency System** | Version requirement strings, `ModuleSolver`, SHA-256 verification & `--no-verify` | [dependency_system/README.md](dependency_system/README.md) |
| **Compiler Inputs** | `CompilationOptions`, source maps, spans/tokens, custom phases & phase telemetry | [inputs/README.md](inputs/README.md) |
| **Compiler Pipeline** | Dependency import, lexer, parser, AST visitor, binder, optimizers & bytecode emitter | [pipeline/README.md](pipeline/README.md) |
| **Project Bundling** | `solix build` orchestrator, `.slxp` containers, `res://` staging, native bridges & cross-compilation | [bundling/README.md](bundling/README.md) |
| **Binary Outputs** | `.slxb` containers, content-addressed symbols, `.slxasm` disassembly & `.slxast` metadata | [outputs/README.md](outputs/README.md) |
| **Diagnostics** | Unified `miette` rendering and `E0000`–`E0405` / `E9001` error catalogs | [diagnostics/README.md](diagnostics/README.md) |

---

## References

### Uses / Redirects To
- [Project Config Index](project_config/README.md) — Manifest schema, profiles & visibility.
- [Dependency System Index](dependency_system/README.md) — Solver & integrity verification.
- [Compiler Inputs Index](inputs/README.md) — Options, spans & telemetry.
- [Pipeline Index](pipeline/README.md) — Compilation phases from imports to emitter.
- [Bundling Index](bundling/README.md) — Package builder & `.slxp` packaging.
- [Outputs Index](outputs/README.md) — Emitted `.slxb`, `.slxasm`, `.slxast` contracts.
- [Diagnostics Index](diagnostics/README.md) — Lexing, parsing, binding & emission errors.

### Used By / Referenced From
- [Compilation Architecture](../../architecture/compilation.md) — Parent domain architecture.
- [Specifications Hub](../README.md) — Top-level specifications portal.
- [Project Config](project_config/README.md) — Direct child domain.
- [Dependency System](dependency_system/README.md) — Direct child domain.
- [Compiler Inputs](inputs/README.md) — Direct child domain.
- [Pipeline](pipeline/README.md) — Direct child domain.
- [Bundling](bundling/README.md) — Direct child domain.
- [Outputs](outputs/README.md) — Direct child domain.
- [Diagnostics](diagnostics/README.md) — Direct child domain.
