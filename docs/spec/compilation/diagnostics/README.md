# Compiler Diagnostics Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/diagnostics/`](../../../../../crates/solix-compilation/src/diagnostics/), [`crates/solix-common/src/diagnostics/`](../../../../../crates/solix-common/src/diagnostics/) |
| **Last Verified** | `2026-12-03` |

## Summary
Master catalog of all compiler diagnostics (`E0000`–`E0328`, `E9001`) plus cross-links to manifest (`E0401`–`E0405`), stdlib (`E0330`–`E0334`), cycle-config (`E0341`), and runtime (`R0000`–`R0027`) errors.

## Diagnostic Categories

| Code Range | Subsystem | Specification |
| :--- | :--- | :--- |
| **`E0000`, `E0011`–`E0018`** | Lexer | [Lexer Errors](lexer_errors.md) |
| **`E0101`–`E0200`** | Parser | [Parser Errors](parser_errors.md) |
| **`E0201`–`E0300`, `E0315`–`E0328`** | Semantic Binder | [Binder Errors](binder_errors.md) |
| **`E0301`–`E0314`, `E9001`** | Bytecode Emission & Custom Phases | [Emission Errors](emission_errors.md) |
| **`E0401`–`E0405`** | Manifest YAML Schema | [Manifest Errors](../project_config/manifest_errors.md) |
| **`E0330`–`E0334`** | Solixlib Standard Library | [Stdlib Errors](../../solixlib/errors/stdlib_errors.md) |
| **`E0341`, `R0000`–`R0027`** | Runtime VM Traps & Cycle Collector | [Runtime Errors Index](../../runtime/errors/README.md) |

---

## References

### Uses / Redirects To
- [Diagnostic Format](diagnostic_format.md) — Shared `miette` & Display formatting contract.
- [Lexer Errors](lexer_errors.md) — `E0000`–`E0018`.
- [Parser Errors](parser_errors.md) — `E0101`–`E0200`.
- [Binder Errors](binder_errors.md) — `E0201`–`E0328`.
- [Emission Errors](emission_errors.md) — `E0301`–`E0314`, `E9001`.
- [Manifest Errors](../project_config/manifest_errors.md) — `E0401`–`E0405`.
- [Runtime Traps](../../runtime/errors/runtime_traps.md) — `R0000`–`R0027`.

### Used By / Referenced From
- [Compilation Index](../README.md) — Parent compilation domain.
- [LSP Diagnostics](../../toolchain/services/lsp/diagnostics.md) — Maps error codes to documentation anchors.
