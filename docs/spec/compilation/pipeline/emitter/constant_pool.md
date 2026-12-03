# Constant Pool Builder (`constant_pool.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/emitter/constant_pool.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Deduplicates `i64`, `f64`, and UTF-8 `String` literals into immutable `ConstantPool` indices (`LoadConst`, `LoadF64`, `LoadI64`).

## Emission Contract
* Deduplicates `i64`, `f64`, and UTF-8 `String` literals into immutable `ConstantPool` indices (`LoadConst`, `LoadF64`, `LoadI64`).

---

## References

### Uses / Redirects To
- [Emitter Index](README.md) — Parent emitter group.
- [SLXB Format](../../outputs/slxb_format.md) — Serialized binary output.
- [Runtime VM ISA](../../../runtime/execution/isa.md) — Target VM instructions.

### Used By / Referenced From
- [Emitter Index](README.md) — Parent emitter group.
