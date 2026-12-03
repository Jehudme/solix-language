# `.slxb` Bytecode Container Format (`SLXB` v1.1)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-common/src/bytecode/binary.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Fixed header (`b"SLXB"`, major `1`, minor `1`, `FLAG_KIND_LIBRARY = 1 << 0`, `FLAG_HAS_EXPORT_AST = 1 << 1`) followed by Sections 2–7 (static symbols, constant pool, classes, functions w/ `jit_mode`, `ExportManifest`, and optional `ProgramAst`), checked arithmetic & cached single-pass `content_sha256`.

## Format Contract
* Fixed header (`b"SLXB"`, major `1`, minor `1`, `FLAG_KIND_LIBRARY = 1 << 0`, `FLAG_HAS_EXPORT_AST = 1 << 1`) followed by Sections 2–7 (static symbols, constant pool, classes, functions w/ `jit_mode`, `ExportManifest`, and optional `ProgramAst`), checked arithmetic & cached single-pass `content_sha256`.

---

## References

### Uses / Redirects To
- [Outputs Index](README.md) — Parent outputs group.
- [Runtime VM ISA](../../runtime/execution/isa.md) — Encoded bytecode instruction words.

### Used By / Referenced From
- [Outputs Index](README.md) — Parent outputs group.
- [Runtime Binary Loader](../../runtime/loader/binary_loader.md) — Consumes emitted formats.
