# `solix uninstall` — Local Store Package & Binary Removal

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/commands/pkg.rs`, [`crates/solix-toolchain/src/cli.rs`](../../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Removes installed packages (`uninstall package`) or binaries (`uninstall binaries`) from the local `~/.solix/` store and `registry.json`.

### Synopsis
```bash
solix uninstall [package|binaries] [SPEC] [--pkg-dir <DIR>]
```

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Dispatcher](../cli/dispatcher.md) — Global routing & `--version`.
- [Package Store](../store/package_store.md) — Removes stored package directories.
- [Local Registry](../store/registry.md) — Updates `registry.json` entries.

### Used By / Referenced From
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introductory showcase.
