# Library API Metadata Serializer (`export_api.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/export_api.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Populates Section 6 `ExportManifest` and Section 7 compressed `ProgramAst` (`SLXAST01`) when compiling libraries with `embed_ast = true`.

## Emission Contract
* Populates Section 6 `ExportManifest` and Section 7 compressed `ProgramAst` (`SLXAST01`) when compiling libraries with `embed_ast = true`.

---

## References

### Uses / Redirects To
- [Emitter Index](README.md) — Parent emitter group.
- [SLXB Format](../../outputs/slxb_format.md) — Serialized binary output.
- [Runtime VM ISA](../../../runtime/execution/isa.md) — Target VM instructions.

### Used By / Referenced From
- [Emitter Index](README.md) — Parent emitter group.
