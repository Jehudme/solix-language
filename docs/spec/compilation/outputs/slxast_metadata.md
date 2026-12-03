# `.slxast` Embedded Library API Metadata (`SLXAST01`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/export_api.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Serialized Section 6 `ExportManifest` + Section 7 `ProgramAst` enabling downstream packages, CLI `solix info --api`, and LSP navigation to inspect exported APIs without parsing original source files.

## Format Contract
* Serialized Section 6 `ExportManifest` + Section 7 `ProgramAst` enabling downstream packages, CLI `solix info --api`, and LSP navigation to inspect exported APIs without parsing original source files.

---

## References

### Uses / Redirects To
- [Outputs Index](README.md) — Parent outputs group.
- [Runtime VM ISA](../../runtime/execution/isa.md) — Encoded bytecode instruction words.

### Used By / Referenced From
- [Outputs Index](README.md) — Parent outputs group.
- [Runtime Binary Loader](../../runtime/loader/binary_loader.md) — Consumes emitted formats.
