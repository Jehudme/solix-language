# JIT Slow-Path C-ABI Bridge (`JitContext`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/vm/jit/mod.rs`](../../../../../crates/solix-runtime/src/vm/jit/mod.rs), [`crates/solix-runtime/src/vm/engine.rs`](../../../../../crates/solix-runtime/src/vm/engine.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`JitContext` and its `extern "C"` runtime trampolines form the C-ABI bridge between Cranelift-compiled native machine code and the Rust `VirtualMachine`. Because JIT-compiled functions operate on unboxed CPU registers and manipulate `VirtualHeap`'s bump pointer directly without holding a Rust `&mut VirtualMachine` borrow across every instruction, any operation that may grow the heap, release an object graph, resolve a dynamic symbol, invoke an interpreted callee, or raise a runtime trap must cross back into Rust through a deterministic, synchronized boundary.

At the start of a JIT invocation (`try_invoke_jit` or `try_run_entry_jit`), the VM constructs a stack-allocated `#[repr(C)] struct JitContext` populated with the current heap base pointer, zeroed bump-allocator bounds, cycle-collector flag, and `vm_ptr`. Whenever JIT code takes a slow path (`solix_rt_*`), the trampoline commits any pending inline bump allocations back to `VirtualHeap` (`sync_to_vm`), executes the Rust VM operation, refreshes `JitContext` in case `vm.heap.buffer` reallocated (`refresh_heap`), and records any `VmTrap` in `pending_trap` with `has_trap = 1`.

> [!IMPORTANT]
> `crates/solix-runtime/src/vm/jit/mod.rs` enforces `#![deny(unsafe_op_in_unsafe_fn)]`. Every `extern "C"` trampoline documents its pointer-validity invariants (`ctx_ptr` on caller stack, `vm_ptr` live for the duration of the JIT call) and validates heap offsets before touching `vm.heap.buffer`.

---

## `JitContext` Layout & Heap Synchronization Protocol

`JitContext` is marked `#[repr(C)]` so Cranelift codegen can compute exact field offsets using `std::mem::offset_of!`:

| Field | Type | Role in JIT Execution |
| :--- | :--- | :--- |
| `heap_ptr` | `*mut u8` | Base pointer of `vm.heap.buffer` (offset `0`, loaded directly by `BlockOptState`) |
| `heap_len` | `usize` | Total byte length of `vm.heap.buffer` |
| `vm_ptr` | `*mut VirtualMachine` | Back-pointer to the active `VirtualMachine` instance |
| `static_size` | `usize` | Byte size of the static data region preceding the bump arena |
| `bump_cursor` | `usize` | Current bump-allocator offset relative to `static_size` |
| `bump_limit` | `usize` | Upper bound of the pre-zeroed bump region safe for inline JIT allocation |
| `jit_alloc_count` | `u64` | Number of inline JIT allocations performed since the last `sync_to_vm` |
| `jit_alloc_bytes` | `usize` | Total bytes bump-allocated inline since the last `sync_to_vm` |
| `has_trap` | `u8` | Non-zero (`1`) when a `VmTrap` has been raised and JIT execution must unwind |
| `cycle_collector_enabled` | `u8` | Mirrors `vm.cycle_collector_enabled` (`1` disables inline `DecRef` fast path) |
| `pending_trap` | `Option<VmTrap>` | Rust-side trap payload inspected by `try_invoke_jit` on return |

When `JitContext::from_vm(vm)` calls `refresh_heap(vm)`, it sets `bump_limit` to `vm.heap.buffer.len().saturating_sub(static_size)` **only** when `static_size + vm.heap.bump_cursor >= vm.heap.high_water_zeroed()`. If `bump_cursor` lies below `high_water_zeroed()`, `bump_limit` is clamped to `bump_cursor`, forcing allocations onto `rt_alloc_object` / `rt_alloc_array` so inline JIT allocation never skips zero-initialization on reused or dirty heap regions ([Virtual Heap](../../memory/virtual_heap.md)).

Before any slow-path helper touches `vm.heap`, it calls `ctx.sync_to_vm(vm)`, which invokes `vm.heap.commit_jit_bump(self.bump_cursor, self.jit_alloc_count, self.jit_alloc_bytes)` and zeroes `jit_alloc_count` and `jit_alloc_bytes`. After any operation that can resize `vm.heap.buffer` or advance `bump_cursor`, the trampoline calls `ctx.refresh_heap(vm)` so subsequent JIT instructions observe the updated `heap_ptr` and `bump_limit`.

---

## `solix_rt_*` Slow-Path Trampolines

`JitEngine::try_new` registers 20 `extern "C"` helper symbols with `JITBuilder` and declares their Cranelift signatures in `declare_runtime_symbols`:

- **Allocation & ARC:** `rt_alloc_object` and `rt_alloc_array` sync bump state, delegate to `alloc_object_trap` / `alloc_array_trap` (validating `array_len >= 0` first), and refresh the heap. `rt_inc_ref` delegates to `inc_ref_inline`. `rt_dec_ref` validates `8 <= addr <= vm.heap.buffer.len()`, decrements refcounts in-place when `1 < rc < MAX_REF_COUNT` (pushing purple candidates via `vm.push_purple_candidate_cold` if cycle collection is enabled on reference-bearing tags), and invokes `vm.release_reference_cold(addr)` when `rc == 1`.
- **Static, Constant & Heap Fallbacks:** `rt_get_static` and `rt_set_static` read/write 64-bit static slots via `vm.heap`. `rt_load_const` converts `vm.const_pool_cache[binary_id][pool_idx]` into raw 64-bit JIT bits. `rt_set_field_ref`, `rt_get_array_slow`, and `rt_set_array_slow` sync the heap and delegate to `vm.jit_set_field_ref`, `vm.jit_get_array_slow`, and `vm.jit_set_array_slow` for ARC write barriers, string indexing, and polymorphic arrays. `rt_string_eq` performs fast pointer/null checks followed by `vm.heap.read_string` UTF-8 comparison.
- **Calls & Dynamic Resolution:** `rt_call_slow`, `rt_call_symbol_slow`, `rt_call_virtual_slow`, and `rt_call_interface_slow` marshal up to four `u64` arguments onto `vm.register_stack` via `marshal_jit_args` using a 2-bit-per-argument `arg_types_mask`, resolve the target (`vm.jit_resolve_symbol_call`, `vm.jit_resolve_virtual`, `vm.jit_resolve_interface`), and invoke `dispatch_func_from_jit_slow`. That dispatcher attempts `try_invoke_jit` if the callee is itself JIT-eligible, or falls back to `vm.dispatch_call_slow` + `vm.run_fast_trap::<false, false>(base_depth)`. `finish_jit_slow_return` converts `vm.last_return_value` into raw JIT bits, truncates `vm.register_stack`, and refreshes the heap. Separately, `rt_resolve_jit_virtual_fn` and `rt_resolve_jit_interface_fn` resolve vtable/itable slots and call `resolve_jit_target_ptr` to return a compiled `*const u8` pointer for `call_indirect` (or null to trigger the slow call path).
- **Trap Helpers:** `rt_trap_null`, `rt_trap_div_zero`, and `rt_trap_oob` call `ctx.set_trap(...)`, setting `has_trap = 1` and storing `VmTrap::null_reference()`, `VmTrap::divide_by_zero()`, or `VmTrap::index_out_of_bounds(idx, len)`.

> [!CAUTION]
> Every JIT call site that invokes a `solix_rt_*` helper or another JIT function emits `emit_trap_return_check`, loading `JitContext.has_trap` and returning `0` immediately when non-zero. Without this check, a trapped callee would continue executing stale instructions in the caller.

---

## Entry Dispatch, Trap Propagation & `VmTelemetry`

Both `try_invoke_jit` (used at call instructions) and `try_run_entry_jit` (used when entering top-level `call_frames`) marshal arguments via `value_to_jit_bits`, invoke the transmuted `unsafe extern "C" fn(*mut JitContext, u64, u64, u64, u64) -> u64`, and immediately call `jit_ctx.sync_to_vm(vm)` upon return. If `vm.halted` is set, execution returns `Some(Ok(()))`. If `jit_ctx.has_trap != 0`, `try_invoke_jit` extracts `pending_trap` and returns `Some(Err(trap))` to [Interpreter Dispatch](../interpreter.md) for stack unwinding ([Unwinding](../../memory/unwinding.md)). Otherwise, `jit_bits_to_value` reconstructs the return `Value` and writes it to `caller_dst` (or `vm.last_return_value` when `caller_dst == u16::MAX`).

`VirtualMachine::telemetry()` ([Interpreter Dispatch](../interpreter.md)) exposes JIT compilation metrics via `VmTelemetry::jit_compiled_functions` (populated from `JitEngine.compiled_count`) and `VmTelemetry::jit_compile_time_ns` (accumulated from `Instant::now()` elapsed nanoseconds across `ensure_compiled` runs), reporting `(0, 0)` when `jit_engine` was never initialized or JIT is disabled at compile time.

---

## References

### Uses / Redirects To
- [JIT Eligibility & Modes](eligibility.md) — Governs `try_invoke_jit` mode checks and `resolve_jit_target_ptr` thresholds.
- [Cranelift Codegen](codegen.md) — Emits inline bump allocations, `emit_trap_return_check`, and calls to `solix_rt_*` trampolines.
- [Virtual Heap](../../memory/virtual_heap.md) — Implements `commit_jit_bump` and `high_water_zeroed()` invariants.
- [Runtime Traps](../../errors/runtime_traps.md) — Defines `VmTrap` variants propagated through `JitContext.pending_trap`.
- [Native Registry](../native_registry.md) — Queried by `vm.jit_resolve_symbol_call` during `rt_call_symbol_slow`.

### Used By / Referenced From
- [JIT Index](README.md) — Overview of the Cranelift JIT subsystem.
- [Interpreter Dispatch](../interpreter.md) — Calls `try_invoke_jit` / `try_run_entry_jit` and reads `VmTelemetry`.
- [VM Built-in Intrinsics](../builtins.md) — Invoked from JIT code via `rt_call_slow` and `rt_call_symbol_slow`.
