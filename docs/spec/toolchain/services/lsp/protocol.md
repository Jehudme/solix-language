# LSP Server Protocol & Lifecycle (`server.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-lsp/src/server.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Implements `tower-lsp` `LanguageServer` initialization, `ServerCapabilities` negotiation, incremental text document sync, and `Cargo`/store dependency loading.

## LSP Contract
* Implements `tower-lsp` `LanguageServer` initialization, `ServerCapabilities` negotiation, incremental text document sync, and `Cargo`/store dependency loading.

---

## References

### Uses / Redirects To
- [LSP Index](README.md) — Parent LSP capability index.
- [Binder Index](../../../compilation/pipeline/binder/README.md) — Semantic metadata provider.

### Used By / Referenced From
- [LSP Index](README.md) — Parent LSP index.
