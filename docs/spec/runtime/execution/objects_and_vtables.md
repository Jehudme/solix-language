# Object VTables & Interface ITables

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/objects/vtable.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Relocated runtime dispatch tables resolving `CallVirtual`, `CallVirtualDirect`, `CallInterface`, and dynamic `instanceof` / downcast (`R0006`) checks.

## Runtime Semantics
* Relocated runtime dispatch tables resolving `CallVirtual`, `CallVirtualDirect`, `CallInterface`, and dynamic `instanceof` / downcast (`R0006`) checks.

---

## References

### Uses / Redirects To
- [Execution Index](README.md) — Parent execution subsystem.
- [Runtime Traps](../errors/runtime_traps.md) — Traps raised on invalid execution state.

### Used By / Referenced From
- [Execution Index](README.md) — Parent execution group.
- [Interface Declaration](../../language/statements/declarations/interface.md) — Itable dispatch target.
