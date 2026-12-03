# Solixlib Packaging Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/manifest.yaml`](../../../../../libraries/solixlib/manifest.yaml) |
| **Last Verified** | `2026-12-03` |

## Summary
Specifies how `solixlib` is built, bundled with its Rust native companion, and bootstrapped into `~/.solix/packages/`.

## Packaging Specs

- [Solixlib Package & Root Manifest Layout](layout.md) — Defines `libraries/solixlib/` declarative `manifest.yaml` (`kind: library`, `embed_ast: true`, `Solix::version()`), bundled `.slxp` distribution archive, and multi-target `bin/<triple>/` native packaging.
- [Native Companion Library (`__native_solixlib`)](native_companion.md) — Rust Cargo `cdylib` (`solix-ffi`) implementing OS, filesystem, string formatting, JSON parsing, compression, crypto, networking, and clock `native` callbacks bound into `solixlib`.
- [Toolchain Store Auto-Bootstrap](bootstrap.md) — Extracts the matching bundled `solixlib-<profile>@<version>.slxp` artifact into `~/.solix/packages/` on first CLI launch unless suppressed via `--no-std`.

---

## References

### Uses / Redirects To
- [Solixlib Package & Root Manifest Layout](layout.md) — Defines `libraries/solixlib/` declarative `manifest.yaml` (`kind: library`, `embed_ast: tr
- [Native Companion Library (`__native_solixlib`)](native_companion.md) — Rust Cargo `cdylib` (`solix-ffi`) implementing OS, filesystem, string formatting, JSON par
- [Toolchain Store Auto-Bootstrap](bootstrap.md) — Extracts the matching bundled `solixlib-<profile>@<version>.slxp` artifact into `~/.solix/
- [Target Kinds](../../compilation/project_config/target_kinds.md) — Library target kind.
- [Bundling Index](../../compilation/bundling/README.md) — `.slxp` archive construction.
- [FFI Index](../../runtime/ffi/README.md) — Native C-ABI dispatch.
- [Bundled Bootstrap](../../toolchain/store/bundled_bootstrap.md) — Toolchain extraction driver.

### Used By / Referenced From
- [Solixlib Index](../README.md) — Parent stdlib index.
- [Library Builder CI](../../cicd/publishing/library_builder.md) — Builds universal multi-platform `solixlib` archives.
