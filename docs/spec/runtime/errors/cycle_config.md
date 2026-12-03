# Cycle Collector Configuration Diagnostic (`E0341`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/run.rs`](../../../../../crates/solix-toolchain/src/commands/run.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Specifies `E0341`, raised when cycle collector CLI options conflict or supply invalid thresholds/budgets.

| Code | Trigger | Remediation |
| :--- | :--- | :--- |
| **`E0341`** | Invalid `--cycle-threshold` (`0`) or `--cycle-budget-us` configuration passed to `solix run` / `solix test`. | Provide a strictly positive integer threshold or omit flag to use default cycle collector settings. |

---

## References

### Uses / Redirects To
- [Runtime Errors Index](README.md) — Parent runtime errors group.
- [Cycle Collector](../memory/cycle_collector.md) — Cycle threshold & budget enforcement.

### Used By / Referenced From
- [Runtime Errors Index](README.md) — Parent runtime errors group.
- [Toolchain Run Command](../../toolchain/commands/run.md) — Validates cycle flags.
