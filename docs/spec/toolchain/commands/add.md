# `solix add` — Dependency Manifest Registration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/commands/pkg.rs`, [`crates/solix-toolchain/src/cli.rs`](../../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Resolves a package requirement in the local store and adds/updates its typed `DependencySpec` entry in `manifest.yaml`.

### Synopsis
```bash
solix add <SPEC> [--path <DIR>] [--dep-profile <PROFILE>] [--visibility <private|public>] [--pkg-dir <DIR>]
```
* **Defaults:** `--path .`, `--dep-profile release`, `--visibility private`.

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Dispatcher](../cli/dispatcher.md) — Global routing & `--version`.
- [Requirement Syntax](../../compilation/dependency_system/requirement_syntax.md) — Dependency specifier syntax.
- [Visibility Rules](../../compilation/project_config/visibility_rules.md) — `private` vs `public` export rules.

### Used By / Referenced From
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introductory showcase.
