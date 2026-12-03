# Static Dependency Bundling (`reachability.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/emitter/reachability.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Merges statically linked library bytecode containers directly into unified standalone `.slxb` executables when `LinkMode::Static` (`static: true`) is active.

## Emission Contract
* Merges statically linked library bytecode containers directly into unified standalone `.slxb` executables when `LinkMode::Static` (`static: true`) is active.

---

## References

### Uses / Redirects To
- [Emitter Index](README.md) — Parent emitter group.
- [SLXB Format](../../outputs/slxb_format.md) — Serialized binary output.
- [Runtime VM ISA](../../../runtime/execution/isa.md) — Target VM instructions.

### Used By / Referenced From
- [Emitter Index](README.md) — Parent emitter group.
