# Virtual Machine Lifecycle (`VirtualMachine`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/vm/engine.rs`](../../../../crates/solix-runtime/src/vm/engine.rs), [`crates/solix-runtime/src/vm/mod.rs`](../../../../crates/solix-runtime/src/vm/mod.rs) |
| **Last Verified** | `2026-12-10` |

## Summary

`VirtualMachine` is the stateful register-based execution coordinator that owns a verified [`RuntimeContext`](runtime_context.md), a byte-addressed [`VirtualHeap`](../memory/virtual_heap.md), the contiguous `register_stack` and `call_frames` activation stack, static slot storage, constant-pool string interns, inline call caches, and an optional Cranelift JIT engine. Host applications construct it via `VirtualMachine::try_new(context)` (or `new_initialized(context)` to run `@init` initializers eagerly), drive execution through `execute()`, `run()`, or reusable `invoke_entry(symbol, args)` calls, inspect live metrics via `telemetry()`, and release static references deterministically through `shutdown()` and `Drop`.

Unlike `options.rs` and `context.rs`, `vm/engine.rs` operates under `#![deny(unsafe_op_in_unsafe_fn)]` rather than `#![forbid(unsafe_code)]` because it maintains `FunctionCodeSpan` raw instruction pointers (`*const Instruction`) and `unsafe impl Send`/`Sync` bounds for hot-loop dispatch. Soundness rests on the invariant that `RuntimeContext.all_functions` instruction buffers are never reallocated once a `VirtualMachine` is built, and any in-place instruction quickening via `patch_instruction` requires `&mut self` and refreshes `FunctionCodeSpan::inst_ptr` immediately.

> [!IMPORTANT]
> Embedders that reuse a single `VirtualMachine` across multiple `invoke_entry` calls share `static_slots` and `heap` state across invocations. Module `@init` functions execute at most once (guarded by `statics_initialized`), and static object references are not released until `shutdown()` or `Drop` runs.

## Construction, Constant Interning & `FunctionCodeSpan` Layout

Calling `VirtualMachine::try_new(context)` initializes a `VirtualHeap` sized to `context.total_static_space` plus `context.options.heap_size` (propagating `safe_mode`), allocates `static_slots` initialized to `Value::Null`, and eagerly interns every `ConstantPoolValue` across `context.loaded_binaries`. The combined static and dynamic address space may not exceed `0x8000_0000` bytes because the JIT reserves the high bit of a 32-bit reference as a function-pointer tag; larger configurations return `RuntimeError::OutOfMemory` before allocating the heap. For each `ConstantPoolValue::String`, `try_new` allocates a `BlockTag::String` block on the heap, writes its UTF-8 bytes, pins its `BlockHeader::ref_count` to `MAX_REF_COUNT` so ARC operations treat literal strings as immortal, and records its address in `interned_string_addrs`. Allocation or header-write failures propagate as `RuntimeError::OutOfMemory` ([`R0001`](../errors/runtime_traps.md#r0001--outofmemory)) or heap corruption errors; `VirtualMachine::new(context)` is a convenience wrapper that panics on failure.

For `O(1)` frame setup without pointer chasing, `try_new` packs each function's dispatch metadata into a `#[repr(C)]` 32-byte `FunctionCodeSpan` (compile-time asserted on 64-bit targets to `size_of::<FunctionCodeSpan>() == 32` for `shl $5` indexing):

```text
+0x00 (8B): inst_ptr (*const Instruction)
+0x08 (8B): inst_len (usize, logical_inst_len before sentinel Return)
+0x10 (4B): static_base_offset (u32)
+0x14 (2B): trivial_leaf_imm (i16)
+0x16 (1B): trivial_leaf_kind (u8)
+0x17 (1B): trivial_leaf_param (u8)
+0x18 (2B): binary_id (u16)
+0x1A (2B): num_registers (u16)
+0x1C (1B): has_references (bool)
+0x1D (1B): is_native (bool)
+0x1E (2B): padding
```

`VirtualMachine` also pre-allocates `register_stack` (`1024` `Value::Null` slots), `call_frames` (capacity `512`), `release_worklist` (capacity `64`), and copies `cycle_collector`, `cycle_threshold`, `cycle_budget_us`, `jit_mode`, `track_metrics`, and `output_sink` from `context.options`.

## Static Initialization, `execute()` & `invoke_entry()`

`VirtualMachine::new_initialized(context)` calls `try_new` followed by `initialize_statics()`. When `initialize_statics()` runs with `statics_initialized == false`, it iterates `context.init_function_ids` in topological dependency order, pushing a frame for each `@init` function and running `run_loop(target_depth)` until completion or `halted == true`, then sets `statics_initialized = true`. Subsequent calls to `initialize_statics()` are no-ops.

Standalone CLI execution uses `run()` or `execute()`. `run()` invokes `run_internal()`, which runs `initialize_statics()`, resolves `entry_point_function_id` (raising [`R0008`](../errors/runtime_traps.md#r0008--entrypointnotfound) if absent), and validates the CLI signature via `validate_cli_entry_point` (requiring `public` visibility, `int32` or `void` return, and either `()` or a single `char[]` / `string[]` / `char[][]` parameter, raising [`R0020`](../errors/runtime_traps.md#r0020--invalidentrypointsignature) otherwise). If the entry point takes 1 parameter, `run_internal()` packs `context.options.args` into a `BlockTag::ArrayRef` of `BlockTag::String` elements (`elem_type_tag = 13`, `elem_size = 8`), pushes the frame, executes `run_loop(0)`, releases the argument array and `static_slots` references, and records `pure_execution_time_ns`. `execute()` wraps `run()` and maps `Ok(Value::I32/I64/Null)` or `Err(runtime_err)` into an `i32` process exit code (`runtime_err.error_code().as_i32()`).

Host applications embedding Solix as a library use `invoke_entry(symbol, args)` instead. `invoke_entry` ensures `initialize_statics()` has run, resolves `symbol` via `context.resolve_entry_function_id`, verifies `public` visibility, restricts parameter and return types to primitives, `string`/`std.string`, or 1D arrays thereof (`R0020` on mismatch), checks `args.len() == func.param_count`, pushes the frame, executes `run_loop(target_depth)`, and returns `last_return_value` without tearing down `static_slots`.

### End-to-End Rust Embedding Example

```rust
use solix_runtime::{
    JitMode, RuntimeContext, RuntimeError, RuntimeOptions, Value, VirtualMachine,
};

pub fn run_embedded_calculator(binary_path: &str) -> Result<Value, RuntimeError> {
    let runtime_options = RuntimeOptions::default()
        .with_binary_path(binary_path)
        .with_heap_size(16 * 1024 * 1024)
        .with_jit_mode(JitMode::Tiered);

    let runtime_context = RuntimeContext::new(runtime_options)?;
    let mut virtual_machine = VirtualMachine::new_initialized(runtime_context)?;

    let computed_value = virtual_machine.invoke_entry(
        "Calculator::add",
        &[Value::I32(20), Value::I32(22)],
    )?;

    virtual_machine.shutdown()?;
    virtual_machine.verify_clean_memory()?;
    Ok(computed_value)
}
```

## ARC Release, Cycle Collection & Telemetry

`VirtualMachine::release_reference(addr)` executes iterative, worklist-driven ARC decrements (`release_worklist`), skipping immortal blocks, suspecting decremented reference-bearing blocks for cycle collection, taking `deallocate_pod_fast` for `ObjectPod` blocks, and running guarded `~ClassName()` destructors before freeing zero-refcount objects; see [Deterministic Automatic Reference Counting (ARC)](../memory/arc.md) for the normative worklist, destructor re-entrancy (`active_destructors`), and `WeakTracker` protocol.

During `collect_cycles()`, if any reclaimed cyclic `Object` defines a destructor, `VirtualMachine` shields the cycle batch by setting `ref_count = 1`, `GcColor::Black`, and inserting all batch addresses into `active_destructors`, temporarily restores trial-decremented edges to surviving external objects, runs each destructor, releases external children, and force-deallocates the batch.

Execution metrics are exposed via `telemetry() -> VmTelemetry` (`pure_execution_time_ns`, `instructions_dispatched`, `peak_call_stack_depth`, `native_calls_count`, `quickened_instructions_count`, `jit_compiled_functions`, `jit_compile_time_ns`, `jit_unsupported_functions`) and `get_metric_by_id(0..=55)`. Calling `shutdown()` (idempotent via `is_shut_down`, and automatically invoked by `Drop`) releases every non-null `Value::Ref` in `static_slots`, while `verify_clean_memory()` frees `interned_string_addrs` and audits the heap for leaks ([`R0019`](../errors/runtime_traps.md#r0019--memoryleak)).

---

## References

### Uses / Redirects To
- [Embedding Index](README.md) — Parent embedding group outlining the host embedding pipeline.
- [Coordinated Binary Context (`RuntimeContext`)](runtime_context.md) — Provides verified functions, `FunctionRuntimeMeta`, `flat_vtables`, and `@init` ordering to `VirtualMachine`.
- [Interpreter Dispatch](../execution/interpreter.md) — Details `run_fast` and `run_fast_step` invoked by `run_loop` and `step`.
- [Call Frames](../execution/call_frames.md) — Specifies `CallFrame` layout and `register_stack` windowing used by `push_frame` and `pop_frame`.
- [Virtual Heap](../memory/virtual_heap.md) — Specifies `VirtualHeap` allocation, `BlockTag`, and `verify_clean_memory()`.
- [ARC & Destructors](../memory/arc.md) — Details reference counting and destructor re-entrancy invariants.
- [Cycle Collector](../memory/cycle_collector.md) — Specifies `collect_cycles_deferred` and `cycle_budget_us` deferral.
- [Runtime Trap Codes (`R0000`–`R0027`)](../errors/runtime_traps.md) — Documents all `RuntimeError` variants and numeric exit codes returned by `execute()`.

### Used By / Referenced From
- [Embedding Index](README.md) — Parent embedding group.
- [Toolchain Run Command](../../toolchain/commands/run.md) — Invokes `VirtualMachine::new_initialized` and `VirtualMachine::execute()`.
- [DAP Launch](../../toolchain/services/dap/session_and_launch.md) — Drives `VirtualMachine::step()` and `current_pc()` under debugger control.
