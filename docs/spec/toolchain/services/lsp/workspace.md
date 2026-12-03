# Workspace & Manifest Resolution (`workspace.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-lsp/src/workspace.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Discovers enclosing `manifest.yaml`, loads active profile sources & dependencies using `CompilationPipeline::lsp()` with `implicit_link_dependency_binaries = false` so explicit `import` errors match CLI compilation.

## LSP Contract
* Discovers enclosing `manifest.yaml`, loads active profile sources & dependencies using `CompilationPipeline::lsp()` with `implicit_link_dependency_binaries = false` so explicit `import` errors match CLI compilation.

---

## References

### Uses / Redirects To
- [LSP Index](README.md) — Parent LSP capability index.
- [Binder Index](../../../compilation/pipeline/binder/README.md) — Semantic metadata provider.

### Used By / Referenced From
- [LSP Index](README.md) — Parent LSP index.
