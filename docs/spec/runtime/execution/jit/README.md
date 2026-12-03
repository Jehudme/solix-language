# Cranelift JIT Engine Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/vm/jit/`](../../../../../../crates/solix-runtime/src/vm/jit/) |
| **Last Verified** | `2026-12-03` |

## Summary
Optional Cranelift `0.138` native JIT engine compiling hot eligible Solix bytecode functions on `x86_64` and `aarch64`.

## JIT Subsystems

| Spec | Focus |
| :--- | :--- |
| [Eligibility & Modes](eligibility.md) | `JitMode` policies & per-function eligibility checks |
| [Cranelift Codegen](codegen.md) | Cranelift `0.138` lowering, tail-recursion & inline ARC fast paths |
| [Slow-Path Bridge](slow_path_bridge.md) | `JitContext` C-ABI & slow-path runtime helpers |

---

## References

### Uses / Redirects To
- [JIT Compilation Eligibility & Modes](eligibility.md) — Documents target-gating (`x86_64`/`aarch64` non-Wasm under `jit` feature), function eligib
- [Cranelift `0.138` IR Translation & Optimizations](codegen.md) — Specifies Cranelift `0.138` `FunctionBuilder` codegen (`MemFlagsData`, `BlockArg`, explici
- [JIT Slow-Path C-ABI Bridge (`JitContext`)](slow_path_bridge.md) — Defines `JitContext` struct fields (`has_trap`, `vm_ptr`, `heap_ptr`, `cycle_collector_ena
- [Memory Model](../../memory/README.md) — Inline ARC & cycle collector invariants.

### Used By / Referenced From
- [Execution Index](../README.md) — Dispatches compiled functions when present.
- [DAP Launch](../../../toolchain/services/dap/launch.md) — Disables JIT during source debugging.
