# Call Frame ABI (`CallFrame`, 32 Bytes)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/frame/call_frame.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Compile-time asserted 32-byte activation record storing `func_id`, `binary_id`, caller `ret_reg`, `reg_base` window offset, and cached `*const Instruction` (`inst_ptr`) bounded by `max_call_stack_depth` (`R0002`).

## Runtime Semantics
* Compile-time asserted 32-byte activation record storing `func_id`, `binary_id`, caller `ret_reg`, `reg_base` window offset, and cached `*const Instruction` (`inst_ptr`) bounded by `max_call_stack_depth` (`R0002`).

---

## References

### Uses / Redirects To
- [Execution Index](README.md) — Parent execution subsystem.
- [Runtime Traps](../errors/runtime_traps.md) — Traps raised on invalid execution state.

### Used By / Referenced From
- [Execution Index](README.md) — Parent execution group.
