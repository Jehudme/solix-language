# JIT Compilation Eligibility & Modes

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/vm/jit/mod.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Documents target-gating (`x86_64`/`aarch64` non-Wasm under `jit` feature), function eligibility (`<= 4` parameters, no exception handlers, unambiguous `VarTable` register types), and `JitMode::{Off, Tiered, Eager}` policies (`Tiered` compiles loop functions on first call and non-loop functions after 50 calls).

## JIT Contract
* Documents target-gating (`x86_64`/`aarch64` non-Wasm under `jit` feature), function eligibility (`<= 4` parameters, no exception handlers, unambiguous `VarTable` register types), and `JitMode::{Off, Tiered, Eager}` policies (`Tiered` compiles loop functions on first call and non-loop functions after 50 calls).

---

## References

### Uses / Redirects To
- [JIT Index](README.md) — Parent JIT group.
- [Interpreter Dispatch](../interpreter.md) — Fallback & interop execution.

### Used By / Referenced From
- [JIT Index](README.md) — Parent JIT group.
