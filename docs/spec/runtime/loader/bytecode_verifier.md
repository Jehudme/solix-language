# Pre-Execution Bytecode Verifier

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/verifier.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Audits every `CompiledFunction` prior to execution: valid opcode bytes, register indices `< num_registers`, call window bounds, jump PC targets within instruction slice, static slot bounds, constant pool bounds, and exception handler ranges (`R0009`–`R0012`).

## Loader Contract
* Audits every `CompiledFunction` prior to execution: valid opcode bytes, register indices `< num_registers`, call window bounds, jump PC targets within instruction slice, static slot bounds, constant pool bounds, and exception handler ranges (`R0009`–`R0012`).

---

## References

### Uses / Redirects To
- [Loader Index](README.md) — Parent loader group.
- [Runtime Traps](../errors/runtime_traps.md) — `R0008`, `R0013`, `R0020`, `R0023`–`R0025`.

### Used By / Referenced From
- [Loader Index](README.md) — Parent loader group.
