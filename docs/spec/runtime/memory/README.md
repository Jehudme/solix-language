# Memory & ARC Management Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/memory/`](../../../../../crates/solix-runtime/src/memory/) |
| **Last Verified** | `2026-12-03` |

## Summary
Specifies `VirtualHeap` storage, 8-byte object headers, deterministic ARC, segregated free-list reclamation, synchronous cycle collection, and exception unwinding.

## Memory Components

| Component | Purpose |
| :--- | :--- |
| [Virtual Heap](virtual_heap.md) | Partitioned static + dynamic heap buffer (`R0001`) |
| [Object Layout](object_layout.md) | 8B `BlockHeader`, `MAX_REF_COUNT`, `BlockTag` & generations |
| [Deterministic ARC](arc.md) | Immediate refcounting, `~ClassName()` RAII & `weak` fields |
| [Free-List Deallocator](deallocator.md) | Immediate block coalescing & shutdown leak checks |
| [Cycle Collector](cycle_collector.md) | Bounded Bacon-Rajan synchronous cycle reclamation |
| [Exception Unwinding](unwinding.md) | Stack unwinding, `finally` preservation & ARC drops |

---

## References

### Uses / Redirects To
- [Virtual Heap (`VirtualHeap`)](virtual_heap.md) — Byte-addressed contiguous VM memory partitioned into immutable static globals and lazily g
- [8-Byte `BlockHeader` & Object Memory Layout](object_layout.md) — Every heap allocation is 8-byte aligned (`ALIGNMENT = 8`) with an 8-byte `BlockHeader` (`H
- [Deterministic Automatic Reference Counting (ARC)](arc.md) — Retains (`inc_ref`) and releases (`dec_ref`) heap references deterministically on assignme
- [Segregated Free-List Deallocator & Leak Audit](deallocator.md) — Reclaims freed blocks immediately into size-segregated free lists with three-way neighbor 
- [Synchronous Bacon-Rajan Cycle Collector](cycle_collector.md) — Detects and collects unreachable reference cycles deterministically using purple-root tria
- [Table-Driven Zero-Cost Exception Unwinding](unwinding.md) — Searches `ExceptionHandlerEntry` PC intervals along active call frames on `throw`, matches

### Used By / Referenced From
- [Runtime Index](../README.md) — Parent runtime tree.
- [Runtime VM Architecture](../../../architecture/runtime.md) — Parent architecture.
- [Memory & ARC Guide](../../../guide/07_memory_and_arc.md) — Tutorial showcase.
- [Error Handling Guide](../../../guide/08_error_handling.md) — Exception unwinding tutorial.
