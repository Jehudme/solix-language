# Virtual Heap (`VirtualHeap`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/memory/heap.rs`](../../../../crates/solix-runtime/src/memory/heap.rs) |
| **Last Verified** | `2026-12-12` |

## Summary

`VirtualHeap` provides the contiguous, byte-addressed virtual memory space for a Solix VM instance, isolating guest allocations from host Rust pointers. Every guest object, string, array, tuple, and closure is addressed by a 32-bit unsigned byte offset (`u32`) into `VirtualHeap::buffer` rather than a raw host address, ensuring that null (`0`) and out-of-bounds references are caught deterministically before touching host memory. `heap.rs` enforces `#![forbid(unsafe_code)]`; the fixed-address `SharedHeapBuffer` storage boundary isolates the necessary `UnsafeCell` and pointer operations in `shared_buffer.rs`.

Physically, `VirtualHeap` partitions `buffer` into two adjacent regions: an immutable-size static partition at `[0 .. static_size)` reserved for global slots, followed by a dynamic heap partition of `dynamic_capacity` bytes (`DEFAULT_HEAP_SIZE = 64 MiB` in `RuntimeOptions`). `SharedHeapBuffer` allocates both its fixed-length backing store and its lock-free `freed_bits` bitmap (`1` bit per 8-byte aligned address) via zero-initialized OS allocations (`vec![0u8; ...]` / `vec![0u64; ...]`), keeping untouched pages demand-paged rather than faulting them into RSS at startup; worker heap handles share that allocation, so cached interpreter and JIT base pointers remain stable. Allocations route through a three-tier hierarchy: O(1) intrusive `quick_lists` for small freed blocks up to 256 bytes, a fast monotonic `bump_cursor` over thread-local allocation buffers (TLABs), and the coalescing [`FreeListManager`](deallocator.md) once the available bump regions are exhausted.

> [!IMPORTANT]
> Any dynamic allocation whose aligned block size exceeds `dynamic_capacity` or cannot be satisfied after flushing `quick_lists` to `FreeListManager` traps immediately with `RuntimeError::OutOfMemory` ([`R0001`](../errors/runtime_traps.md)) without corrupting existing heap state.

The combined static and dynamic address space must not exceed `0x8000_0000` bytes. The JIT reserves the high bit of 32-bit reference registers to distinguish function pointers from heap addresses; `VirtualMachine::try_new` rejects larger configurations with `OutOfMemory` before allocating the heap.

## Memory-Safety Boundary & Address Space Partitioning

The public heap operations validate guest addresses and sizes before accessing storage. `SharedHeapBuffer` deliberately does not implement `DerefMut`: cloned worker heaps must not be able to create overlapping `&mut [u8]` slices over the same backing allocation. Internal range writes use bounds-checked copy/fill operations in `shared_buffer.rs`, without constructing mutable Rust slices; callers must preserve exclusive TLAB ownership or synchronize accesses to shared ranges. Atomic ARC header views validate the full offset-plus-width range without overflowing before checking alignment. The static partition occupies bytes `0` through `static_size - 1`, where `static_size` is `align_up(static_slots as usize * 8)` so every static variable occupies an 8-byte aligned slot. Static slots are accessed through `read_static_u64` and `write_static_u64`, which validate the slot and raise `RuntimeError::InvalidStaticOffset` on out-of-range indices. Calling `reserve_static_partition` replaces the backing buffer and resets dynamic allocation cursors and quick-lists before program execution begins.

Dynamic heap blocks live at `[static_size .. static_size + dynamic_capacity)`. Within this region, every payload address `payload_addr` points immediately after its 8-byte [`BlockHeader`](object_layout.md), so valid dynamic payload addresses satisfy `payload_addr >= static_size + HEADER_SIZE` and `payload_addr <= buffer.len()`. Passing `0` or an address outside that range to `read_header`, `write_header`, `deallocate`, or scalar accessors (`read_u8`, `read_u16`, `read_u32`, `read_u64`, `read_bytes`, `read_string`) traps with `RuntimeError::NullReferenceAccess`.

> [!NOTE]
> `VirtualHeap` itself forbids `unsafe`. The JIT receives the fixed base pointer from `SharedHeapBuffer` and emits inline bump-allocation fast paths; `commit_jit_bump` reconciles those allocations with heap accounting.

## Three-Tier Allocation Hierarchy & Fixed Capacity

When `allocate(payload_size, tag)` is invoked, `VirtualHeap` computes `aligned_payload = align_up(payload_size).max(ALIGNMENT)` and `required_block_size = HEADER_SIZE + aligned_payload`. If `required_block_size > self.dynamic_capacity`, allocation fails immediately with `RuntimeError::OutOfMemory`. Otherwise, the allocator attempts three tiers in order of speed:

1. **Tier 1 — O(1) Intrusive `quick_lists` (`<= 256` bytes):** `VirtualHeap` maintains `[u32; 32]` singly linked intrusive heads covering total block sizes from `8` bytes (`class_index = 0`) through `256` bytes (`class_index = 31`) in 8-byte increments. If `required_block_size <= 256` and `quick_lists[(required_block_size / 8) - 1] != 0`, the head payload address is popped, its first 4 payload bytes are read as the next free node, the new `BlockHeader` (`ref_count = 1`) is written, and the payload bytes are zeroed.
2. **Tier 2 — Monotonic `bump_cursor` within a TLAB:** If no quick-list block matches and the thread-local bump cursor has enough space, the allocator advances within its TLAB. TLABs are carved from the fixed dynamic region and provide disjoint ranges for worker allocations; reused slabs and reclaimed blocks are explicitly zeroed before reuse.
3. **Tier 3 — `FreeListManager` Fallback:** When a TLAB cannot satisfy an allocation, `VirtualHeap` returns its unused tail to `FreeListManager`, flushes quick-lists as needed, and delegates to `allocate_from_free_list`. If `FreeListManager::allocate` returns `None`, `VirtualHeap` returns `RuntimeError::OutOfMemory` ([`R0001`](../errors/runtime_traps.md)).

## Deallocation Paths & Weak Generation Tracking

Deallocation is available through three specialized entry points depending on caller invariants. Standard ARC release invokes `deallocate(payload_addr)`, which verifies `header.ref_count > 0`, invalidates any weak tracking state, overwrites the header with `BlockTag::Raw` and `ref_count = 0`, and pushes blocks `<= 256` bytes onto `quick_lists` (storing the previous head in the first 4 payload bytes) or returns larger blocks to [`FreeListManager`](deallocator.md). Plain-old-data objects (`BlockTag::ObjectPod`) use the `#[inline(always)]` `deallocate_pod_fast(payload_addr, size)` fast path when their reference count reaches zero, bypassing destructor and reference-field scans. The [cycle collector](cycle_collector.md) calls `force_deallocate(payload_addr)` to sweep confirmed cyclic garbage whose `ref_count` is already `0` without triggering `NullReferenceAccess`.

`VirtualHeap` also owns `weak_tracker: Option<Box<WeakTracker>>`, which remains `None` until the first `weak` field write executes, avoiding hash-map overhead for programs that never use weak references. On `record_weak_slot(owner_addr, slot_addr, target_addr)`, `WeakTracker` assigns a monotonic 64-bit generation token (`next_generation`) per live target address and records `(target_addr, generation)` for `slot_addr` alongside `slots_by_owner`. When any block is freed, `invalidate_weak_on_free_cold` removes its `live_targets` entry and clears any weak slots owned by that freed block. Subsequent reads call `validate_weak_slot`, returning `false` if the target was freed or its address was reused with a newer generation token.

## Telemetry & JIT Synchronization

`VirtualHeap` maintains exact accounting counters exposed via `telemetry() -> HeapTelemetry`: `current_allocated_bytes`, `peak_allocated_bytes`, `total_allocations_count`, `total_deallocations_count`, and `active_live_objects`. When the Cranelift JIT allocates directly via inline bump-pointer codegen, it calls `commit_jit_bump(ctx_tlab_epoch, new_bump_cursor, alloc_count, alloc_bytes)` at safepoints or exits to advance `bump_cursor` (only when `ctx_tlab_epoch` matches the active `tlab_epoch` and `new_bump_cursor <= tlab_limit`), raise `high_water_zeroed`, and synchronize all telemetry counters without per-allocation Rust calls.

---

## References

### Uses / Redirects To
- [8-Byte `BlockHeader` & Object Memory Layout](object_layout.md) — Defines `HEADER_SIZE`, `ALIGNMENT`, `BlockTag`, and `BlockHeader` serialization read and written by `VirtualHeap`.
- [Segregated Free-List Deallocator & Leak Audit](deallocator.md) — Specifies `FreeListManager` used as the Tier 3 fallback allocator and shutdown `verify_clean_memory` target.
- [Deterministic Automatic Reference Counting (ARC)](arc.md) — Details how `deallocate`, `deallocate_pod_fast`, and `WeakTracker` slot validation integrate with ARC reference mutations.
- [Runtime Traps](../errors/runtime_traps.md) — Documents `OutOfMemory` (`R0001`), `NullReferenceAccess`, `InvalidStaticOffset`, and `MemoryLeak` (`R0019`) runtime traps.

### Used By / Referenced From
- [Memory & ARC Management Index](README.md) — Lists `VirtualHeap` as the foundational storage layer of the runtime memory subsystem.
- [Runtime VM Architecture](../../../architecture/runtime.md) — Describes how `VirtualHeap` interacts with interpreter frames, JIT inline allocation, and VM shutdown verification.
