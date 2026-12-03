# Diagnostic Mapping & Doc Anchors (`diagnostics.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-lsp/src/diagnostics.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Translates `LexingError`, `ParsingError`, `BindingError`, and `ManifestError` into LSP `Diagnostic` ranges with clickable `CodeDescription` URLs pointing into `docs/spec/` error tables.

## LSP Contract
* Translates `LexingError`, `ParsingError`, `BindingError`, and `ManifestError` into LSP `Diagnostic` ranges with clickable `CodeDescription` URLs pointing into `docs/spec/` error tables.

---

## References

### Uses / Redirects To
- [LSP Index](README.md) — Parent LSP capability index.
- [Binder Index](../../../compilation/pipeline/binder/README.md) — Semantic metadata provider.

### Used By / Referenced From
- [LSP Index](README.md) — Parent LSP index.
