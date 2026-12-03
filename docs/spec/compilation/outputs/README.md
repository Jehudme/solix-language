# Compiler Outputs Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/bytecode/`](../../../../crates/solix-common/src/bytecode/) |
| **Last Verified** | `2026-12-03` |

## Summary

The compiler outputs subsystem defines every serialized binary, symbolic, textual, and metadata artifact produced at the end of the Solix compilation pipeline. Once the binder and optimizer finish validating and lowering a compilation unit, the emitter and API export phases materialize self-describing artifacts that decouple downstream compilation, static linking, runtime execution, and developer tooling from original `.slx` source files.

At the center of this subsystem is the [`.slxb` Bytecode Container Format](slxb_format.md), a bounds-checked, little-endian binary format (`SLXB` v1.1) that packages static slot reservations, a deduplicating constant pool, class virtual and interface dispatch tables, compiled register-machine functions with `jit_mode` hints, package metadata, and embedded dependency interfaces. Every exported class, method, static variable, and compiler-synthesized helper inside an `.slxb` container follows the [Content-Addressed Symbol & External Name Schema](slxb_symbols.md), which combines `::`-delimited package qualification with `@`-prefixed synthetic names and `<pkg>#<sha256_16>::` external relocation prefixes to prevent symbol collisions across package graphs.

> [!IMPORTANT]
> All `.slxb` container serialization, symbol mangling, disassembly, and `SLXAST01` metadata encoding routines execute under `#![forbid(unsafe_code)]`, ensuring that untrusted or corrupted binary inputs fail deterministically with structured `EmissionError` diagnostics rather than undefined memory access.

For library targets and multi-package builds, the compiler also embeds compact API declarations and pre-parsed syntax trees described in [`.slxast` Embedded Library API Metadata (`SLXAST01`)](slxast_metadata.md), allowing downstream builds and IDE services to ingest public surfaces without re-lexing or re-parsing upstream source trees. For human inspection, debugging, and compiler verification, the disassembler renders any `BinaryProgram` into the structured [`.slxasm` Bytecode Disassembly Format](slxasm_disassembly.md).

## Emitted Output Formats

| Format | Scope |
| :--- | :--- |
| [SLXB Container](slxb_format.md) | `SLXB` v1.0/v1.1 binary sections, header flags, bounds-checked reader, and cached `content_sha256` |
| [SLXB Symbols](slxb_symbols.md) | Package qualification, `@`-prefixed synthetic names, and `<pkg>#<sha256_16>::` external mangling |
| [SLXASM Disassembly](slxasm_disassembly.md) | Human-readable VM assembly listing for headers, constant pools, VTables, and instructions |
| [SLXAST Metadata](slxast_metadata.md) | Section 6 `ExportManifest` API headers and Section 7 `SLXAST01` indexed AST payloads |

---

## References

### Uses / Redirects To
- [`.slxb` Bytecode Container Format (`SLXB` v1.1)](slxb_format.md) — Specifies the binary header, Sections 2–7 wire layout, bounds-checked deserialization, and single-pass SHA-256 computation for compiled `.slxb` files.
- [Content-Addressed Symbol & External Name Schema](slxb_symbols.md) — Defines canonical `pkg::Symbol` qualification, `@`-prefixed synthetic names, and `<pkg>#<sha256_16>::` external symbol mangling rules.
- [`.slxasm` Bytecode Disassembly Format](slxasm_disassembly.md) — Documents the human-readable text disassembly format emitted for `.slxb` containers, class tables, exception handlers, and instructions.
- [`.slxast` Embedded Library API Metadata (`SLXAST01`)](slxast_metadata.md) — Specifies generated `api_header` declarations, private-dependency type erasure, and the `SLXAST01` indexed AST payload format.

### Used By / Referenced From
- [Compilation Index](../README.md) — Parent compilation architecture index that routes to all compiler output specifications.
- [Runtime Binary Loader](../../runtime/loader/binary_loader.md) — Consumes `.slxb` containers and validates their headers, sections, and checksums before VM execution.
- [Toolchain Info Command](../../toolchain/commands/info.md) — Uses `BinaryProgram`, `.slxasm` disassembly, and `ExportManifest` metadata to inspect compiled artifacts from the CLI.
