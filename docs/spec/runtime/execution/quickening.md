# Inline Call & Field Quickening

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/vm/fast.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Rewrites hot `CallSymbol` -> `CallNativeDirect` (strictly guarded on `native_fn.is_some()`), `CallExtern` -> `CallDirect`, `AllocObjectExtern` -> `AllocObject`, and `CallVirtual` -> `CallVirtualDirect` via `MonomorphicCallSite`.

## Runtime Semantics
* Rewrites hot `CallSymbol` -> `CallNativeDirect` (strictly guarded on `native_fn.is_some()`), `CallExtern` -> `CallDirect`, `AllocObjectExtern` -> `AllocObject`, and `CallVirtual` -> `CallVirtualDirect` via `MonomorphicCallSite`.

---

## References

### Uses / Redirects To
- [Execution Index](README.md) — Parent execution subsystem.
- [Runtime Traps](../errors/runtime_traps.md) — Traps raised on invalid execution state.

### Used By / Referenced From
- [Execution Index](README.md) — Parent execution group.
