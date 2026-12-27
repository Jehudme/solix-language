# Cranelift JIT Engine Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/vm/jit/`](../../../../../crates/solix-runtime/src/vm/jit/) |
| **Last Verified** | `2026-12-03` |

## Summary

The Cranelift JIT engine is an optional native code generator built on Cranelift `0.138` that compiles hot, statically typable Solix bytecode functions into host machine code on `x86_64` and `aarch64` non-WebAssembly targets. Rather than replacing the [Interpreter Dispatch](../interpreter.md) loop, the JIT operates as a selective accelerator: cold, variadic, exception-handling, or dynamically typed functions remain in the bytecode interpreter, while eligible hot functions transition transparently to native execution with zero source-level changes.

At runtime, the JIT subsystem is divided into three tightly coordinated layers. First, [JIT Compilation Eligibility & Modes](eligibility.md) governs target-architecture gating, `JitMode::{Off, Tiered, Eager}` compilation thresholds, `JitFunctionSlot` state transitions, asynchronous background compilation via `JitSharedTable::enqueue_bg_compile` (`solix-jit-bg`), mid-loop On-Stack Replacement (OSR) via `try_osr_enter_or_schedule`, and fixed-point register type inference (including vtable/itable return-type propagation for `CallVirtual` and `CallInterface`). Second, [Cranelift `0.138` IR Translation & Optimizations](codegen.md) lowers verified register operations into unboxed SSA Cranelift IR with a data-driven `O(1)` `JitIntrinsic` substitution table (`func_intrinsics` / `symbol_intrinsics`, covering `Math::{sqrt, abs, floor, ceil, trunc, round, copy_sign, min, max, clamp, sign, to_radians, to_degrees}`), self-populating `JitPicSlot` inline caches for `CallVirtual` / `CallInterface` and auto-upgrading tiered `CallDirect` / `CallExtern`, inline bump allocation (`AllocObject`, `AllocArray`, `AllocTuple`), zero-capture `PackClosure`, inline `Instanceof` / short `EqString` fast paths, inline ARC reference-counting fast paths (including single-threaded and multi-threaded acyclic `DecRef` bypasses for `ObjectPod`, `ArrayPrimitive`, and `String`), `call_memset` array zero-initialization, per-block `SetArray`/`GetArray` bounds-check caching under Cranelift `opt_level = "speed"` with alias analysis enabled, and tail-recursion loops. Third, [JIT Slow-Path C-ABI Bridge (`JitContext`)](slow_path_bridge.md) defines the `#[repr(C)]` execution context and `extern "C"` trampolines that synchronize bump-allocator state, delegate complex calls or cold deallocations back to `VirtualMachine`, and propagate `VmTrap` errors cleanly (while leaf `NativeCallback::CAbi` and `UnboxedNativeSignature` calls bypass `rt_call_native_fast` via direct `call_indirect` from Cranelift IR).

> [!NOTE]
> Source-level debugging sessions under [DAP Launch](../../../toolchain/services/dap/session_and_launch.md) disable JIT compilation (`JitMode::Off`) so breakpoints, step hooks, and frame inspection operate deterministically on bytecode instructions.

---

## JIT Subsystems

| Spec | Focus |
| :--- | :--- |
| [Eligibility & Modes](eligibility.md) | Target gating, `JitMode` thresholds, `JitFunctionSlot` states, and register type inference |
| [Cranelift Codegen](codegen.md) | Cranelift `0.138` lowering, `BlockOptState`, inline bump allocation, ARC fast paths, and vtable guards |
| [Slow-Path Bridge](slow_path_bridge.md) | `JitContext` layout, heap synchronization, `solix_rt_*` C-ABI trampolines, and `VmTelemetry` |

---

## References

### Uses / Redirects To
- [JIT Compilation Eligibility & Modes](eligibility.md) — Specifies target/feature gating, `JitMode::{Off, Tiered, Eager}` thresholds, and `infer_signature_and_types` rules.
- [Cranelift `0.138` IR Translation & Optimizations](codegen.md) — Details Cranelift `0.138` `FunctionBuilder` lowering, inline bump allocation, ARC fast paths, and optimization passes.
- [JIT Slow-Path C-ABI Bridge (`JitContext`)](slow_path_bridge.md) — Defines `JitContext`, `solix_rt_*` runtime trampolines, trap propagation, and telemetry counters.
- [Memory Model](../../memory/README.md) — Defines `BlockHeader`, `BlockTag`, `MAX_REF_COUNT`, and cycle-collector invariants relied upon by JIT inline paths.

### Used By / Referenced From
- [Execution Index](../README.md) — Invokes `try_invoke_jit` and `try_run_entry_jit` from the VM execution pipeline.
- [Interpreter Dispatch](../interpreter.md) — Calls into the JIT engine at call boundaries and resumes interpretation on fallback.
- [DAP Launch](../../../toolchain/services/dap/session_and_launch.md) — Forces `JitMode::Off` when attaching the Debug Adapter Protocol controller.
