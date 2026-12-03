# Virtual Machine Lifecycle (`VirtualMachine`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/vm/engine.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Constructs and initializes VM state (`new_initialized` / `try_new` running `@init` once), executes standalone `execute()`, supports reusable multi-entrypoint invocations (`invoke_entry`), exposes `VmTelemetry`, and performs deterministic RAII cleanup via `shutdown()` / `Drop`.

## Embedding API Contract
* Constructs and initializes VM state (`new_initialized` / `try_new` running `@init` once), executes standalone `execute()`, supports reusable multi-entrypoint invocations (`invoke_entry`), exposes `VmTelemetry`, and performs deterministic RAII cleanup via `shutdown()` / `Drop`.

---

## References

### Uses / Redirects To
- [Embedding Index](README.md) — Parent embedding group.
- [Runtime Index](../README.md) — Subsystem execution, loader & memory contracts.

### Used By / Referenced From
- [Embedding Index](README.md) — Parent embedding group.
