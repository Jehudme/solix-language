# Runtime Configuration (`RuntimeOptions`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/options.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Configures `heap_size` (`DEFAULT_HEAP_SIZE = 64 MiB`), `max_call_stack_depth` (`DEFAULT_MAX_CALL_STACK_DEPTH = 65_536`), `jit_mode: Option<JitMode>`, `cycle_collector`, `cycle_threshold`, `cycle_budget_us`, `verify_checksums`, `track_metrics`, sandbox flags, and `OutputSink` stdout/stderr interception.

## Embedding API Contract
* Configures `heap_size` (`DEFAULT_HEAP_SIZE = 64 MiB`), `max_call_stack_depth` (`DEFAULT_MAX_CALL_STACK_DEPTH = 65_536`), `jit_mode: Option<JitMode>`, `cycle_collector`, `cycle_threshold`, `cycle_budget_us`, `verify_checksums`, `track_metrics`, sandbox flags, and `OutputSink` stdout/stderr interception.

---

## References

### Uses / Redirects To
- [Embedding Index](README.md) — Parent embedding group.
- [Runtime Index](../README.md) — Subsystem execution, loader & memory contracts.

### Used By / Referenced From
- [Embedding Index](README.md) — Parent embedding group.
