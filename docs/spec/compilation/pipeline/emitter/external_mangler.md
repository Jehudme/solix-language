# Content-Addressed External Mangling (`external_mangler.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/emitter/external_mangler.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Generates `<pkg>#<sha256_16>::<Symbol>(<params>)` external link operands and `@`-prefixed synthetic constructor/destructor/lambda/operator/init names.

## Emission Contract
* Generates `<pkg>#<sha256_16>::<Symbol>(<params>)` external link operands and `@`-prefixed synthetic constructor/destructor/lambda/operator/init names.

---

## References

### Uses / Redirects To
- [Emitter Index](README.md) — Parent emitter group.
- [SLXB Format](../../outputs/slxb_format.md) — Serialized binary output.
- [Runtime VM ISA](../../../runtime/execution/isa.md) — Target VM instructions.

### Used By / Referenced From
- [Emitter Index](README.md) — Parent emitter group.
