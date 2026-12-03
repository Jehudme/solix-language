# Object Allocation, Fields & Dispatch Emission (`object_model.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/emitter/object_model.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Emits `AllocObject`, constructor chaining (`: super`), `GetField`/`SetField` (including `FLAG_WEAK`), `CallVirtual`, `CallInterface`, and typed array indexing opcodes.

## Emission Contract
* Emits `AllocObject`, constructor chaining (`: super`), `GetField`/`SetField` (including `FLAG_WEAK`), `CallVirtual`, `CallInterface`, and typed array indexing opcodes.

---

## References

### Uses / Redirects To
- [Emitter Index](README.md) — Parent emitter group.
- [SLXB Format](../../outputs/slxb_format.md) — Serialized binary output.
- [Runtime VM ISA](../../../runtime/execution/isa.md) — Target VM instructions.

### Used By / Referenced From
- [Emitter Index](README.md) — Parent emitter group.
