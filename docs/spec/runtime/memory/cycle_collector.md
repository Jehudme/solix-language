# Synchronous Bacon-Rajan Cycle Collector

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/memory/cycle_collector.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Detects and collects unreachable reference cycles deterministically using purple-root trial deletion (`GcColor::Black`, `Gray`, `White`, `Purple`) triggered on buffered thresholds (`cycle_threshold`), explicit `Vm::collect_cycles()`, or budget bounds (`--cycle-budget-us`).

## Memory Contract
* Detects and collects unreachable reference cycles deterministically using purple-root trial deletion (`GcColor::Black`, `Gray`, `White`, `Purple`) triggered on buffered thresholds (`cycle_threshold`), explicit `Vm::collect_cycles()`, or budget bounds (`--cycle-budget-us`).

---

## References

### Uses / Redirects To
- [Memory Index](README.md) — Parent memory group.
- [Runtime Traps](../errors/runtime_traps.md) — Memory & unwinding traps.
- [Solixlib Vm](../../solixlib/system/vm.md) — Explicit cycle collection controls.
- [Cycle Config Error](../errors/cycle_config.md) — `E0341` cycle configuration error.

### Used By / Referenced From
- [Memory Index](README.md) — Parent memory group.
