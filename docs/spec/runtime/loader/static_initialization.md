# Topological `@init` Static Initialization

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/vm/engine.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Executes `@init` static field initializers strictly post-order (dependencies before callers across `secondary_programs`) exactly once during `VirtualMachine::new_initialized` (`statics_initialized = true`).

## Loader Contract
* Executes `@init` static field initializers strictly post-order (dependencies before callers across `secondary_programs`) exactly once during `VirtualMachine::new_initialized` (`statics_initialized = true`).

---

## References

### Uses / Redirects To
- [Loader Index](README.md) — Parent loader group.
- [Runtime Traps](../errors/runtime_traps.md) — `R0008`, `R0013`, `R0020`, `R0023`–`R0025`.

### Used By / Referenced From
- [Loader Index](README.md) — Parent loader group.
