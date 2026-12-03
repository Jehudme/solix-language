# Segregated Free-List Deallocator & Leak Audit

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/memory/deallocator.rs`](../../../../crates/solix-runtime/src/memory/deallocator.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Once [`VirtualHeap`](virtual_heap.md) exhausts its monotonic bump pointer and flushes its small-block `quick_lists`, dynamic allocation and reclamation are governed by `FreeListManager` in `crates/solix-runtime/src/memory/deallocator.rs`. Written under `#![forbid(unsafe_code)]`, `FreeListManager` tracks every unallocated dynamic byte range using two synchronized structures: a `BTreeMap<usize, usize>` (`free_by_offset`) for address-ordered neighbor coalescing and 32 power-of-two `size_bins` indexed by an O(1) `u32` bitmask (`non_empty_bins`).

Beyond runtime reuse of freed blocks, `FreeListManager` serves as the structural oracle for Solix's strict shutdown memory audit (`VirtualHeap::verify_clean_memory`). When a VM terminates under leak auditing, every interned constant-pool string is released first, all `quick_lists` and remaining bump space are flushed into `FreeListManager`, and the deallocator verifies that zero guest objects remain live and that the entire dynamic heap has coalesced back into a single contiguous free chunk at offset `0`.

> [!WARNING]
> If any dynamic allocation remains unfreed at shutdown—or if free blocks fail to coalesce into a single `total_capacity` span—`verify_clean_memory` fails with `RuntimeError::MemoryLeak` ([`R0019`](../errors/runtime_traps.md)), printing the leaked block addresses, tags, and sizes.

## Segregated Size-Class Bins & O(1) Bitmask Lookup

`FreeListManager` partitions free blocks into `NUM_SIZE_BINS = 32` power-of-two buckets covering block sizes from `MIN_SPLIT_FRAGMENT = 16` bytes (`bin 0`, representing `[16..32)` bytes) up to `>= 32 GiB` (`bin 31`). The helper `bin_index_for_size(size)` clamps inputs below `16` up to `16` and computes `floor_log2(clamped).saturating_sub(4)` in constant time using `usize::leading_zeros()`, clamping the result to `31`.

```text
Bin Index:    0        1        2        3             31
Size Range: [16..32) [32..64) [64..128) [128..256) ... [>= 32 GiB)
non_empty_bins (u32 bitmask): bit k == 1 iff size_bins[k] is non-empty
```

When `FreeListManager::allocate(required_size)` is called, it computes `start_bin = bin_index_for_size(required_size)`. First, if bit `start_bin` is set in `non_empty_bins`, it scans `size_bins[start_bin]` for the smallest block with `cand_size >= required_size`, returning early on an exact match. If no block in `start_bin` fits, it masks out lower bits (`non_empty_bins & (!0u32 << (start_bin + 1))`) and uses `trailing_zeros()` to jump directly in O(1) time to the smallest non-empty larger bin, popping its last `(offset, size)` entry.

## Block Splitting & Bidirectional Coalescing

After selecting `(offset, best_size)` and removing it from both `free_by_offset` and `size_bins`, `allocate` checks whether `best_size >= required_size + MIN_SPLIT_FRAGMENT` (`16` bytes, corresponding to an 8-byte [`BlockHeader`](object_layout.md) plus one 8-byte aligned word). If the remainder meets or exceeds `16` bytes, `allocate` splits the block, re-inserting `(offset + required_size, best_size - required_size)` back into the free list; otherwise, it hands over the entire `best_size` block to prevent tiny unallocatable fragments.

On `FreeListManager::deallocate(offset, size)`, the manager performs immediate bidirectional neighbor coalescing using `free_by_offset`:

1. **Left-Neighbor Coalesce:** It queries `free_by_offset.range(..offset).next_back()` to inspect the immediately preceding free chunk. If `prev_offset + prev_size == offset`, the left neighbor is removed from both indexes, `offset` shifts back to `prev_offset`, and `size` grows by `prev_size`.
2. **Right-Neighbor Coalesce:** It computes `next_offset = offset + size` and checks `free_by_offset.get(&next_offset)`. If present, the right neighbor is removed from both indexes and `size` grows by `next_size`.
3. **Re-Insertion:** The merged `(offset, size)` span is inserted into `free_by_offset` and the appropriate `size_bins` bucket, setting its bit in `non_empty_bins`.

## Shutdown Leak Verification (`R0019`)

When a VM session finishes and invokes `Vm::verify_clean_memory`, the VM first deallocates all `interned_string_addrs` (constant-pool strings that carry `MAX_REF_COUNT` during execution) and then delegates to `VirtualHeap::verify_clean_memory`. If `active_live_objects > 0`, `VirtualHeap` walks the bump region from offset `0` to `bump_cursor` to format a diagnostic report listing every live block's virtual address, `BlockTag`, payload size, and total block size, returning `RuntimeError::MemoryLeak` (`R0019`).

If `active_live_objects == 0`, `VirtualHeap` flushes all 32 `quick_lists` and any un-bumped remainder `[bump_cursor .. dynamic_capacity)` into `FreeListManager` and calls `FreeListManager::is_fully_coalesced()`. This check passes if and only if `free_by_offset.len() == 1` and `free_by_offset.get(&0) == Some(&total_capacity)`, guaranteeing zero internal or external heap leaks and zero unmerged fragmentation.

---

## References

### Uses / Redirects To
- [Virtual Heap (`VirtualHeap`)](virtual_heap.md) — Owns `FreeListManager`, flushes `quick_lists` into it when the bump region fills, and invokes `verify_clean_memory`.
- [8-Byte `BlockHeader` & Object Memory Layout](object_layout.md) — Establishes the 8-byte header and 8-byte minimum payload alignment that define `MIN_SPLIT_FRAGMENT = 16`.
- [Runtime Traps](../errors/runtime_traps.md) — Documents `MemoryLeak` (`R0019`) raised when live objects or uncoalesced fragments remain at shutdown.

### Used By / Referenced From
- [Memory & ARC Management Index](README.md) — Indexes `FreeListManager` as the Tier 3 reclamation and coalescing layer.
- [Deterministic Automatic Reference Counting (ARC)](arc.md) — Returns freed blocks larger than 256 bytes to `FreeListManager` when strong reference counts hit zero.
