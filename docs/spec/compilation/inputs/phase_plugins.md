# Pluggable Compilation Phases (`CompilationPhase`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | ``crates/solix-compilation/src/phases/phase.rs`, `crates/solix-compilation/src/pipeline.rs`` |
| **Last Verified** | `2026-12-03` |

## Summary
Defines the `CompilationPhase` trait and `PhaseDecision` control flow (`Continue`, `Abort`) allowing custom pipelines (e.g. `E9001` custom diagnostics) to inspect or halt compilation cleanly.

> [!NOTE]
> Defined with `#![forbid(unsafe_code)]` and deterministic value semantics so repeated builds remain reproducible across host OSes.

## Contract Details
* Defines the `CompilationPhase` trait and `PhaseDecision` control flow (`Continue`, `Abort`) allowing custom pipelines (e.g. `E9001` custom diagnostics) to inspect or halt compilation cleanly.

---

## References

### Uses / Redirects To
- [Inputs Index](README.md) — Parent inputs group.
- [Pipeline Index](../pipeline/README.md) — Pipeline stages consuming inputs.
- [Emission Errors](../diagnostics/emission_errors.md) — `E9001` custom phase errors.

### Used By / Referenced From
- [Inputs Index](README.md) — Parent inputs group.
- [Toolchain Check Command](../../toolchain/commands/check.md) — Configures semantic-only inputs.
- [Toolchain Compile Command](../../toolchain/commands/compile.md) — Configures bytecode emission inputs.
