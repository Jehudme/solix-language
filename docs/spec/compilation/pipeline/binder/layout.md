# Object Field & VTable Layout Computation (`layout.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/binder/layout.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Computes inherited class field offsets, ARC reference bitmasks (`reference_fields`), `vtable` slot assignments, and `itable` interface dispatch mappings inside `ClassLayout`.

## Semantic Contract
* Computes inherited class field offsets, ARC reference bitmasks (`reference_fields`), `vtable` slot assignments, and `itable` interface dispatch mappings inside `ClassLayout`.

---

## References

### Uses / Redirects To
- [Binder Index](README.md) — Parent semantic binder.
- [Binder Errors](../../diagnostics/binder_errors.md) — Semantic failure codes.

### Used By / Referenced From
- [Binder Index](README.md) — Parent semantic binder.
- [Class Declaration](../../../language/statements/declarations/class.md) — Class layout consumer.
