# System, Process & VM Control Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/system/`](../../../../../libraries/solixlib/src/system/) |
| **Last Verified** | `2026-12-03` |

## Summary
Host OS environment variables, subprocess spawning, system console marker, cycle collector controls, and VM telemetry snapshots (`solix.system`).

## Module Types

| Spec | Description |
| :--- | :--- |
| [environment](environment.md) | Environment variables, working dir, CLI args & OS metadata. |
| [process](process.md) | Spawns child OS processes returning `ProcessResult`. |
| [process_result](process_result.md) | Captured exit code, stdout & stderr record. |
| [system_console](system_console.md) | System console namespace module (`solix.system`). |
| [vm](vm.md) | `Vm::collect_cycles()`, cycle threshold tuning & VM controls. |
| [vm_metrics](vm_metrics.md) | Structured runtime telemetry snapshot model. |

---

## References

### Uses / Redirects To
- [environment](environment.md) — Environment variables, working dir, CLI args & OS metadata.
- [process](process.md) — Spawns child OS processes returning `ProcessResult`.
- [process_result](process_result.md) — Captured exit code, stdout & stderr record.
- [system_console](system_console.md) — System console namespace module (`solix.system`).
- [vm](vm.md) — `Vm::collect_cycles()`, cycle threshold tuning & VM controls.
- [vm_metrics](vm_metrics.md) — Structured runtime telemetry snapshot model.
- [Packaging Native Companion](../packaging/native_companion.md) — Native `__native_solixlib` backing boundary.

### Used By / Referenced From
- [Solixlib Index](../README.md) — Parent stdlib tree.
- [Cycle Collector Spec](../../runtime/memory/cycle_collector.md) — Backed by `Vm::collect_cycles()`.
- [JIT Slow-Path Bridge](../../runtime/execution/jit/slow_path_bridge.md) — Exposes VM metrics.
