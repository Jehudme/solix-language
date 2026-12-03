# Closure & Lambda Lowering (`closures.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/emitter/closures.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Computes lambda free-variable captures, emits stateless `FnPtr` references for empty captures or `PackClosure` / `UnpackCaptures` environments for stateful closures.

## Emission Contract
* Computes lambda free-variable captures, emits stateless `FnPtr` references for empty captures or `PackClosure` / `UnpackCaptures` environments for stateful closures.

---

## References

### Uses / Redirects To
- [Emitter Index](README.md) — Parent emitter group.
- [SLXB Format](../../outputs/slxb_format.md) — Serialized binary output.
- [Runtime VM ISA](../../../runtime/execution/isa.md) — Target VM instructions.

### Used By / Referenced From
- [Emitter Index](README.md) — Parent emitter group.
