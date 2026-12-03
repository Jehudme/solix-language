# Memory & ARC Management Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/memory/`](../../../../crates/solix-runtime/src/memory/) |
| **Last Verified** | `2026-12-03` |

## Summary

The Solix runtime memory subsystem provides deterministic, pause-free object lifecycle management without a stop-the-world tracing garbage collector. All guest allocations reside inside a byte-addressed [`VirtualHeap`](virtual_heap.md) that partitions a contiguous Rust `Vec<u8>` buffer into an immutable static global region at the base and a lazily committed dynamic heap above it, capped by a configurable `dynamic_capacity` (`DEFAULT_HEAP_SIZE = 64 MiB`). Because every memory module in `crates/solix-runtime/src/memory/` and `crates/solix-runtime/src/exceptions/unwinder.rs` compiles under `#![forbid(unsafe_code)]`, all guest pointer arithmetic, header decoding, and slot bounds checks are enforced through safe Rust slice indexing and explicit [`RuntimeError`](../errors/runtime_traps.md) traps rather than raw host pointers.

Every dynamic allocation is 8-byte aligned and prefixed by an 8-byte [`BlockHeader`](object_layout.md) that packs a 32-bit payload size, a 4-bit `BlockTag` classification, a 2-bit `GcColor` marker, and a 26-bit `ref_count` (`MAX_REF_COUNT = 0x03FF_FFFF` as the immortal sentinel). Assignments, argument passing, and scope exits maintain reference counts deterministically via [`arc`](arc.md) primitives (`inc_ref` and `dec_ref`), executing `~ClassName()` destructors synchronously on the exact instruction where the strong count reaches zero and draining nested object graphs iteratively through `release_worklist` to prevent host stack overflow. Non-owning `weak` fields are tracked separately by a lazily allocated `WeakTracker` using monotonic 64-bit generation tokens so dangling weak references yield `null` even after address reuse.

When cyclic object graphs prevent strong reference counts from reaching zero naturally, non-zero decrements on reference-bearing blocks buffer purple candidate roots for the synchronous Bacon-Rajan [`CycleCollector`](cycle_collector.md), which runs bounded trial deletion under `cycle_budget_us` and safely sequences destructors before physical reclamation. Freed blocks return immediately to O(1) `quick_lists` or the coalescing [`FreeListManager`](deallocator.md), while control-flow exits caused by `throw` rely on table-driven [`ExceptionHandlerEntry` unwinding](unwinding.md) to run `finally` blocks and release intermediate frame ARC locals deterministically.

> [!NOTE]
> For the end-to-end systems view linking memory management to bytecode dispatch, Cranelift JIT inline bump allocation, and the C-ABI native bridge, consult the [Runtime VM Architecture](../../../architecture/runtime.md).

## Memory Components

| Component | Purpose | Specification |
| :--- | :--- | :--- |
| **Virtual Heap** | Partitioned static + dynamic heap buffer, quick-lists, bump allocation, and `R0001` capacity enforcement | [Virtual Heap (`VirtualHeap`)](virtual_heap.md) |
| **Object Layout** | 8-byte alignment, 64-bit `BlockHeader` bitfield packing, `MAX_REF_COUNT`, `BlockTag`, and `GcColor` | [8-Byte `BlockHeader` & Object Memory Layout](object_layout.md) |
| **Deterministic ARC** | Immediate `inc_ref`/`dec_ref`, `~ClassName()` execution, `release_worklist`, and `weak` generation checks | [Deterministic Automatic Reference Counting (ARC)](arc.md) |
| **Free-List Deallocator** | 32-bin power-of-two `FreeListManager`, bidirectional coalescing, and shutdown `R0019` leak verification | [Segregated Free-List Deallocator & Leak Audit](deallocator.md) |
| **Cycle Collector** | Synchronous Bacon-Rajan purple-root trial deletion, `cycle_budget_us` slicing, and `E0341` config checks | [Synchronous Bacon-Rajan Cycle Collector](cycle_collector.md) |
| **Exception Unwinding** | Table-driven `ExceptionHandlerEntry` PC search, typed `catch` vtables, `finally`, and ARC frame drops | [Table-Driven Zero-Cost Exception Unwinding](unwinding.md) |

---

## References

### Uses / Redirects To
- [Virtual Heap (`VirtualHeap`)](virtual_heap.md) — Specifies the partitioned static and dynamic byte buffer, lazy commit growth, quick-lists, and `OutOfMemory` (`R0001`) enforcement.
- [8-Byte `BlockHeader` & Object Memory Layout](object_layout.md) — Specifies the 8-byte aligned payload layout, 64-bit `BlockHeader` bitfields, `BlockTag` variants, `GcColor` states, and `MAX_REF_COUNT` immortal sentinel.
- [Deterministic Automatic Reference Counting (ARC)](arc.md) — Specifies `inc_ref`, `dec_ref`, `release_reference` worklist traversal, immediate `~ClassName()` destructor invocation, and `WeakTracker` generation validation.
- [Segregated Free-List Deallocator & Leak Audit](deallocator.md) — Specifies `FreeListManager` O(1) bitmask bin lookup, block splitting, bidirectional neighbor coalescing, and `verify_clean_memory` (`R0019`) shutdown checks.
- [Synchronous Bacon-Rajan Cycle Collector](cycle_collector.md) — Specifies `MarkGray`, `Scan`, and `CollectWhite` trial deletion, destructor shielding in `collect_cycles`, and `cycle_budget_us` time slicing.
- [Table-Driven Zero-Cost Exception Unwinding](unwinding.md) — Specifies `find_matching_handler`, innermost-scope `ExceptionHandlerEntry` resolution, `try_ref_regs` RAII cleanup, and `R0014` uncaught exception traps.

### Used By / Referenced From
- [Runtime Index](../README.md) — Indexes the memory subsystem alongside loader, execution, FFI, embedding, and error specifications.
- [Runtime VM Architecture](../../../architecture/runtime.md) — Integrates `VirtualHeap`, ARC, cycle collection, and unwinding into the overall virtual machine execution model.
- [Memory & ARC Guide](../../../guide/07_memory_and_arc.md) — Introduces user-facing Solix ownership, `weak` fields, and deterministic destructors backed by these runtime contracts.
- [Error Handling Guide](../../../guide/08_error_handling.md) — Demonstrates `try`, `catch`, and `finally` control flow powered by the table-driven unwinder.
