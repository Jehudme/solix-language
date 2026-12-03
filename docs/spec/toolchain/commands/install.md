# `solix install` — Local Store, Bundled Stdlib & VS Code Installation

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/commands/pkg.rs`, [`crates/solix-toolchain/src/cli.rs`](../../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Installs `.slxp` packages (`install package`), standalone `.slxb` binaries (`install binaries`), embedded stdlib bundles (`--bundled`), or the official VS Code extension (`--vscode`).

### Synopsis
```bash
solix install [package|binaries] [PATH] [--bundled] [--vscode] [-f, --force] [--profile <PROFILE>] [--pkg-dir <DIR>]
```

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Dispatcher](../cli/dispatcher.md) — Global routing & `--version`.
- [Package Store](../store/package_store.md) — Target local store paths.
- [Bundled Bootstrap](../store/bundled_bootstrap.md) — `--bundled` extraction mechanics.
- [VS Code Extension](../services/vscode/extension.md) — `--vscode` VSIX installation.

### Used By / Referenced From
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introductory showcase.
