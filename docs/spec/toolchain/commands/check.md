# `solix check` — Semantic & Dependency Verification

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/commands/compile.rs`, [`crates/solix-toolchain/src/cli.rs`](../../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Executes `CompilationPipeline::check()` (`DependencyResolution` -> `Lexer` -> `Parser` -> `Binder`) over a project profile without emitting bytecode containers.

### Synopsis
```bash
solix check [PATH] [-p, --profile <PROFILE>] [--pkg-dir <DIR>] [--no-verify]
```
* **Defaults:** `PATH = .`, `--profile debug`. `--no-verify` (`--ignore-checksum`) skips SHA-256 verification.

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Dispatcher](../cli/dispatcher.md) — Global routing & `--version`.
- [Pipeline Index](../../compilation/pipeline/README.md) — Runs semantic check pipeline.
- [Binder Index](../../compilation/pipeline/binder/README.md) — Full semantic validation passes.

### Used By / Referenced From
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introductory showcase.
