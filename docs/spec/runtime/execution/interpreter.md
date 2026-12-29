# Fast-Path Interpreter Loop (`run_fast_trap`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/vm/fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs), [`crates/solix-runtime/src/vm/engine.rs`](../../../../crates/solix-runtime/src/vm/engine.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

All Solix bytecode execution, both high-throughput production runs and single-instruction debugger stepping, converges on a single const-generic dispatch engine: `VirtualMachine::run_fast_trap<const SINGLE_STEP: bool, const TRACK_METRICS: bool>`. Rather than maintaining separate interpreter implementations that could drift semantically, `run_fast_internal<SINGLE_STEP>` monomorphizes `run_fast_trap` into three specialized machine-code loops: `<false, false>` for zero-overhead fast execution, `<false, true>` when telemetry counters are enabled, and `<true, true>` for `run_fast_step` debug stepping.

Inside `run_fast_trap`, the VM caches the active [Call Frame](call_frames.md)'s `inst_ptr`, `pc`, `reg_base`, `current_binary_id`, and `current_static_base` in local variables, eliminating repeated `Vec` indexing on every instruction. Error paths are outlined behind `VmTrap`, a `#[repr(transparent)]` 8-byte `Box<RuntimeError>` wrapper, so `Result<(), VmTrap>` fits in a single machine register and cold error-formatting code never pollutes the hot dispatch loop's instruction cache or register allocation. When an unhandled `UserException` unwinds `call_frames`, `throw_exception` snapshots the throwing stack into `last_exception_trace` so `VirtualMachine::format_runtime_error` always reports full call-stack frames.

> [!IMPORTANT]
> `vm/fast.rs` and `vm/engine.rs` enforce `#![deny(unsafe_op_in_unsafe_fn)]`. Unchecked pointer arithmetic on `inst_ptr` and `reg_base` is sound because the bytecode verifier guarantees valid `pc` bounds and `register_count` limits before execution begins.

## 1. `run_fast` vs Debug/Stepping Loop (`run_fast_step`)

`VirtualMachine::run_loop(target_depth)` delegates to `run_fast(target_depth)` (`run_fast_internal::<false>`), whereas `VirtualMachine::step()` delegates to `run_fast_step()` (`run_fast_internal::<true>`). When `SINGLE_STEP` is `false` and the `jit` feature is active on `x86_64` or `aarch64` (non-WASM) with `jit_mode != Some(JitMode::Off)`, `run_fast_internal` first attempts `try_run_entry_jit` in the [Cranelift JIT](jit/README.md) before entering the interpreter.

In `SINGLE_STEP = false` mode, `run_fast_trap` fetches instructions directly via `*inst_ptr.add(pc)` without checking `pc < inst_len`, because the loader/verifier guarantees all control-flow paths terminate in `Return`, `ReturnValue`, `Exit`, or `Throw` (`context.rs`). In `SINGLE_STEP = true` mode, `reload_frame!` also caches `inst_len`, the loop checks `pc < inst_len` before each fetch, and `finish_instruction!` writes `pc` back to `call_frames.last_mut()`, flushes `local_inst_count` to `instructions_dispatched`, and returns `Ok(())` after executing exactly one instruction.

## 2. Compact `VmTrap` Error ABI & Cold-Path Outlining

Returning `Result<(), RuntimeError>` directly from every inline helper would bloat the stack frame of `run_fast_trap` because `RuntimeError` is a large enum with `String` fields. Wrapping it in `pub(crate) struct VmTrap(Box<RuntimeError>)` shrinks the error variant to a single 8-byte pointer. Every constructor on `VmTrap` (`from_error`, `into_inner`, `null_reference`, `divide_by_zero`, `type_mismatch`, `invalid_static_offset`, `index_out_of_bounds`, `out_of_memory`) and every slow-path helper (`read_i32_slow`, `div_i32_cold`, `inc_ref_trap_cold`, etc.) is annotated `#[cold] #[inline(never)]`. Setting `SOLIX_TRACE_TRAPS` in the environment causes `VmTrap::null_reference()` to print a `std::backtrace::Backtrace` for diagnostics.

When a `Throw` instruction executes, the interpreter flushes `local_inst_count`, synchronizes `caller_frame.pc`, and delegates to `execute_throw`, which unwinds frames via the [Exception Unwinding](../memory/unwinding.md) tables and either resumes at a matching `catch` handler (`reload_frame!`) or propagates `R0014` (`UserException`) out of `run_fast_trap`.

## 3. Trivial Leaf Inlining, `MOD_MAGIC_TABLE` & Loop Specialization

To avoid frame-push overhead on trivial getters and arithmetic wrappers, `FunctionCodeSpan` records `trivial_leaf_kind` (`1` = identity return of parameter, `2` = `param + imm`, `3` = `param - imm`, `4` = `param * imm`), `trivial_leaf_param`, and `trivial_leaf_imm`. When `!SINGLE_STEP` and a callee matches `trivial_leaf_kind != 0`, `run_fast_trap` evaluates the result directly into `call_dst` in the caller's register window without pushing a `CallFrame`.

For `ModI32Imm`, `fast.rs` precomputes a compile-time `MOD_MAGIC_TABLE: [(u64, u32); 1024]` (`build_mod_magic_table()`) storing multiplicative magic constants and shift counts (`33 + divisor.ilog2()`) for divisors `1..1024`. Unsigned/positive modulo operations with small constant divisors compute quotients via 64-bit multiplication and right shift, eliminating hardware `idiv` instructions on the hot path while trapping `R0003` (`DivideByZero`) for zero divisors.

Finally, `ForLoopI32` pairs with specialized loop-completion fast paths (`try_complete_array_fill_loop`, `try_complete_special_for_loop`, `try_complete_scalar_for_loop`) that recognize canonical counted loops and execute tight native Rust iterations before synchronizing `pc` and registers back to the dispatch loop.

## 4. Host Lifecycle Entrypoints (`run`, `step`, `execute`)

At the public `VirtualMachine` boundary in `engine.rs`, `VirtualMachine::run()` runs `initialize_statics()` (executing all `@init` module initializers), validates the entry point (`validate_cli_entry_point`), packs CLI `args` into a `BlockTag::ArrayRef` of `BlockTag::String` elements if `param_count == 1`, pushes the entry `CallFrame`, and invokes `run_loop(0)`. On completion, it releases entry arguments and static slots, records `pure_execution_time_ns`, and returns the exit `Value` (setting `exit_code` and `halted = true` on `Err`, or mapping `execute()` to a process `i32` exit code).

---

## References

### Uses / Redirects To
- [Execution Index](README.md): Parent execution subsystem overview.
- [VM ISA](isa.md): Encoded 64-bit instructions dispatched by `run_fast_trap`.
- [Value Model](value_model.md): `Value` operands read and written in `register_stack`.
- [Call Frames](call_frames.md): `CallFrame` and `FunctionCodeSpan` structures cached by the loop.
- [Inline Quickening](quickening.md): In-place instruction patching triggered during dispatch.
- [Cranelift JIT](jit/README.md): Native machine-code fast path invoked when `!SINGLE_STEP`.
- [Exception Unwinding](../memory/unwinding.md): Stack unwinding invoked by `Throw`.
- [Runtime Traps](../errors/runtime_traps.md): Trap codes `R0000`–`R0027` surfaced by `VmTrap`.

### Used By / Referenced From
- [Execution Index](README.md): Parent execution group.
- [Runtime Traps](../errors/runtime_traps.md): Documents the `RuntimeErrorCode` variants wrapped by `VmTrap`.

## VM Pause Checkpoints and Snapshot / Restore

When runtime control is enabled, the fast interpreter loop (`crates/solix-runtime/src/vm/fast.rs`) synchronizes the active frame program counter (`frame.pc`) immediately before entering the cold metering path (`refill_or_trap_budget()`). This guarantees that whenever the host pauses execution at a safepoint, every frame records the exact instruction index to resume from.

### Snapshot Capture (`ManagedRuntime::snapshot`)

`crates/solix-runtime/src/vm/control.rs` coordinates a `SnapshotMailbox` on `RuntimeControlState` so the host can capture state directly from the parked worker thread (or single-fiber scheduler) without unparking guest code. The snapshot serializer (`crates/solix-runtime/src/vm/snapshot.rs`) writes a versioned `SLXSNAP\0` header (`SNAPSHOT_VERSION = 2`, payload length, and SHA-256 digest; version `1` snapshots remain readable on restore with empty `native_payloads`) containing:

- Embedded `BinaryProgram` `.slxb` bytes and `RuntimeOptions`.
- Controller state (executed instructions, instruction budget, rate limit, and heap usage).
- Sparse 4 KB heap pages and ARC metadata (`freed_bits`, free list, unsplit blocks, active TLABs, and weak tracker).
- Static slots, interned strings, register stack, call frames, stdout buffer, purple buffer, and metering state.
- `native_payloads`: a `BTreeMap<(u64, u32), Vec<u8>>` keyed by `(thread_id, call_depth)` holding serialized state bytes written by cooperative blocking native pause hooks.

Snapshots are rejected with `RuntimeError::ThreadStateError` if the VM is not paused, has multiple concurrent threads or fibers, is executing a destructor, or holds live loaded shared libraries.

### Cooperative Suspendable Native Calls (`run_blocking_suspendable`)

Blocking host callbacks that may be in flight during a host pause or snapshot can execute via `solix_runtime::vm::fiber::run_blocking_suspendable(vm, thread_id, call_depth, work, on_pause, on_resume)`. The helper runs identically on both OS thread agents and stackful fiber agents:

- On initial invocation, `work` is offloaded to the lazy blocking worker pool. If a saved payload already exists in `vm.native_payloads` for `(thread_id, call_depth)` (for example after `ManagedRuntime::restore`), `on_resume(saved_payload)` is dispatched immediately instead of `work`.
- Before yielding or parking while waiting for the worker, the agent checks `control.pause_requested()`. When pause is requested, the fiber scheduler wakes fibers parked in `WaitBlocking` first so every active suspendable native call executes `on_pause()`, stores the returned bytes into `vm.native_payloads[(thread_id, call_depth)]`, and parks cleanly at the host pause safepoint so snapshots capture the exact payloads.
- Upon resume (either in-memory or after `ManagedRuntime::restore`), the saved payload is taken out of `vm.native_payloads`, passed to `on_resume(payload)` on the blocking worker pool, and cleared once the call finishes. If execution is stopped while paused, `run_blocking_suspendable` clears the entry and returns `None`.

### Snapshot Restoration (`ManagedRuntime::restore`)

`ManagedRuntime::restore` validates the header magic, version (`1` or `2`), exact payload length, trailing bytes, SHA-256 checksum, static slot bounds, and call-frame bounds (`function_id`, `pc`, and register windows). Restored runtimes start in `RuntimeLifecycleState::Paused`, allowing the embedding host to re-register native callbacks via `register_native_c()` or `register_native_suspendable_c()`, inspect or inject `native_payloads`, and call `start()` or `resume()`. See [C Embedding Specification](../ffi/c_embedding.md) for the C ABI surface.
