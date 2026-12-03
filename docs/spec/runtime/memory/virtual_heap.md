# Virtual Heap (`VirtualHeap`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/memory/heap.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Byte-addressed contiguous VM memory partitioned into immutable static globals and lazily growing segregated free-list dynamic blocks capped by `max_heap_size` (`DEFAULT_HEAP_SIZE = 64 MiB`), enforcing `OutOfMemory` (`R0001`).

## Memory Contract
* Byte-addressed contiguous VM memory partitioned into immutable static globals and lazily growing segregated free-list dynamic blocks capped by `max_heap_size` (`DEFAULT_HEAP_SIZE = 64 MiB`), enforcing `OutOfMemory` (`R0001`).

---

## References

### Uses / Redirects To
- [Memory Index](README.md) — Parent memory group.
- [Runtime Traps](../errors/runtime_traps.md) — Memory & unwinding traps.

### Used By / Referenced From
- [Memory Index](README.md) — Parent memory group.
