# Cranelift `0.138` IR Translation & Optimizations

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/vm/jit/compiler.rs`](../../../../../crates/solix-runtime/src/vm/jit/compiler.rs) |
| **Last Verified** | `2026-12-12` |

## Summary

`compiler.rs` translates eligible Solix `CompiledFunction` bytecode into native machine code using Cranelift `0.138`'s `FunctionBuilder` API. Because Solix's interpreter operates on tagged 64-bit `Value` enums in a heap-backed `register_stack`, lowering directly to Cranelift SSA `Variable`s eliminates tag-dispatch overhead, unboxes `i32`, `i64`, `f64`, and `Ref` (`u32` heap offset) operands into host CPU registers, and enables hardware-native arithmetic, loop unrolling, and register allocation.

JIT `Ref` registers reserve bit `0x8000_0000` to distinguish function pointers from heap references. Consequently, the combined static and dynamic VM address space is capped at `0x8000_0000` bytes; `VirtualMachine::try_new` rejects larger heaps before allocation, ensuring every valid heap address has the tag bit clear.

Mechanically, `translate_function` builds basic blocks at every jump target and branch fallthrough, declares up to four typed Cranelift `Variable`s per virtual register in `VarTable` as dictated by `used_masks`, and emits IR for arithmetic, comparisons, control flow, field/array access, inline bump allocation, inline ARC reference counting, tail-recursion loops, and monomorphic virtual call guards. To preserve single-tagged-slot equivalence with the interpreter when a register is reused across types, every non-`Ref` or void write through `VarTable::def` clears the corresponding `(reg, RegType::Ref)` slot to `0` so any trailing `DecRef` on that register becomes a no-op. Across each basic block (and across the whole function when heap reallocation is impossible), `BlockOptState` caches `heap_ptr` and eliminates redundant null-reference traps.

> [!NOTE]
> Cranelift `0.138` requires explicit `MemFlagsData::new()` on memory loads/stores, `BlockArg::Value(...)` for block parameters, and signed/unsigned immediate variants (`iadd_imm_s`, `imul_imm_s`, `icmp_imm_s`, `band_imm_u`, `sshr_imm_u`, `ushr_imm_u`, `ishl_imm_u`).
>
> For `CallVirtual` / `CallInterface`, return-type inference requires consensus across all candidate overrides in `flat_vtables` / `flat_itables` (otherwise falling back to `RegType::Boxed`), `ReturnValue` lookahead requires `next.dst() == inst.call_dst()`, unmonomorphized `resolve_jit_ref` calls pass a null 7th `pic_slot_ptr` argument, and `osr_ret_types` encodes `bool` as `5` and void as `6` (keeping `4` exclusively for `RegType::Boxed`).

---

## C-ABI Signature & Register Unboxing

Every JIT-compiled function shares a uniform C-ABI signature: `(*mut JitContext, u64, u64, u64, u64) -> u64`. Parameter `0` is `ctx_ptr`, pointing to the caller's stack-allocated `JitContext` ([Slow-Path Bridge](slow_path_bridge.md)). Parameters `1..=4` carry up to four arguments as raw 64-bit words, and the return value is a single 64-bit word (`0` for void `Return` or `Value::Null`).

In the `fn_entry` block, each active parameter slot is unboxed from its `u64` ABI word into its inferred `RegType` Cranelift type: `RegType::I32` and `RegType::Ref` use `ireduce(types::I32, raw_arg)`, `RegType::I64` passes through as `types::I64`, and `RegType::F64` uses `bitcast(types::F64, MemFlagsData::new(), raw_arg)`. All other `(reg, reg_ty)` pairs marked in `used_masks` are initialized to typed zero (`0` or `0.0`). When returning or marshaling into a `u64` call slot, `encode_raw_word` widens `I32`/`Ref` via `uextend(types::I64, val)` and bitcasts `F64` to `I64`.

---

## Supported Opcodes & Arithmetic Lowering

`translate_function` lowers constants, scalar arithmetic, conversions, and structured control flow directly into Cranelift IR:

| Category | Solix Opcodes | Cranelift IR Lowering |
| :--- | :--- | :--- |
| **Constants** | `LoadI32`, `LoadI64`, `LoadBool`, `LoadNull`, `LoadF64`, `LoadConst` | Immediate scalars emit `iconst` (`LoadNull` -> `0i32`). `LoadF64`/`LoadConst` inline `Int64`/`Float64` from `const_pool` and cached `Value::Ref(addr)` from `const_pool_cache`, falling back to `solix_rt_load_const` on cache miss. |
| **Integer & Bitwise** | `AddI32`, `SubI32`, `MulI32`, `Band`, `Bor`, `Bxor`, `Shl`, `Shr` (`sshr`), `Lshr` (`ushr`), `NegI32`, `Bnot`, `Not`, `*I32Imm`, `*I64`, `AddI64Imm`, `AddBandI32` | Maps directly to native Cranelift integer instructions (`AddBandI32` fuses `(acc + val) & mask`). `DivI32` and `ModI32` emit an explicit `rhs == 0` guard calling `solix_rt_trap_div_zero` before `sdiv`/`srem`. |
| **Constant Modulo** | `ModI32Imm` | Divisor `0` traps via `solix_rt_trap_div_zero`; `1` and `-1` fold to `0`; positive powers of two use sign-adjusted bitmasking; all other divisors emit `smulhi` reciprocal multiplication via `signed_div_magic_i32`. |
| **Floating-Point & Conversions** | `AddF64`, `SubF64`, `MulF64`, `DivF64`, `ModF64`, `NegF64`, `*F64Imm`, `MulAddF64`, `ConvIToF`, `ConvFToI`, `CallSymbol("Math::sqrt" \| "sqrt")` | Executes natively in FP registers (`MulAddF64` -> `fmul` + `fadd`, `ModF64` -> `fdiv` + `trunc` + `fmul` + `fsub`, `ConvIToF` -> `fcvt_from_sint`, `ConvFToI` -> `fcvt_to_sint_sat`, `(F64) -> F64` `sqrt` -> Cranelift `sqrt`). |
| **Comparisons & Loops** | `Eq*`, `Neq*`, `Lt*`, `Lte*`, `Gt*`, `Gte*`, `JumpIf*`, `ForLoopI32` | Integer/float comparisons extend boolean results to `I32`; conditional jumps emit `brif`. `ForLoopI32` increments the loop index in `I32` and widens both operands via `sextend` to `I64` before comparing to prevent signed 32-bit overflow wraparound. |
| **Static & Extern Fast Paths** | `GetStatic`, `GetStaticDirect`, `GetStaticGlobal`, `SetStatic`, `SetStaticDirect`, `SetStaticGlobal`, `CallExtern`, `AllocObjectExtern` | Resolves `static_base_offset`, global static slots, cross-binary function IDs, and external class vtable/size metadata at JIT compile time, lowering directly to `CallDirect`, inline TLAB `AllocObject`, and `solix_rt_{get,set}_static_slot` without runtime quickening overhead. |

### Example Lowering: `ForLoopI32` (Overflow-Safe Loop Latch)

```text
; Solix bytecode: ForLoopI32 dst=r_idx, src1=r_bound, src2=rel_off, flags=(step_mode | cmp_mode)
v_step      = iconst.i32 1                      ; or use_var(step_reg) if (flags & 0x80) != 0
v_next_i32  = iadd v_cur_idx, v_step            ; update r_idx in 32-bit register
v_cur_i64   = sextend.i64 v_cur_idx             ; widen to i64 to prevent i32::MAX wraparound
v_step_i64  = sextend.i64 v_step
v_next_i64  = iadd v_cur_i64, v_step_i64
v_bound_i64 = sextend.i64 v_bound
v_keep      = icmp slt v_next_i64, v_bound_i64  ; or sle if (flags & 0x40) != 0
brif v_keep, block_target, block_fallthrough
```

---

## `BlockOptState`, `heap_ptr` Hoisting & Null-Check Elimination

Before lowering instructions, `function_can_reallocate_heap` scans the bytecode for any operation that may resize `vm.heap.buffer` or trigger object deallocation (`AllocObject`, `AllocArray`, `DecRef`, `Call*`, `Throw`, `SetField` on reference fields `field_tag == 12`, or `SetArray` with `RegType::Ref`). If none are present, `translate_function` loads `JitContext.heap_ptr` (offset `0`) once at function entry and hoists it across every basic block. Otherwise, `BlockOptState` caches `block_heap_base` per basic block and invalidates it after any heap-mutating operation (`Alloc*`, `DecRef`, `SetField` ref, `SetArray` ref, or calls).

`BlockOptState` also maintains a 128-bit `non_null_mask: u128` tracking registers `0..128` that have already passed a null check or been produced by `AllocObject`/`AllocArray`. `ensure_non_null` skips emitting `icmp_imm_s(Equal, obj, 0)` + `rt_trap_null` whenever the bit is set, and `reset_block` clears the mask at basic-block boundaries.

For single-entry, non-reallocating loops (outside exception-handler regions and OSR entry ranges), `analyze_hoistable_loop_arrays` identifies invariant unboxed `RegType::Ref` array registers (up to `8` per loop) that are never overwritten within the loop body and hoists `heap_ptr`, the trap-free heap address guard, and array header metadata (`is_arr_valid`, `arr_ptr`, `arr_len`, `elem_sz`, `elem_ty_tag_u`, and precomputed `is_4b_int` / `is_1b_arr` / `is_1b_bool` flags) into a dedicated preheader block reached only on non-backedge loop entries. `GetArray`, primitive `SetArray`, and `GetArrayJumpIfFalse`/`GetArrayJumpIfTrue` reuse those hoisted SSA values across iterations while preserving exact null, type, and out-of-bounds trap semantics.

---

## Inline Bump Allocation & Field/Array Access

For `AllocObject` and `AllocArray`, the JIT emits an inline bump-pointer fast path before falling back to `solix_rt_alloc_object` or `solix_rt_alloc_array`:

```text
AllocObject / AllocArray
  │
  ├─ compute required_block = 8 + align8(payload_size)  [AllocArray also checks raw_len >= 0 & <= u32::MAX]
  ├─ load bump_cursor (+0x20), bump_limit (+0x28) from JitContext
  │
  ├─── new_cursor <= bump_limit (FAST PATH) ──► commit bump_cursor, jit_alloc_count, jit_alloc_bytes
  │                                             write BlockHeader (@ +0) & vtable_id/array header (@ +8)
  │                                             yield Ref = static_size + cursor + 8 ──► merge_blk
  │
  └─── overflow / dirty region (SLOW PATH) ───► call solix_rt_alloc_object / solix_rt_alloc_array
                                                emit_trap_return_check (JitContext.has_trap) ──► merge_blk
```

1. **Size & Alignment:** `AllocObject` rounds `payload_size` up to an 8-byte boundary (`((payload_size + 7) & !7).max(8)`) plus an 8-byte `BlockHeader`. `AllocArray` computes `payload_size = len * elem_size + 8` (where `elem_size` is `8` for `type_tag >= 0x80`), aligns to 8 bytes, adds 8 bytes for `BlockHeader`, and additionally guards `raw_len >= 0` and `payload_size <= u32::MAX`.

2. **Bounds Check & Commit:** `AllocObject`, `AllocArray`, and `AllocTuple` load `bump_cursor` (`+0x20`) and `bump_limit` (`+0x28`) from `JitContext`, verify `new_cursor <= bump_limit`, update `bump_cursor`, `jit_alloc_count`, and `jit_alloc_bytes`, compute `block_ptr = heap_ptr + static_size + cursor`, write the `BlockHeader` (initial refcount `1`, `GcColor::Black`) and type-specific metadata (`vtable_id` for objects, length and `meta2` for arrays, element count and stride `16` for tuples), clear the allocated payload's bit in `freed_bits` via `emit_clear_freed_bit`, and yield `static_size + cursor + 8` as the `Ref` address.

3. **Slow Fallback:** If `new_cursor > bump_limit` (or `raw_len < 0` / overflow), control branches to `slow_blk`, invokes `solix_rt_alloc_object`, `solix_rt_alloc_array`, or `solix_rt_alloc_tuple`, checks `JitContext.has_trap` via `emit_trap_return_check`, and invalidates `BlockOptState`'s cached `heap_ptr`.

Typed scalar field operations (`GetFieldI32`, `GetFieldF64`, `SetFieldI32`, `SetFieldF64`, and non-reference `GetField`/`SetField`) emit direct `load`/`store` instructions at `heap_ptr + obj + field_off` after `ensure_non_null`, while reference writes (`SetField` with `field_tag == 12`) delegate to `solix_rt_set_field_ref` to preserve ARC barriers.

Similarly, `ArrayLength`, `GetArray`, and non-reference `SetArray` verify `BlockTag::ArrayRef` and unsigned bounds (`idx < arr_len`, trapping via `solix_rt_trap_oob` on failure) for 1-, 4-, and 8-byte elements, falling back to `solix_rt_get_array_slow` or `solix_rt_set_array_slow` for strings, boxed types, or reference elements. `jit_set_array_slow` retains new references before publishing, swaps 8-byte reference and boxed slots via `SharedHeapBuffer::atomic_swap_u64` in multithreaded mode, and releases `FLAG_MOVE`-transferred references on any validation or store error (`ArrayStoreMismatch`, `IndexOutOfBounds`, `TypeMismatch`). `EqString`/`NeqString` fast-path pointer equality, null checks, and inline length comparison at offset `-8` before calling `solix_rt_string_eq`.

---

## Inline ARC Fast Paths (`IncRef` / `DecRef`)

`IncRef` and `DecRef` avoid C-ABI call overhead on non-null, non-boundary reference counts:

```text
IncRef(addr)                                      DecRef(addr)
  ├─ addr == 0 ───────────────────► done_blk        ├─ addr == 0 ───────────────────► done_blk
  ├─ load word @ heap_ptr+addr-4                    ├─ load word @ heap_ptr+addr-4
  ├─ 1 <= rc < MAX_REF_COUNT-1                      ├─ 2 <= rc < MAX_REF_COUNT
  │    ──► clear GcColor, store word+1 (FAST)       │    AND cycle_collector_enabled == 0
  ├─ rc == MAX_REF_COUNT ─────────► done_blk        │    ──► store word-1 (FAST)
  └─ otherwise ──► call solix_rt_inc_ref (SLOW)     └─ otherwise ──► call solix_rt_dec_ref (SLOW)
                                                    (always opt_state.invalidate_heap() at done_blk)
```

- **`IncRef`:** If `addr == 0`, execution skips to `done_blk`. Otherwise, the JIT loads the 32-bit `tag_and_ref` word at `heap_ptr + addr - 4` and extracts `rc = word & MAX_REF_COUNT`. When `1 <= rc < MAX_REF_COUNT - 1` (checked via `(rc - 1) < (MAX_REF_COUNT - 2)`), the fast path clears the cycle-collector color bits (`word & 0xF3FF_FFFF`), adds `1`, and stores the word back. Immortal objects (`rc == MAX_REF_COUNT`) skip to `done_blk`; all other cases call `solix_rt_inc_ref`.

- **`DecRef`:** If `addr == 0`, execution skips to `done_blk`. Otherwise, the JIT checks `2 <= rc < MAX_REF_COUNT` (via `(rc - 2) < (MAX_REF_COUNT - 2)`) and verifies `JitContext.cycle_collector_enabled == 0` (`+0x41`). Only when both hold does it decrement `word` by `1` in-place; if `rc == 1`, `rc == MAX_REF_COUNT`, or the cycle collector is active, it delegates to `solix_rt_dec_ref` so purple-candidate buffering and recursive deallocation ([ARC](../../memory/arc.md), [Cycle Collector](../../memory/cycle_collector.md)) remain exact.

> [!WARNING]
> Because `DecRef` may invoke `rt_dec_ref` and trigger heap deallocation or cycle collection, `translate_function` always calls `opt_state.invalidate_heap()` after `DecRef`.

---

## Tail-Recursion Loops & Monomorphic VTable Guards

When `TailCallDirect` targets the current function (`self_clif_id`) with matching parameter count (`<= 4`) and matching `RegType`s, `translate_function` emits a zero-overhead tail loop: it evaluates the next arguments, overwrites the parameter `Variable`s, polls the safepoint flags via `emit_backedge_jump!`, and jumps directly to `body_entry_block` without growing the native call stack. Likewise, backward `GetArrayJumpIfFalse` and `GetArrayJumpIfTrue` branches route through `emit_cond_branch!` so all JIT backedges observe STW pauses and abort/interrupt flags. On `OpCode::Throw` or any runtime trap, JIT code branches to a per-function `unwind_blk` that invokes `solix_rt_dec_ref` on every live local slot in `reference_registers` before returning `0`, ensuring RAII guards (`WriteLock`/`ReadLock`) unlock or poison deterministically. Other compiled `CallDirect`/`TailCallDirect` targets and virtual/interface `call_indirect` targets wrap calls with `emit_jit_depth_enter` / `emit_jit_depth_leave` against `JitContext.call_depth` / `JitContext.max_call_depth` (trapping via `solix_rt_trap_stack_overflow` instead of overflowing the host OS stack), followed by `emit_trap_return_check`; uncompiled or native targets (`CallNativeDirect`, `CallSymbol`) emit `emit_slow_call_dispatch`.

For `CallVirtual` and `CallVirtualDirect`, if `monomorphic_call_caches` provides an `expected_vtable_id` whose target function is already compiled (`clif_id.is_some()`), `emit_virtual_or_interface_call` loads the receiver's `vtable_id` at `heap_ptr + obj + 0` and guards a direct Cranelift `call` on `actual_vt == expected_vtable_id`. On polymorphic sites (or for `CallInterface`), each call site owns a 4-entry lock-free `JitPicSlot` whose entries are published write-once with Release ordering inside `rt_resolve_jit_virtual_fn` / `rt_resolve_jit_interface_fn` and probed inline with Acquire `atomic_load`s before `call_indirect`, eliminating PIC thrashing and multithreaded torn reads. Auto-upgrading `CallDirect`/`CallExtern` sites also use Acquire/Release `atomic_load`/`atomic_store` on `JitPicSlot`. If more than 4 concrete classes hit a site, misses call `rt_resolve_jit_virtual_fn` / `rt_resolve_jit_interface_fn` without overwriting published entries, falling back to `rt_call_virtual_slow` / `rt_call_interface_slow` when the target is not yet JIT-compiled.

---

## Inline Synchronization Lowering (`Atomic<T>` & `Mutex<T>`)

Inside `OpCode::CallSymbol`, `try_emit_sync_call_symbol` intercepts monomorphized `Atomic<...>::native_*`, `Mutex<...>::native_*`, `ReadLock<...>::native_read_unlock`, and `WriteLock<...>::native_write_unlock` calls:

- **Primitive `Atomic<T>` (`bool`, `int8`–`int64`, `uint8`–`uint64`, `float32`, `float64`):** Emits Cranelift `atomic_load`, `atomic_store`, `atomic_cas`, and `atomic_rmw` directly on `heap_ptr + obj + 16` (with `bitcast` for floating-point types), bypassing `rt_call_symbol_slow`.
- **Reference `Atomic<T>` (`Class`, `string`, `Array`):** Emits an inline 32-bit `atomic_cas` (`0 -> 1`) spin-lock at `heap_ptr + obj + 8` (falling back to `solix_rt_acquire_spin_lock_slow` with `spin_loop` + `yield_now` when contended) guarding tagged `u64` reference reads/swaps at `+16` plus `solix_rt_inc_ref` / `solix_rt_dec_ref` ARC barriers.
- **Uncontended `Mutex<T>` Fast Paths:** `write_lock` emits `atomic_cas(&state, 0, WRITER_BIT)` + `owner_tid = JitContext.current_thread_id`; `read_lock` checks `(state & 0xE000_0000) == 0` and CAS-increments the reader count; `unlock` clears ownership/reader count when uncontended and falls back to `rt_call_symbol_slow` only when contended, poisoned, or waking parked waiters. All sync fast paths call `opt_state.invalidate_heap()`.

---

## References

### Uses / Redirects To
- [JIT Eligibility & Modes](eligibility.md) — Supplies `InferredFunctionTypes`, `used_masks`, and pre-compiled callee `FuncId`s.
- [JIT Slow-Path Bridge](slow_path_bridge.md) — Defines `JitContext` offsets and all `solix_rt_*` C-ABI helpers called from IR.
- [Object Layout](../../memory/object_layout.md) — Specifies `BlockHeader`, `vtable_id`, and `ArrayRef` header offsets read/written by inline paths.
- [ARC](../../memory/arc.md) — Defines `MAX_REF_COUNT`, immortal blocks, and reference-count invariants.
- [Cycle Collector](../../memory/cycle_collector.md) — Explains why `DecRef` falls back to `rt_dec_ref` when `cycle_collector_enabled != 0`.

### Used By / Referenced From
- [JIT Index](README.md) — Overview of the Cranelift JIT subsystem.
- [VM Built-in Intrinsics](../builtins.md) — References direct `fsqrt` lowering for `Math::sqrt` and `sqrt`.
