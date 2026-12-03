# Bytecode Emitter Driver (`emitter.rs`, `pipeline.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/emitter/pipeline.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Orchestrates emission of static initializers (`@init`), classes, functions, constant pools, source maps, exception handlers, and `ExportManifest` into `BinaryProgram`.

## Emission Contract
* Orchestrates emission of static initializers (`@init`), classes, functions, constant pools, source maps, exception handlers, and `ExportManifest` into `BinaryProgram`.

---

## References

### Uses / Redirects To
- [Emitter Index](README.md) — Parent emitter group.
- [SLXB Format](../../outputs/slxb_format.md) — Serialized binary output.
- [Runtime VM ISA](../../../runtime/execution/isa.md) — Target VM instructions.

### Used By / Referenced From
- [Emitter Index](README.md) — Parent emitter group.
