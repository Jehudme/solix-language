# `solix list` — Local Store Inventory & Inspection

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/commands/pkg.rs`, [`crates/solix-toolchain/src/cli.rs`](../../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Enumerates installed packages (`package`) and standalone binaries (`binaries`) in `~/.solix/` with target kinds, versions, sizes, and digests.

### Synopsis
```bash
solix list [-f, --filter <TEXT>] [--profile <PROFILE>] [-k, --kind <package|binaries>] [--sort <name|version|size>] [-r, --reverse] [--json] [-o, --output <PATH>] [--pkg-dir <DIR>]
```

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Dispatcher](../cli/dispatcher.md) — Global routing & `--version`.
- [Package Store](../store/package_store.md) — Scanned local store.
- [Local Registry](../store/registry.md) — Metadata source.

### Used By / Referenced From
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introductory showcase.
