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

`JitContext` is marked `#[repr(C)]` so Cranelift codegen can compute exact field offsets using `std::mem::offset_of!`. On 64-bit JIT targets (`x86_64` and `aarch64`), `size_of::<JitContext>() == 80` bytes (including 6 bytes of alignment padding at `+0x42..+0x47` before `pending_trap`):

| Offset (64-bit) | Field | Type | Role in JIT Execution |
| :--- | :--- | :--- | :--- |
| `+0x00` (`0`) | `heap_ptr` | `*mut u8` | Base pointer of `vm.heap.buffer` (loaded directly by `BlockOptState`) |
| `+0x08` (`8`) | `heap_len` | `usize` | Total byte length of `vm.heap.buffer` |
| `+0x10` (`16`) | `vm_ptr` | `*mut VirtualMachine` | Back-pointer to the active `VirtualMachine` instance |
| `+0x18` (`24`) | `static_size` | `usize` | Byte size of the static data region preceding the bump arena |
| `+0x20` (`32`) | `bump_cursor` | `usize` | Current bump-allocator offset relative to `static_size` |
| `+0x28` (`40`) | `bump_limit` | `usize` | Upper bound of the pre-zeroed bump region safe for inline JIT allocation |
| `+0x30` (`48`) | `jit_alloc_count` | `u64` | Number of inline JIT allocations performed since the last `sync_to_vm` |
| `+0x38` (`56`) | `jit_alloc_bytes` | `usize` | Total bytes bump-allocated inline since the last `sync_to_vm` |
| `+0x40` (`64`) | `has_trap` | `u8` | Non-zero (`1`) when a `VmTrap` has been raised and JIT execution must unwind |
| `+0x41` (`65`) | `cycle_collector_enabled` | `u8` | Mirrors `vm.cycle_collector_enabled` (`1` disables inline `DecRef` fast path) |
| `+0x48` (`72`) | `current_thread_id` | `u64` | Active guest `VmThreadHandle.thread_id` read by inline `Mutex` fast paths |
| `+0x50` (`80`) | `is_multithreaded_ptr` | `*const u8` | Points to `VirtualHeap` multithreaded flag checked by inline ARC barriers |
| `+0x58` (`88`) | `c_vm_context_ptr` | `*mut c_void` | Lazily allocated `SolixVmContext*` handed to unboxed `extern "C"` natives |
| `+0x60` (`96`) | `call_depth` | `u32` | Active direct/indirect JIT call depth incremented by `emit_jit_depth_enter` |
| `+0x64` (`100`) | `max_call_depth` | `u32` | Configured `max_call_stack_depth` enforced before recursive JIT calls |
| `+0x68` (`104`) | `pending_trap` | `Option<VmTrap>` | Niche-optimized Rust trap payload (`Box<RuntimeError>`) inspected by `try_invoke_jit` on return |

When `JitContext::from_vm(vm)` calls `refresh_heap(vm)`, it sets `bump_limit` to `vm.heap.buffer.len().saturating_sub(static_size)` **only** when `static_size + vm.heap.bump_cursor >= vm.heap.high_water_zeroed()`. If `bump_cursor` lies below `high_water_zeroed()`, `bump_limit` is clamped to `bump_cursor`, forcing allocations onto `rt_alloc_object` / `rt_alloc_array` so inline JIT allocation never skips zero-initialization on reused or dirty heap regions ([Virtual Heap](../../memory/virtual_heap.md)).

Before any slow-path helper touches `vm.heap`, it calls `ctx.sync_to_vm(vm)`, which invokes `vm.heap.commit_jit_bump(self.bump_cursor, self.jit_alloc_count, self.jit_alloc_bytes)` and zeroes `jit_alloc_count` and `jit_alloc_bytes`. After any operation that can resize `vm.heap.buffer` or advance `bump_cursor`, the trampoline calls `ctx.refresh_heap(vm)` so subsequent JIT instructions observe the updated `heap_ptr` and `bump_limit`.

---

## `solix_rt_*` Slow-Path Trampolines (20)

`JitEngine::try_new` registers 20 `extern "C"` helper symbols with `JITBuilder` and declares their Cranelift signatures in `declare_runtime_symbols`. Every trampoline receives `ctx_ptr: *mut JitContext` as parameter `0`:

| Symbol | C-ABI Signature (`extern "C"`) | Behavior Summary |
| :--- | :--- | :--- |
| `solix_rt_alloc_object` | `(*mut JitContext, vtable_id: u32, size: u32, is_pod: u8) -> u32` | Syncs bump state, delegates to `alloc_object_trap` (`ObjectPod` if `is_pod != 0`), refreshes heap, returns payload address (`0` on trap). |
| `solix_rt_alloc_array` | `(*mut JitContext, array_len: i32, elem_size: u32, type_tag: u32, vtable_id: u32) -> u32` | Syncs bump state, traps `IndexOutOfBounds` if `array_len < 0`, delegates to `alloc_array_trap`, refreshes heap. |
| `solix_rt_inc_ref` | `(*mut JitContext, addr: u32)` | No-op for `addr == 0`; delegates to `inc_ref_inline` and records any overflow trap. |
| `solix_rt_dec_ref` | `(*mut JitContext, addr: u32)` | Validates `8 <= addr <= heap_len`; decrements in-place when `1 < rc < MAX_REF_COUNT` (pushing purple candidates via `push_purple_candidate_cold`), or syncs and calls `release_reference_cold(addr)` when `rc == 1`. |
| `solix_rt_get_static` | `(*mut JitContext, abs_offset: u32) -> u64` | Reads a 64-bit static slot via `vm.heap.read_u64(abs_offset)`; sets trap and returns `0` on error. |
| `solix_rt_set_static` | `(*mut JitContext, abs_offset: u32, raw_val: u64)` | Writes a 64-bit static slot via `vm.heap.write_u64(abs_offset, raw_val)`. |
| `solix_rt_load_const` | `(*mut JitContext, binary_id: u32, pool_idx: u32) -> u64` | Converts `vm.const_pool_cache[binary_id][pool_idx]` into raw 64-bit JIT register bits. |
| `solix_rt_call_slow` | `(*mut JitContext, func_id: u32, args_ptr: *const u64, arg_count: u32, out_ptr: *mut u64, arg_types_mask: u32, ret_type_code: u32) -> u8` | Syncs heap, marshals args onto `register_stack` using 2-bit-per-arg `arg_types_mask`, dispatches `func_id` via JIT or interpreter (`dispatch_func_from_jit_slow`), writes `*out_ptr`, refreshes heap; returns `1` on trap/halt, `0` on success. |
| `solix_rt_call_symbol_slow` | `(*mut JitContext, binary_id: u32, sym_idx: u32, args_ptr: *const u64, arg_count: u32, out_ptr: *mut u64, arg_types_mask: u32, ret_type_code: u32) -> u8` | Same marshaling protocol as `solix_rt_call_slow`, resolving target via `vm.jit_resolve_symbol_call` (handling builtins and dynamic symbols). |
| `solix_rt_call_virtual_slow` | `(*mut JitContext, raw_target: u32, args_ptr: *const u64, arg_count: u32, out_ptr: *mut u64, arg_types_mask: u32, ret_type_code: u32) -> u8` | Marshals receiver + args, resolves vtable slot via `vm.jit_resolve_virtual(obj_addr, raw_target as u16)`, and dispatches via `dispatch_func_from_jit_slow`. |
| `solix_rt_call_interface_slow` | `(*mut JitContext, target: u32, args_ptr: *const u64, arg_count: u32, out_ptr: *mut u64, arg_types_mask: u32, ret_type_code: u32) -> u8` | Marshals receiver + args, resolves itable slot via `vm.jit_resolve_interface(obj_addr, target as u16)`, and dispatches via `dispatch_func_from_jit_slow`. |
| `solix_rt_resolve_jit_virtual_fn` | `(*mut JitContext, obj_addr: u32, raw_target: u32, arg_count: u32) -> *const u8` | Resolves vtable target and returns a compiled JIT code pointer via `resolve_jit_target_ptr` for `call_indirect` (or null to fall back to `solix_rt_call_virtual_slow`). |
| `solix_rt_resolve_jit_interface_fn` | `(*mut JitContext, obj_addr: u32, target: u32, arg_count: u32) -> *const u8` | Resolves itable target and returns a compiled JIT code pointer via `resolve_jit_target_ptr` for `call_indirect` (or null to fall back to `solix_rt_call_interface_slow`). |
| `solix_rt_set_field_ref` | `(*mut JitContext, obj_addr: u32, offset: u32, new_addr: u32, is_move: u8)` | Syncs heap, runs `vm.jit_set_field_ref` to enforce ARC retain/release write barriers (or ownership transfer when `is_move != 0`), refreshes heap. |
| `solix_rt_get_array_slow` | `(*mut JitContext, arr_addr: u32, index_i64: i64, expected_ty_code: u32) -> u64` | Delegates to `vm.jit_get_array_slow` for strings, boxed types, or reference arrays and converts the element into raw 64-bit JIT bits. |
| `solix_rt_set_array_slow` | `(*mut JitContext, arr_addr: u32, index_i64: i64, raw_val: u64, val_ty_code: u32, is_move: u8)` | Syncs heap, reconstructs `Value`, delegates to `vm.jit_set_array_slow` (covariant checks, ARC barriers, and purple candidate registration preserving the full `tag_and_ref` header word), refreshes heap. |
| `solix_rt_string_eq` | `(*mut JitContext, left_addr: u32, right_addr: u32) -> u8` | Fast-paths pointer equality and null checks, then compares UTF-8 bytes via `vm.heap.read_string`; returns `1` if equal, `0` otherwise. |
| `solix_rt_trap_null` | `(*mut JitContext)` | Sets `has_trap = 1` and stores `VmTrap::null_reference()` in `pending_trap`. |
| `solix_rt_trap_div_zero` | `(*mut JitContext)` | Sets `has_trap = 1` and stores `VmTrap::divide_by_zero()` in `pending_trap`. |
| `solix_rt_trap_oob` | `(*mut JitContext, idx: i64, len: usize)` | Sets `has_trap = 1` and stores `VmTrap::index_out_of_bounds(idx, len)` in `pending_trap`. |
| `solix_rt_trap_stack_overflow` | `(*mut JitContext)` | Syncs bump state, sets `has_trap = 1`, and stores `RuntimeError::StackOverflow` when `JitContext.call_depth >= max_call_depth`. |

> [!CAUTION]
> Every JIT call site that invokes a `solix_rt_*` helper or another JIT function emits `emit_trap_return_check`, loading `JitContext.has_trap` and returning `0` immediately when non-zero. Without this check, a trapped callee would continue executing stale instructions in the caller.

---

## Entry Dispatch, Trap Propagation & `VmTelemetry`

Both `try_invoke_jit` (used at call instructions) and `try_run_entry_jit` (used when entering top-level `call_frames`) marshal arguments via `value_to_jit_bits`, invoke the transmuted `unsafe extern "C" fn(*mut JitContext, u64, u64, u64, u64) -> u64`, and immediately call `jit_ctx.sync_to_vm(vm)` upon return. If `vm.halted` is set, execution returns `Some(Ok(()))`. If `jit_ctx.has_trap != 0`, `try_invoke_jit` extracts `pending_trap` and returns `Some(Err(trap))` to [Interpreter Dispatch](../interpreter.md) for stack unwinding ([Unwinding](../../memory/unwinding.md)). Otherwise, `jit_bits_to_value` reconstructs the return `Value` and writes it to `caller_dst` (or `vm.last_return_value` when `caller_dst == u16::MAX`).

`VirtualMachine::telemetry()` ([Interpreter Dispatch](../interpreter.md)) exposes JIT compilation metrics via `VmTelemetry::jit_compiled_functions` (populated from `JitEngine.compiled_count`), `VmTelemetry::jit_compile_time_ns` (accumulated from `Instant::now()` elapsed nanoseconds across `ensure_compiled` runs), and `VmTelemetry::jit_unsupported_functions` (populated from `JitEngine.unsupported_count`, incremented once per function when it transitions to `JitCompileState::Unsupported`), reporting `(0, 0, 0)` when `jit_engine` was never initialized or JIT is disabled at compile time.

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
