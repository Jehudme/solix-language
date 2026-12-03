# Fast-Path Interpreter Loop (`run_fast_trap`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/vm/fast.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Monomorphized `<false, TRACK_METRICS>` dispatch loop pairing direct register writebacks, compact `VmTrap` error ABI, trivial leaf inline evaluation, `idiv`-free `MOD_MAGIC_TABLE` modulo, and outlined cold handlers.

## Runtime Semantics
* Monomorphized `<false, TRACK_METRICS>` dispatch loop pairing direct register writebacks, compact `VmTrap` error ABI, trivial leaf inline evaluation, `idiv`-free `MOD_MAGIC_TABLE` modulo, and outlined cold handlers.

---

## References

### Uses / Redirects To
- [Execution Index](README.md) — Parent execution subsystem.
- [Runtime Traps](../errors/runtime_traps.md) — Traps raised on invalid execution state.

### Used By / Referenced From
- [Execution Index](README.md) — Parent execution group.
