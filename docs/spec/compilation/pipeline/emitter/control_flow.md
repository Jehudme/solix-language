# Control Flow & Loop Lowering (`control_flow.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/emitter/control_flow.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Lowers `if`/`else`, `switch`, `for`, `while`, `do..while`, `break`, and `continue` with backpatching, lexical ARC drops along non-local exits, and `ForLoopI32` superinstructions.

## Emission Contract
* Lowers `if`/`else`, `switch`, `for`, `while`, `do..while`, `break`, and `continue` with backpatching, lexical ARC drops along non-local exits, and `ForLoopI32` superinstructions.

---

## References

### Uses / Redirects To
- [Emitter Index](README.md) — Parent emitter group.
- [SLXB Format](../../outputs/slxb_format.md) — Serialized binary output.
- [Runtime VM ISA](../../../runtime/execution/isa.md) — Target VM instructions.

### Used By / Referenced From
- [Emitter Index](README.md) — Parent emitter group.
