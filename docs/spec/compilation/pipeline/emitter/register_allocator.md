# Sliding Register Allocator (`register_allocator.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/emitter/register_allocator.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Allocates local variables and expression temporaries within 16-bit per-frame registers while maintaining `reference_registers` bitmasks for exact ARC tracking (`E0302` on overflow).

## Emission Contract
* Allocates local variables and expression temporaries within 16-bit per-frame registers while maintaining `reference_registers` bitmasks for exact ARC tracking (`E0302` on overflow).

---

## References

### Uses / Redirects To
- [Emitter Index](README.md) — Parent emitter group.
- [SLXB Format](../../outputs/slxb_format.md) — Serialized binary output.
- [Runtime VM ISA](../../../runtime/execution/isa.md) — Target VM instructions.

### Used By / Referenced From
- [Emitter Index](README.md) — Parent emitter group.
