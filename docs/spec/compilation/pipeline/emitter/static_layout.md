# Static Partition & `@init` Layout (`static_layout.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/emitter/static_layout.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Assigns deterministic `VirtualHeap` static slot indices and synthesizes topological dependency initialization order inside `@init`.

## Emission Contract
* Assigns deterministic `VirtualHeap` static slot indices and synthesizes topological dependency initialization order inside `@init`.

---

## References

### Uses / Redirects To
- [Emitter Index](README.md) — Parent emitter group.
- [SLXB Format](../../outputs/slxb_format.md) — Serialized binary output.
- [Runtime VM ISA](../../../runtime/execution/isa.md) — Target VM instructions.

### Used By / Referenced From
- [Emitter Index](README.md) — Parent emitter group.
