# Compiler Outputs Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/bytecode/`](../../../../../crates/solix-common/src/bytecode/) |
| **Last Verified** | `2026-12-03` |

## Summary
Specifies every serialized binary and textual artifact emitted by the Solix compiler.

## Emitted Output Formats

| Format | Scope |
| :--- | :--- |
| [SLXB Container](slxb_format.md) | `SLXB` v1.1 sections, flags & cached SHA-256 |
| [SLXB Symbols](slxb_symbols.md) | Package qualification, `@` synthetics & SHA-256 external names |
| [SLXASM Disassembly](slxasm_disassembly.md) | Structured VM assembly dump format |
| [SLXAST Metadata](slxast_metadata.md) | `ExportManifest` & `SLXAST01` exported AST |

---

## References

### Uses / Redirects To
- [`.slxb` Bytecode Container Format (`SLXB` v1.1)](slxb_format.md) — Fixed header (`b"SLXB"`, major `1`, minor `1`, `FLAG_KIND_LIBRARY = 1 << 0`, `FLAG_HAS_EXP
- [Content-Addressed Symbol & External Name Schema](slxb_symbols.md) — Canonical `pkg::Symbol`, `@`-prefixed synthetic names (`@ctor`, `@dtor`, `@init`, `@lambda
- [`.slxasm` Bytecode Disassembly Format](slxasm_disassembly.md) — Human-readable text disassembly rendering header flags, constant pools, class VTable layou
- [`.slxast` Embedded Library API Metadata (`SLXAST01`)](slxast_metadata.md) — Serialized Section 6 `ExportManifest` + Section 7 `ProgramAst` enabling downstream package

### Used By / Referenced From
- [Compilation Index](../README.md) — Parent compilation domain.
- [Runtime Binary Loader](../../runtime/loader/binary_loader.md) — Deserializes `.slxb` containers.
- [Toolchain Info Command](../../toolchain/commands/info.md) — Inspects containers, disassembly & APIs.
