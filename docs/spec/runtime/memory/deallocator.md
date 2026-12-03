# Segregated Free-List Deallocator & Leak Audit

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/memory/deallocator.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Reclaims freed blocks immediately into size-segregated free lists with three-way neighbor coalescing and verifies zero leaked dynamic allocations on VM shutdown (`R0019` under strict audit).

## Memory Contract
* Reclaims freed blocks immediately into size-segregated free lists with three-way neighbor coalescing and verifies zero leaked dynamic allocations on VM shutdown (`R0019` under strict audit).

---

## References

### Uses / Redirects To
- [Memory Index](README.md) — Parent memory group.
- [Runtime Traps](../errors/runtime_traps.md) — Memory & unwinding traps.

### Used By / Referenced From
- [Memory Index](README.md) — Parent memory group.
