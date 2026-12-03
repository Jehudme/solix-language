# Runtime `Value` Representation

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/value/model.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
64-bit tagged value union (`I32`, `I64`, `U64`, `F64`, `Bool`, `Char`, `Null`, `FnPtr(id)`, `Ref(heap_addr)`) enforcing strict integer conversions (`i64` range checks) and ARC reference identification.

## Runtime Semantics
* 64-bit tagged value union (`I32`, `I64`, `U64`, `F64`, `Bool`, `Char`, `Null`, `FnPtr(id)`, `Ref(heap_addr)`) enforcing strict integer conversions (`i64` range checks) and ARC reference identification.

---

## References

### Uses / Redirects To
- [Execution Index](README.md) — Parent execution subsystem.
- [Runtime Traps](../errors/runtime_traps.md) — Traps raised on invalid execution state.

### Used By / Referenced From
- [Execution Index](README.md) — Parent execution group.
