# VM Built-in Intrinsics

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/native/builtins.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Built-in host operations (`clock`, `assert`, array/string utilities, math intrinsics) dispatched without shared-library loading overhead.

## Runtime Semantics
* Built-in host operations (`clock`, `assert`, array/string utilities, math intrinsics) dispatched without shared-library loading overhead.

---

## References

### Uses / Redirects To
- [Execution Index](README.md) — Parent execution subsystem.
- [Runtime Traps](../errors/runtime_traps.md) — Traps raised on invalid execution state.

### Used By / Referenced From
- [Execution Index](README.md) — Parent execution group.
