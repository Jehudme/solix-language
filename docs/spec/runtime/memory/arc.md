# Deterministic Automatic Reference Counting (ARC)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/memory/arc.rs`](../../../../crates/solix-runtime/src/memory/arc.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Solix manages heap object lifetimes through deterministic Automatic Reference Counting (ARC), reclaiming memory and executing `~ClassName()` destructors at the exact instruction where the final strong reference disappears. Unlike tracing garbage collectors that defer cleanup to unpredictable background pauses, ARC guarantees RAII resource semantics for files, sockets, locks, and custom classes across both normal returns and [exception unwinding](unwinding.md).

Primitive retain and release operations live in `crates/solix-runtime/src/memory/arc.rs` (`inc_ref` and `dec_ref`) under `#![forbid(unsafe_code)]`, while cascading destruction, destructor execution, and cycle-root suspecting are orchestrated iteratively by `Vm::release_reference` in `crates/solix-runtime/src/vm/engine.rs`. To avoid blowing the host Rust call stack when freeing deeply nested linked lists or trees, `Vm::release_reference` drains child references using a reusable `release_worklist: Vec<u32>` rather than recursive calls.

> [!IMPORTANT]
> Every `inc_ref` and `dec_ref` treats `payload_addr == 0` (`null`) as a safe no-op returning `0`, and leaves immortal blocks (`ref_count == MAX_REF_COUNT`) untouched so constant-pool strings never incur deallocation or cycle-collection overhead.

## Primitive `inc_ref` / `dec_ref` & `release_worklist` Cascade

`arc::inc_ref(heap, payload_addr)` reads the 8-byte [`BlockHeader`](object_layout.md), calls `BlockHeader::inc_ref()` (trapping with `TypeMismatch` if a mortal count would overflow `MAX_REF_COUNT`), and writes the updated header back to [`VirtualHeap`](virtual_heap.md). `arc::dec_ref(heap, payload_addr)` decrements `ref_count` by 1 and writes the header back whenever `new_rc > 0`; when `new_rc == 0`, the caller is responsible for full destruction and deallocation.

In the VM execution engine, strong releases invoke `Vm::release_reference(addr)`. Rather than allocating a fresh vector on every release, `Vm::release_reference` takes ownership of `self.release_worklist` (preallocated with capacity `64`), clears it, pushes `addr`, and loops until empty before restoring the buffer to `self.release_worklist`. For each popped `current_addr`:

1. If `ref_count == MAX_REF_COUNT`, the block is immortal and skipped.
2. If `ref_count > 1`, `ref_count` is decremented by 1. If `cycle_collector_enabled` is true, `can_contain_references(header.tag)` holds, and `header.color != GcColor::Purple`, the block is painted `GcColor::Purple` and appended to `purple_buffer`. If `purple_buffer.len() >= cycle_threshold`, `self.collect_cycles()` runs synchronously before continuing.
3. If `ref_count == 1` (reaching `0`), the block is ready for immediate reclamation. If `header.tag == BlockTag::ObjectPod`, `VirtualHeap::deallocate_pod_fast` frees the block inline without scanning fields or consulting class metadata.

## Deterministic `~ClassName()` Destructors & Re-Entrancy Guard

When a `BlockTag::Object` reaches `ref_count == 0`, `Vm::release_reference` reads the 32-bit `vtable_id` at `current_addr` and queries `context.get_class_by_vtable_id(vtable_id)` for `destructor_id` and `reference_field_offsets`. If the class defines a custom `~ClassName()` destructor, `current_addr` is inserted into `self.active_destructors: HashSet<u32>` before pushing a VM frame for `destructor_id` with `Value::Ref(current_addr)` as `this` and executing `self.run_loop(target_depth)`.

> [!WARNING]
> Inserting `current_addr` into `active_destructors` prevents re-entrant destruction if code inside `~ClassName()` temporarily retains and releases `this`, or if a synchronous cycle collection triggers while the destructor is still running.

If the destructor traps or throws an uncaught error, `current_addr` is removed from `active_destructors`, `release_worklist` is cleared and restored, and the error propagates cleanly. Once `~ClassName()` completes, `Vm::release_reference` pushes all non-zero `Value::Ref` child addresses from `reference_field_offsets` onto `release_worklist` and calls `self.heap.deallocate(current_addr)` before removing `current_addr` from `active_destructors`. For non-object reference containers (`BlockTag::ArrayRef`, `BlockTag::Tuple`, and `BlockTag::Closure`), their element or capture slots are similarly pushed onto `release_worklist` prior to `deallocate`.

```text
release_reference(root_addr)  ──►  take self.release_worklist, push(root_addr)
  │
  └── while let Some(addr) = worklist.pop()
        ├─ rc == MAX_REF_COUNT ──────────────────────────────► skip (immortal)
        ├─ rc > 1 ──► rc -= 1 ──► [CC enabled & ref-bearing?] ► paint Purple, push purple_buffer
        └─ rc == 1 (hit 0):
             ├─ ObjectPod ───────────────────────────────────► deallocate_pod_fast(addr)
             ├─ addr in active_destructors ──────────────────► skip (re-entrancy guard!)
             └─ Object (with ~ClassName()) / Container:
                  1. active_destructors.insert(addr)          [if destructor exists]
                  2. run ~ClassName(this = addr)              [on trap: remove guard & restore worklist]
                  3. push non-zero child Value::Ref addresses onto release_worklist (iterative, no host recursion)
                  4. heap.deallocate(addr)  +  active_destructors.remove(addr)
```

## Non-Owning `weak` Fields & `FLAG_WEAK` Generation Checks

To break ownership cycles deterministically without relying solely on the cycle collector, Solix supports `weak` object fields ([`weak` modifier](../../language/modifiers/weak.md)). At the bytecode level, field instructions carry `solix_common::bytecode::instruction::FLAG_WEAK` (`1`) in their flags byte. Writing to a `weak` field bypasses `inc_ref` on the target object and registers the slot in `VirtualHeap::record_weak_slot(owner_addr, slot_addr, target_addr)`.

`WeakTracker` assigns each live target address a unique, non-zero 64-bit generation counter (`next_generation`, wrapping safely with `.max(1)`). Reading a `weak` field invokes `VirtualHeap::validate_weak_slot(slot_addr, raw_target_addr)`. If the target object has already been freed—or even if its heap address was immediately recycled for a newly allocated object with a different generation token—`validate_weak_slot` returns `false`, clears the stale slot metadata, and the VM materializes `Value::Null` instead of a dangling reference.

```text
Weak Write (FLAG_WEAK):  owner.weak_field = target (addr = 0x0200)
  ├─ live_targets[0x0200]    := gen 42  (assigned from monotonic 64-bit next_generation, >= 1)
  └─ slot_generations[slot]  := (0x0200, gen 42)   [no inc_ref on target]

Case A — Live Weak Read (validate_weak_slot(slot, 0x0200)):
  slot_generations[slot] == (0x0200, 42)
  AND live_targets[0x0200] == Some(42)
  AND header(0x0200).tag != Raw && ref_count > 0  ──► VALID  ──► returns Value::Ref(0x0200)

Case B — Freed Target or Recycled Address (ABA Prevention):
  1. Target at 0x0200 freed     ──► invalidate_weak_on_free_cold removes live_targets[0x0200]
  2. (Optional) New object allocated at same 0x0200 ──► receives fresh gen 43 (or absent from live_targets)
  3. Weak read checks live_targets[0x0200] != Some(42) ──► MISMATCH
     ──► clears slot_generations[slot] ──► returns Value::Null (no dangling pointer)
```

## Multithreaded JIT `IncRef` / `DecRef` Guard

In Cranelift-compiled functions, `OpCode::IncRef` and `OpCode::DecRef` check `JitContext::is_multithreaded_ptr` before using the inline non-atomic header-word fast path. Once `VirtualHeap::enable_multithreading()` sets the flag, JIT code branches directly to `rt_inc_ref` / `rt_dec_ref`, ensuring all reference-count updates across threads go through `SharedHeapBuffer::atomic_inc_ref` and `atomic_dec_ref`.

---

## References

### Uses / Redirects To
- [Virtual Heap (`VirtualHeap`)](virtual_heap.md) — Provides `allocate`, `deallocate`, `deallocate_pod_fast`, `record_weak_slot`, and `validate_weak_slot`.
- [8-Byte `BlockHeader` & Object Memory Layout](object_layout.md) — Defines `ref_count`, `MAX_REF_COUNT`, `GcColor`, and `BlockTag::ObjectPod`.
- [Synchronous Bacon-Rajan Cycle Collector](cycle_collector.md) — Handles non-zero decrements buffered as `Purple` candidate roots when `purple_buffer` reaches `cycle_threshold`.
- [Weak Modifier](../../language/modifiers/weak.md) — Specifies the surface Solix `weak` field syntax and compile-time rules that emit `FLAG_WEAK`.
- [Destructor Declaration](../../language/statements/declarations/destructor.md) — Specifies `~ClassName()` language semantics invoked synchronously when `ref_count` hits zero.

### Used By / Referenced From
- [Memory & ARC Management Index](README.md) — Summarizes deterministic ARC within the runtime memory subsystem.
- [Table-Driven Zero-Cost Exception Unwinding](unwinding.md) — Calls `release_reference` on `try_ref_regs` and `reference_registers` during stack unwinding.
