# JIT Slow-Path C-ABI Bridge (`JitContext`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/vm/jit/mod.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Defines `JitContext` struct fields (`has_trap`, `vm_ptr`, `heap_ptr`, `cycle_collector_enabled`), slow runtime trampolines (`rt_alloc_object`, `rt_alloc_array`, `rt_inc_ref`, `rt_dec_ref`, `rt_resolve_jit_virtual_fn`), and `VmTelemetry` counters (`jit_compiled_functions`, `jit_compile_time_ns`).

## JIT Contract
* Defines `JitContext` struct fields (`has_trap`, `vm_ptr`, `heap_ptr`, `cycle_collector_enabled`), slow runtime trampolines (`rt_alloc_object`, `rt_alloc_array`, `rt_inc_ref`, `rt_dec_ref`, `rt_resolve_jit_virtual_fn`), and `VmTelemetry` counters (`jit_compiled_functions`, `jit_compile_time_ns`).

---

## References

### Uses / Redirects To
- [JIT Index](README.md) — Parent JIT group.
- [Interpreter Dispatch](../interpreter.md) — Fallback & interop execution.

### Used By / Referenced From
- [JIT Index](README.md) — Parent JIT group.
