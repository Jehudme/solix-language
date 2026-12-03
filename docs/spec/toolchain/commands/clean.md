# `solix clean` — Build Artifact & Cache Cleanup

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/commands/clean.rs`, [`crates/solix-toolchain/src/cli.rs`](../../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Removes generated `build/` artifacts and `build/.cache/` native/package caches with preview support.

### Synopsis
```bash
solix clean [PATH] [--cache-only] [--dry-run]
```
* **Defaults:** `PATH = .`. Use `--cache-only` to retain `.slxp`/`.slxb` build outputs while purging `.cache/`, or `--dry-run` to inspect removals safely.

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Dispatcher](../cli/dispatcher.md) — Global routing & `--version`.
- [Package Cache](../store/package_cache.md) — Cleaned local & project caches.

### Used By / Referenced From
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introductory showcase.
