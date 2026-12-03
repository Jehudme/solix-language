# Cranelift `0.138` IR Translation & Optimizations

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/vm/jit/compiler.rs`](../../../../../crates/solix-runtime/src/vm/jit/compiler.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`compiler.rs` translates eligible Solix `CompiledFunction` bytecode into native machine code using Cranelift `0.138`'s `FunctionBuilder` API. Because Solix's interpreter operates on tagged 64-bit `Value` enums in a heap-backed `register_stack`, lowering directly to Cranelift SSA `Variable`s eliminates tag-dispatch overhead, unboxes `i32`, `i64`, `f64`, and `Ref` (`u32` heap offset) operands into host CPU registers, and enables hardware-native arithmetic, loop unrolling, and register allocation.

Mechanically, `translate_function` builds basic blocks at every jump target and branch fallthrough, declares up to four typed Cranelift `Variable`s per virtual register as dictated by `used_masks`, and emits IR for arithmetic, comparisons, control flow, field/array access, inline bump allocation, inline ARC reference counting, tail-recursion loops, and monomorphic virtual call guards. Across each basic block (and across the whole function when heap reallocation is impossible), `BlockOptState` caches `heap_ptr` and eliminates redundant null-reference traps.

> [!NOTE]
> Cranelift `0.138` requires explicit `MemFlagsData::new()` on memory loads/stores, `BlockArg::Value(...)` for block parameters, and signed/unsigned immediate variants (`iadd_imm_s`, `imul_imm_s`, `icmp_imm_s`, `band_imm_u`, `sshr_imm_u`, `ushr_imm_u`, `ishl_imm_u`).

---

## C-ABI Signature & Register Unboxing

Every JIT-compiled function shares a uniform C-ABI signature: `(*mut JitContext, u64, u64, u64, u64) -> u64`. Parameter `0` is `ctx_ptr`, pointing to the caller's stack-allocated `JitContext` ([Slow-Path Bridge](slow_path_bridge.md)). Parameters `1..=4` carry up to four arguments as raw 64-bit words, and the return value is a single 64-bit word (`0` for void `Return` or `Value::Null`).

In the `fn_entry` block, each active parameter slot is unboxed from its `u64` ABI word into its inferred `RegType` Cranelift type: `RegType::I32` and `RegType::Ref` use `ireduce(types::I32, raw_arg)`, `RegType::I64` passes through as `types::I64`, and `RegType::F64` uses `bitcast(types::F64, MemFlagsData::new(), raw_arg)`. All other `(reg, reg_ty)` pairs marked in `used_masks` are initialized to typed zero (`0` or `0.0`). When returning or marshaling into a `u64` call slot, `encode_raw_word` widens `I32`/`Ref` via `uextend(types::I64, val)` and bitcasts `F64` to `I64`.

---

## Supported Opcodes & Arithmetic Lowering

`translate_function` lowers constants, scalar arithmetic, conversions, and structured control flow directly into Cranelift IR:

- **Constants (`LoadI32`, `LoadI64`, `LoadBool`, `LoadNull`, `LoadF64`, `LoadConst`):** Immediate integers and booleans emit `iconst`; `LoadNull` emits `0i32`. `LoadF64` and `LoadConst` inline `ConstantPoolValue::Int64` and `Float64` directly from `const_pool`, and inline `Value::Ref(addr)` from `const_pool_cache`, falling back to `rt_load_const` only when a pool entry is not pre-cached.
- **Integer & Bitwise Operations:** `AddI32`, `SubI32`, `MulI32`, `Band`, `Bor`, `Bxor`, `Shl`, `Shr` (`sshr`), `Lshr` (`ushr`), `NegI32`, `Bnot`, `Not`, `AddI32Imm`, `SubI32Imm`, `MulI32Imm`, `AddI64`, `SubI64`, `MulI64`, `AddI64Imm`, and `AddBandI32` (fused `(acc + val) & mask`) map directly to Cranelift integer instructions. `DivI32` and `ModI32` emit an explicit `rhs == 0` guard that calls `rt_trap_div_zero` and returns `0` before executing `sdiv` or `srem`.
- **Constant-Divisor Modulo (`ModI32Imm`):** Divisors `0` trap via `rt_trap_div_zero`; `1` and `-1` fold to `0`; positive powers of two use sign-adjusted bitmasking; and all other non-zero constants emit `smulhi` reciprocal multiplication using `signed_div_magic_i32`.
- **Floating-Point & Conversions:** `AddF64`, `SubF64`, `MulF64`, `DivF64`, `NegF64`, `AddF64Imm`, `SubF64Imm`, `MulF64Imm`, `MulAddF64` (`fmul` + `fadd`), `ConvIToF` (`fcvt_from_sint`), and `ConvFToI` (`fcvt_to_sint_sat`) execute natively in FP registers. `CallSymbol` targeting `"Math::sqrt"` or `"sqrt"` with `(F64) -> F64` lowers directly to Cranelift `sqrt`.
- **Comparisons & Loops:** Integer (`EqI32`, `NeqI32`, `LtI32`, `LteI32`, `GtI32`, `GteI32`, `EqBool`, `NeqBool`) and float (`EqF64`, `NeqF64`, `LtF64`, `LteF64`, `GtF64`, `GteF64`) comparisons extend their boolean result to `I32`. Conditional jumps (`JumpIfTrue`, `JumpIfFalse`, `JumpIfI32Imm`, `JumpIf*I32`, `JumpIf*F64`) emit `brif`. `ForLoopI32` increments the loop index in `I32` and performs the bound comparison in sign-extended `I64` (`sextend`) to prevent signed 32-bit overflow wraparound.

---

## `BlockOptState`, `heap_ptr` Hoisting & Null-Check Elimination

Before lowering instructions, `function_can_reallocate_heap` scans the bytecode for any operation that may resize `vm.heap.buffer` or trigger object deallocation (`AllocObject`, `AllocArray`, `DecRef`, `Call*`, `Throw`, `SetField` on reference fields `field_tag == 12`, or `SetArray` with `RegType::Ref`). If none are present, `translate_function` loads `JitContext.heap_ptr` (offset `0`) once at function entry and hoists it across every basic block. Otherwise, `BlockOptState` caches `block_heap_base` per basic block and invalidates it after any heap-mutating operation (`Alloc*`, `DecRef`, `SetField` ref, `SetArray` ref, or calls).

`BlockOptState` also maintains a 128-bit `non_null_mask: u128` tracking registers `0..128` that have already passed a null check or been produced by `AllocObject`/`AllocArray`. `ensure_non_null` skips emitting `icmp_imm_s(Equal, obj, 0)` + `rt_trap_null` whenever the bit is set, and `reset_block` clears the mask at basic-block boundaries.

---

## Inline Bump Allocation & Field/Array Access

For `AllocObject` and `AllocArray`, the JIT emits an inline bump-pointer fast path before falling back to `rt_alloc_object` or `rt_alloc_array`:

1. **Size & Alignment:** `AllocObject` rounds `payload_size` up to an 8-byte boundary (`((payload_size + 7) & !7).max(8)`) plus an 8-byte `BlockHeader`. `AllocArray` computes `payload_size = len * elem_size + 8` (where `elem_size` is `8` for `type_tag >= 0x80`), aligns to 8 bytes, adds 8 bytes for `BlockHeader`, and additionally guards `raw_len >= 0` and `payload_size <= u32::MAX`.
2. **Bounds Check & Commit:** Both opcodes load `bump_cursor` and `bump_limit` from `JitContext`, verify `new_cursor <= bump_limit`, update `bump_cursor`, `jit_alloc_count`, and `jit_alloc_bytes`, compute `block_ptr = heap_ptr + static_size + cursor`, write the `BlockHeader` (initial refcount `1`, `GcColor::Black`) and either `vtable_id` (`+8`) or `ArrayRef` length (`+8`) and `meta2` (`+12`), and yield `static_size + cursor + 8` as the `Ref` address.
3. **Slow Fallback:** If `new_cursor > bump_limit` (or `raw_len < 0` / overflow), control branches to `slow_blk`, invokes `rt_alloc_object` or `rt_alloc_array`, checks `JitContext.has_trap` via `emit_trap_return_check`, and invalidates `BlockOptState`'s cached `heap_ptr`.

Typed scalar field operations (`GetFieldI32`, `GetFieldF64`, `SetFieldI32`, `SetFieldF64`, and non-reference `GetField`/`SetField`) emit direct `load`/`store` instructions at `heap_ptr + obj + field_off` after `ensure_non_null`. Reference writes (`SetField` with `field_tag == 12`) delegate to `rt_set_field_ref` to preserve ARC barriers. Similarly, `ArrayLength`, `GetArray`, and non-reference `SetArray` verify `BlockTag::ArrayRef` and unsigned bounds (`idx < arr_len`, trapping via `rt_trap_oob` on failure) for 1-, 4-, and 8-byte elements, falling back to `rt_get_array_slow` or `rt_set_array_slow` for strings, boxed types, or reference elements. `EqString`/`NeqString` fast-path pointer equality, null checks, and inline length comparison at offset `-8` before calling `rt_string_eq`.

---

## Inline ARC Fast Paths (`IncRef` / `DecRef`)

`IncRef` and `DecRef` avoid C-ABI call overhead on non-null, non-boundary reference counts:

- **`IncRef`:** If `addr == 0`, execution skips to `done_blk`. Otherwise, the JIT loads the 32-bit `tag_and_ref` word at `heap_ptr + addr - 4` and extracts `rc = word & MAX_REF_COUNT`. When `1 <= rc < MAX_REF_COUNT - 1` (checked via `(rc - 1) < (MAX_REF_COUNT - 2)`), the fast path clears the cycle-collector color bits (`word & 0xF3FF_FFFF`), adds `1`, and stores the word back. Immortal objects (`rc == MAX_REF_COUNT`) skip to `done_blk`; all other cases call `rt_inc_ref`.
- **`DecRef`:** If `addr == 0`, execution skips to `done_blk`. Otherwise, the JIT checks `2 <= rc < MAX_REF_COUNT` (via `(rc - 2) < (MAX_REF_COUNT - 2)`) and verifies `JitContext.cycle_collector_enabled == 0`. Only when both hold does it decrement `word` by `1` in-place; if `rc == 1`, `rc == MAX_REF_COUNT`, or the cycle collector is active, it delegates to `rt_dec_ref` so purple-candidate buffering and recursive deallocation ([ARC](../../memory/arc.md), [Cycle Collector](../../memory/cycle_collector.md)) remain exact.

> [!WARNING]
> Because `DecRef` may invoke `rt_dec_ref` and trigger heap deallocation or cycle collection, `translate_function` always calls `opt_state.invalidate_heap()` after `DecRef`.

---

## Tail-Recursion Loops & Monomorphic VTable Guards

When `TailCallDirect` targets the current function (`self_clif_id`) with matching parameter count (`<= 4`) and matching `RegType`s, `translate_function` emits a zero-overhead tail loop: it evaluates the next arguments, overwrites the parameter `Variable`s, and jumps directly to `body_entry_block` without growing the native call stack. Other compiled `CallDirect`/`TailCallDirect` targets emit direct Cranelift `call` instructions followed by `emit_trap_return_check`, while uncompiled or native targets (`CallNativeDirect`, `CallSymbol`) emit `emit_slow_call_dispatch`.

For `CallVirtual` and `CallVirtualDirect`, if `monomorphic_call_caches` provides an `expected_vtable_id` whose target function is already compiled (`clif_id.is_some()`), `emit_virtual_or_interface_call` loads the receiver's `vtable_id` at `heap_ptr + obj + 0` and guards a direct Cranelift `call` on `actual_vt == expected_vtable_id`. On a cache miss (or for `CallInterface`), execution branches to `resolve_blk`, calls `rt_resolve_jit_virtual_fn` or `rt_resolve_jit_interface_fn`, performs `call_indirect` if a non-null JIT function pointer is returned, or falls back to `rt_call_virtual_slow` / `rt_call_interface_slow`.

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
