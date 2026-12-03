# Lexer Diagnostics (`E0000`–`E0018`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/diagnostics/lexing.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Complete catalog of lexical scanning errors emitted by `LexingError`.

| Code | Rust Variant | Message Template | Remediation |
| :--- | :--- | :--- | :--- |
| **`E0000`** | `UnknownToken` | Unknown or unrecognized token | Remove or replace this unrecognized character with valid Solix syntax. |
| **`E0011`** | `UnterminatedStringLiteral` | Unterminated string literal | Fix source or configuration mismatch. |
| **`E0012`** | `UnterminatedCharacterLiteral` | Unterminated character literal | Add a closing quote '\\'' to terminate the character literal before end of line. |
| **`E0013`** | `UnterminatedBlockComment` | Unterminated block comment | Add a closing '*/' before end of file. |
| **`E0014`** | `MalformedHexLiteral` | Malformed hexadecimal integer literal | Hexadecimal literals must have one or more hex digits (0-9, a-f) after '0x'. |
| **`E0015`** | `MalformedBinaryLiteral` | Malformed binary integer literal | Binary literals must have one or more binary digits (0 or 1) after '0b'. |
| **`E0016`** | `LeadingZeroIntegerLiteral` | Decimal integer literal cannot have leading zeros | Remove the leading zero or use '0x' for hexadecimal or '0b' for binary. |
| **`E0017`** | `MalformedNumericLiteral` | Malformed numeric literal | Fix source or configuration mismatch. |
| **`E0018`** | `SourceLimitExceeded` | Compilation source file limit exceeded (maximum 65,536 sources) | Fix source or configuration mismatch. |

---

## References

### Uses / Redirects To
- [Diagnostics Index](README.md) — Parent diagnostics index.

### Used By / Referenced From
- [Diagnostics Index](README.md) — Parent diagnostics index.
- [LSP Diagnostics](../../toolchain/services/lsp/diagnostics.md) — IDE error links.
