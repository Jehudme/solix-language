# Deterministic ARC `IncRef`/`DecRef` Insertion

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/emitter/emitter.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Inserts deterministic retain/release instructions at copies, overwrites, block exits, `return`, `break`, `continue`, and unwind edges.

## Emission Contract
* Inserts deterministic retain/release instructions at copies, overwrites, block exits, `return`, `break`, `continue`, and unwind edges.

---

## References

### Uses / Redirects To
- [Emitter Index](README.md) — Parent emitter group.
- [SLXB Format](../../outputs/slxb_format.md) — Serialized binary output.
- [Runtime VM ISA](../../../runtime/execution/isa.md) — Target VM instructions.

### Used By / Referenced From
- [Emitter Index](README.md) — Parent emitter group.
