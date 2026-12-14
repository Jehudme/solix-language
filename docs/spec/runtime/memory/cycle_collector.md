# Synchronous Bacon-Rajan Cycle Collector

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/memory/cycle_collector.rs`](../../../../crates/solix-runtime/src/memory/cycle_collector.rs) |
| **Last Verified** | `2026-12-10` |

## Summary

While [deterministic ARC](arc.md) reclaims acyclic object graphs immediately when their reference count reaches zero, self-referential or mutually referencing strong graphs keep each member's `ref_count >= 1` even after becoming unreachable from live stack frames and globals. To reclaim these cycles without continuously scanning the entire heap, Solix integrates a synchronous Bacon-Rajan (2001) trial-deletion cycle collector in `crates/solix-runtime/src/memory/cycle_collector.rs` under `#![forbid(unsafe_code)]`.

Whenever a reference-bearing block (`BlockTag::Object`, `ArrayRef`, `Tuple`, or `Closure`) has its reference count decremented to a non-zero value, it is painted `GcColor::Purple` and pushed onto `purple_buffer` as a potential cycle root. Collection runs synchronously when `purple_buffer.len() >= cycle_threshold`, or through the C-ABI export `solix_vm_collect_cycles`, executing bounded three-phase trial deletion (`MarkGray`, `Scan`, `CollectWhite`) under an optional microsecond budget (`cycle_budget_us`).

> [!IMPORTANT]
> Cycle collector parameters—including `cycle_threshold` and `--cycle-budget-us`—are validated at startup and configuration boundaries; invalid values raise [`E0341`](../errors/cycle_config.md). When a run exceeds `cycle_budget_us`, remaining suspect roots are deferred cleanly rather than violating latency bounds.

## Purple-Root Suspecting & Outgoing Reference Extraction

Suspecting happens inline inside `Vm::release_reference` (and `CycleCollector::suspect_candidate` in standalone collector instances). Only blocks whose [`BlockTag`](object_layout.md) satisfies `can_contain_references(tag)`, whose `GcColor` is not already `GcColor::Purple`, and whose address is not already recorded in `purple_seen` are buffered, preventing primitive arrays, strings, POD objects, and repeated `IncRef`/`DecRef` cycles on hot shared objects from flooding `purple_buffer`. When a bounded run defers roots back into `purple_buffer`, `deferred_cycle_watermark` raises the auto-trigger threshold so subsequent decrements do not immediately spin on the same deferred roots.

To traverse object graphs without a global type-map scanner, `get_outgoing_references(heap, context, address)` extracts child pointers per `BlockTag`:
- **`BlockTag::Object`:** Reads `vtable_id` at `address` and iterates `class_item.reference_field_offsets`, collecting non-zero `Value::Ref` pointers.
- **`BlockTag::ArrayRef`:** Reads `element_count` and checks `element_type_tag` / `element_byte_size == 8` to collect non-zero element pointers starting at `address + 8`.
- **`BlockTag::Tuple` & `BlockTag::Closure`:** Reads `tuple_item_count` (or `captured_variable_count` at `address + 4`) and decodes 16-byte `(tag, payload)` slots starting at `address + 8` via `Value::from_tagged_parts`.

Immortal blocks (`ref_count == MAX_REF_COUNT`) and `Raw`/scalar blocks return an empty vector immediately.

## Three-Phase Trial Deletion (`MarkGray`, `Scan`, `CollectWhite`)

`collect_cycles_deferred` filters `purple_buffer` for valid candidate roots (`color == GcColor::Purple`, `ref_count > 0`, `can_contain_references(tag)`, and not present in `active_destructors`), immediately sweeping any stray `Black` zero-ref blocks via `force_deallocate`. It then executes the three Bacon-Rajan phases iteratively using explicit worklists:

```text
  [Purple Root] --(MarkGray)--> [Gray] (trial-decrement internal edges)
                                   |
                    +--------------+--------------+
                    |                             |
             (ref_count > 0)               (ref_count == 0)
                    |                             |
                    v                             v
             [ScanBlack -> Black]          [Scan -> White]
           (restore trial edges)        (confirmed cyclic garbage)
                                                  |
                                                  v
                                        [CollectWhite -> Black]
                                      (destructors + force_deallocate)
```

1. **`MarkGray` (`mark_gray_tracked`):** Pops each `Purple` root, paints reachable non-`Gray` nodes `GcColor::Gray`, and decrements each child's `ref_count` by `1` (unless `MAX_REF_COUNT` or `0`), recording the exact `(parent_address, child_address)` edge count in `trial_decrements`.
2. **`Scan` (`scan_tracked`):** Traverses `Gray` subgraphs. Any node whose `ref_count > 0` after subtracting internal edges must still be reachable from an external live reference; `scan_black_tracked` repaints it and its reachable descendants `GcColor::Black` and restores only the exact edges logged in `trial_decrements` (never latching `MAX_REF_COUNT - 1` into `MAX_REF_COUNT`). Any `Gray` node with `ref_count == 0` is painted `GcColor::White`.
3. **`CollectWhite` (`collect_white_addresses`):** Gathers all `White` nodes into `reclaimed_addresses`, resetting their `GcColor` to `Black` and deduplicating via `freed_addresses: HashSet<u32>`.

## Destructor Shielding & Microsecond Budget Slicing

Before iterating `valid_roots`, `collect_cycles_deferred` checks `collection_start_time.elapsed().as_micros() as u64 >= budget_limit` whenever `cycle_budget_us` is configured (`--cycle-budget-us`). If the budget is exhausted, remaining roots are pushed into `deferred_roots`, emitted with `[W0340]` diagnostic logging, and returned to `purple_buffer` for the next collection cycle.

In multithreaded VMs (`heap.is_multithreaded()`), `Vm::collect_cycles` serializes collectors via `ThreadManager::begin_stw_pause` / `end_stw_pause`, sets `BIT_STW_PAUSE` on alive peer threads, and waits for active VM execution to park. Thread admission is gated for the duration of a pause, and active native callbacks count as running work because their host APIs can access the heap. If any worker cannot park within 250 ms, the collector ends the incomplete pause and defers the cycle pass without removing roots from `purple_buffer`; it never traces or frees the graph while a worker may still mutate it. Collection also skips the non-atomic zero-refcount `force_deallocate` shortcut because `atomic_dec_ref` already assigns deallocation ownership to the thread that decrements `ref_count` to `0`.

When `Vm::collect_cycles` receives `CollectedCycleBatch`, it inspects each address in `reclaimed_addresses` for a `BlockTag::Object` with a custom `~ClassName()` destructor (`destructor_id`). If no destructors exist, every block is freed immediately via `VirtualHeap::force_deallocate`. If at least one cyclic object defines a destructor, the VM shields the entire batch before running any guest code:
1. Any trial-decremented edge from a reclaimed cyclic parent to a surviving external child (`!reclaimed_set.contains(child_addr)`) has its `ref_count` restored so destructors inspecting external fields see valid counts.
2. Every block in `reclaimed_addresses` is painted `Black`, given `ref_count = 1` if currently `0`, and inserted into `active_destructors` so a destructor cannot trigger recursive collection or premature deallocation of cycle peers.
3. Each `destructor_id` executes synchronously via `push_frame` + `run_loop`.
4. After all destructors complete, external children referenced by the cycle are released via `Vm::release_reference`, `active_destructors` entries are removed, and every block in `reclaimed_addresses` is reclaimed with `VirtualHeap::force_deallocate`.

---

## References

### Uses / Redirects To
- [8-Byte `BlockHeader` & Object Memory Layout](object_layout.md) — Defines the 2-bit `GcColor` (`Black`, `Gray`, `White`, `Purple`) and `can_contain_references` tag predicate.
- [Deterministic Automatic Reference Counting (ARC)](arc.md) — Buffers `Purple` candidate roots on non-zero decrements and invokes `collect_cycles` at `cycle_threshold`.
- [Virtual Heap (`VirtualHeap`)](virtual_heap.md) — Provides `force_deallocate` to sweep confirmed cyclic garbage whose `ref_count` is zero.
- [Cycle Config Error](../errors/cycle_config.md) — Specifies `E0341` validation errors for invalid cycle-collector thresholds or microsecond budgets.
- [Runtime Traps](../errors/runtime_traps.md) — Documents runtime traps raised if destructor execution or heap validation fails during collection.

### Used By / Referenced From
- [Memory & ARC Management Index](README.md) — Indexes the synchronous Bacon-Rajan cycle collector within the runtime memory subsystem.
- [C-ABI Native Bridge](../ffi/c_sdk.md) — Exports `solix_vm_collect_cycles` so native host extensions can trigger bounded cycle collection.
