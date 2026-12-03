# Runtime Errors & Traps Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/exceptions/errors.rs`](../../../../../crates/solix-runtime/src/exceptions/errors.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Indexes all deterministic VM runtime traps (`R0000`–`R0027`) and CLI cycle-collector configuration error `E0341`.

## Error Categories

| Spec | Code Range | Focus |
| :--- | :--- | :--- |
| [Runtime Traps](runtime_traps.md) | `R0000`–`R0027` | Execution, heap, bounds, cast, FFI & verification traps |
| [Cycle Config Error](cycle_config.md) | `E0341` | Invalid CLI `--cycle-threshold` / `--cycle-budget-us` flags |

---

## References

### Uses / Redirects To
- [Runtime Traps](runtime_traps.md) — Complete `R0000`–`R0027` trap reference.
- [Cycle Config Error](cycle_config.md) — `E0341` cycle-collector flag validation error.

### Used By / Referenced From
- [Runtime Index](../README.md) — Parent runtime tree.
- [Diagnostics Index](../../compilation/diagnostics/README.md) — Repository error catalog.
- [LSP Diagnostics](../../toolchain/services/lsp/diagnostics.md) — Error code URL routing.
