# Bytecode Emission & Custom Phase Diagnostics (`E0301`–`E0314`, `E9001`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-common/src/diagnostics/emission.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Complete catalog of bytecode serialization, container limit, and custom phase errors (`EmissionError` & `E9001`).

| Code | Rust Variant | Message Template | Remediation |
| :--- | :--- | :--- | :--- |
| **`E0301`** | `Manifest` | {0} | Fix source or configuration mismatch. |
| **`E0302`** | `RegisterOverflow` | RegisterOverflow | Inspect compiler/manifest diagnostics. |
| **`E0303`** | `ArgumentCountOverflow` | ArgumentCountOverflow | Inspect compiler/manifest diagnostics. |
| **`E0304`** | `JumpOffsetOverflow` | Jump offset out of bounds: offset {offset} exceeds signed 32-bit branch range | Split very large function bodies into smaller helper routines. |
| **`E0305`** | `InvalidMagic` | InvalidMagic | Inspect compiler/manifest diagnostics. |
| **`E0306`** | `UnsupportedVersion` | UnsupportedVersion | Inspect compiler/manifest diagnostics. |
| **`E0307`** | `UnexpectedEof` | UnexpectedEof | Inspect compiler/manifest diagnostics. |
| **`E0308`** | `InvalidOpcode` | Invalid opcode byte {raw_byte:#04x} at instruction offset {instruction_index} | The binary file contains an invalid or unrecognized virtual machine opcode. |
| **`E0309`** | `CorruptBinaryContainer` | Corrupt binary container in section '{section}': {details} | The binary file does not conform to the SLXB format specification. |
| **`E0310`** | `MissingEntryPoint` | Program entry point '{entry_symbol}' could not be resolved | Fix source or configuration mismatch. |
| **`E0311`** | `DuplicateSymbol` | Duplicate function symbol '{symbol}' detected in binary module | Rename one of the conflicting function symbols. |
| **`E0312`** | `SymbolNotFound` | Symbol '{symbol}' not found in binary unit symbol table | Verify that the referenced function or static variable is exported. |
| **`E0313`** | `MalformedExportManifest` | Malformed export manifest in binary container: {reason} | Ensure the binary container has a valid serialized export manifest. |
| **`E0314`** | `ContainerSerializationFailed` | Project archive or container error: {reason} | Check project structure, manifest.yaml, or archive container integrity. |
| **`E9001`** | `CustomPhaseError` | Custom compilation phase diagnostic threshold / plugin abort. | Check custom `CompilationPhase` plugin configuration. |

---

## References

### Uses / Redirects To
- [Diagnostics Index](README.md) — Parent diagnostics index.

### Used By / Referenced From
- [Diagnostics Index](README.md) — Parent diagnostics index.
- [LSP Diagnostics](../../toolchain/services/lsp/diagnostics.md) — IDE error links.
