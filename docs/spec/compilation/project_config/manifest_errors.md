# Manifest Validation Errors (`E0401`–`E0405`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/diagnostics/manifest.rs`](../../../../../crates/solix-common/src/diagnostics/manifest.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Normative catalog of all YAML 1.2 `manifest.yaml` parsing and validation errors emitted by `solix-common`.

| Code | Rust Variant | Message Template | Remediation |
| :--- | :--- | :--- | :--- |
| **`E0401`** | `ParseFailed` | Failed to parse {filename}: {message}\n{snippet} | Ensure the manifest follows the valid Solix manifest.yaml schema. |
| **`E0402`** | `DeprecatedInherits` | DeprecatedInherits | Inspect compiler/manifest diagnostics. |
| **`E0403`** | `MissingReleaseProfile` | MissingReleaseProfile | Inspect compiler/manifest diagnostics. |
| **`E0404`** | `UnknownRootField` | UnknownRootField | Inspect compiler/manifest diagnostics. |
| **`E0405`** | `IoError` | Failed to read manifest file '{path}': {reason} | Check that the manifest file exists and has read permissions. |

---

## References

### Uses / Redirects To
- [Project Config Index](README.md) — Parent manifest configuration group.
- [Diagnostics Index](../diagnostics/README.md) — Overall compiler & manifest diagnostics.

### Used By / Referenced From
- [Project Config Index](README.md) — Manifest configuration rules.
- [Diagnostics Index](../diagnostics/README.md) — Registered error range.
- [LSP Diagnostics](../../toolchain/services/lsp/diagnostics.md) — IDE error URLs.
