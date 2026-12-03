# 8-Byte `BlockHeader` & Object Memory Layout

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/memory/layout.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Every heap allocation is 8-byte aligned (`ALIGNMENT = 8`) with an 8-byte `BlockHeader` (`HEADER_SIZE = 8`) encoding 26-bit refcount (`MAX_REF_COUNT = 0x03FF_FFFF` immortal sentinel), `GcColor`, `BlockTag` (`Object`, `ArrayRef`, `String`, `Closure`, `Tuple`), and generation counters for `weak` validation.

## Memory Contract
* Every heap allocation is 8-byte aligned (`ALIGNMENT = 8`) with an 8-byte `BlockHeader` (`HEADER_SIZE = 8`) encoding 26-bit refcount (`MAX_REF_COUNT = 0x03FF_FFFF` immortal sentinel), `GcColor`, `BlockTag` (`Object`, `ArrayRef`, `String`, `Closure`, `Tuple`), and generation counters for `weak` validation.

---

## References

### Uses / Redirects To
- [Memory Index](README.md) — Parent memory group.
- [Runtime Traps](../errors/runtime_traps.md) — Memory & unwinding traps.

### Used By / Referenced From
- [Memory Index](README.md) — Parent memory group.
