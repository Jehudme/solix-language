# Compiler Phase Telemetry (`CompilerTelemetry`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | ``crates/solix-compilation/src/telemetry.rs`` |
| **Last Verified** | `2026-12-03` |

## Summary
Captures per-phase wall-clock timing (`PhaseMetric`), AST/symbol counts, and bytecode sizes surfaced through `--time` and benchmark harnesses.

> [!NOTE]
> Defined with `#![forbid(unsafe_code)]` and deterministic value semantics so repeated builds remain reproducible across host OSes.

## Contract Details
* Captures per-phase wall-clock timing (`PhaseMetric`), AST/symbol counts, and bytecode sizes surfaced through `--time` and benchmark harnesses.

---

## References

### Uses / Redirects To
- [Inputs Index](README.md) — Parent inputs group.
- [Pipeline Index](../pipeline/README.md) — Pipeline stages consuming inputs.

### Used By / Referenced From
- [Inputs Index](README.md) — Parent inputs group.
- [Toolchain Check Command](../../toolchain/commands/check.md) — Configures semantic-only inputs.
- [Toolchain Compile Command](../../toolchain/commands/compile.md) — Configures bytecode emission inputs.
