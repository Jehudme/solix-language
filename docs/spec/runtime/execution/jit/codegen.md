# Cranelift `0.138` IR Translation & Optimizations

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/vm/jit/compiler.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Specifies Cranelift `0.138` `FunctionBuilder` codegen (`MemFlagsData`, `BlockArg`, explicit `*_imm_{s,u}`), unboxed register typing (`i32`/`i64`/`f64`/`Ref`), tail-recursion loops, `heap_ptr` hoisting, `BlockOptState` null/heap caching, `Math::sqrt` -> `fsqrt`, inline `IncRef`/`DecRef` ARC fast paths, and monomorphic vtable guards.

## JIT Contract
* Specifies Cranelift `0.138` `FunctionBuilder` codegen (`MemFlagsData`, `BlockArg`, explicit `*_imm_{s,u}`), unboxed register typing (`i32`/`i64`/`f64`/`Ref`), tail-recursion loops, `heap_ptr` hoisting, `BlockOptState` null/heap caching, `Math::sqrt` -> `fsqrt`, inline `IncRef`/`DecRef` ARC fast paths, and monomorphic vtable guards.

---

## References

### Uses / Redirects To
- [JIT Index](README.md) — Parent JIT group.
- [Interpreter Dispatch](../interpreter.md) — Fallback & interop execution.

### Used By / Referenced From
- [JIT Index](README.md) — Parent JIT group.
