# `solix check` — Semantic & Dependency Verification

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/workflow.rs`](../../../../crates/solix-toolchain/src/commands/workflow.rs), [`crates/solix-toolchain/src/commands/compile.rs`](../../../../crates/solix-toolchain/src/commands/compile.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix check` subcommand performs fast static verification of a Solix project without running bytecode optimization, bytecode emission, or native Cargo/CMake builds. Implemented in `execute_check` inside [`crates/solix-toolchain/src/commands/workflow.rs`](../../../../crates/solix-toolchain/src/commands/workflow.rs), it constructs a `CompilePackageArgs` request with `check: true` and delegates to `execute_compile_package`, which resolves the target profile in `manifest.yaml` and runs `CompilationPipeline::check()`.

By stopping the compiler pipeline immediately after semantic binding, `solix check` validates dependency resolution, lexical tokenization, AST parsing, symbol discovery, type checking, and `private` versus `public` visibility rules while skipping all codegen and `.slxb` serialization overhead. When all passes succeed, it prints `Check passed (0 errors)` and exits with status code `0`; if any phase emits diagnostics, it renders them with source spans and aborts with a non-zero exit status.

> [!NOTE]
> `solix check` exercises the front-end stages documented in the [Compilation Pipeline](../../compilation/pipeline/README.md) specification and all six passes of the [Binder](../../compilation/pipeline/binder/README.md). If you need phase timing or JSON metrics during a check run, pass `--check` to [`solix compile`](compile.md) instead.

### Synopsis

```bash
solix check [PATH] [-p, --profile <PROFILE>] [--pkg-dir <DIR>] [--no-verify]
```

## Argument & Flag Mechanics

The optional positional `PATH` argument identifies the project root directory containing `manifest.yaml` and defaults to the current working directory (`"."`). `execute_compile_package` canonicalizes `PATH` and searches upward (stopping at `.git` or the user's home directory) to locate the enclosing manifest, then collects all `.slx` source files from the directories configured in the active profile's `sources` list.

Profile selection and dependency resolution are controlled by `-p` / `--profile <PROFILE>` and `--pkg-dir <DIR>`. The `-p` / `--profile` flag selects which profile from `manifest.yaml` to verify—such as `debug`, `release`, or `test`—and defaults to `"debug"`, which is ideal for rapid iteration because it includes `src` sources without requiring release-mode optimizations. The `--pkg-dir <DIR>` flag overrides the local package store root (`~/.solix/packages/`) used by `ClientModuleSolver` when resolving profile dependencies.

Integrity verification during dependency loading is governed by `--no-verify` (which also exposes the visible alias `--ignore-checksum`). By default, `solix check` enforces cryptographic SHA-256 checksum verification on resolved dependencies and native libraries unless the selected profile disables `verify_checksum` in `manifest.yaml`. Passing `--no-verify` bypasses those checksum checks for local development against modified or unsigned artifacts.

> [!CAUTION]
> Passing `--no-verify` (`--ignore-checksum`) disables cryptographic SHA-256 verification of dependency packages and native libraries. Reserve it for local development and never enable it in untrusted CI or release verification pipelines; see [Checksum Verification](../../compilation/dependency_system/checksum_verification.md) for details.

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Parent CLI subcommand registry indexing all 19 `solix` commands.
- [CLI Dispatcher](../cli/dispatcher.md) — Documents top-level `clap` parsing and command routing.
- [Pipeline Index](../../compilation/pipeline/README.md) — Specifies the full `CompilationPipeline::check()` phase sequence.
- [Binder Index](../../compilation/pipeline/binder/README.md) — Details the six semantic analysis passes executed during `solix check`.
- [Checksum Verification](../../compilation/dependency_system/checksum_verification.md) — Explains the SHA-256 integrity checks bypassed by `--no-verify`.

### Used By / Referenced From
- [Commands Index](README.md) — Lists `solix check` as the project semantic verification command.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Demonstrates `solix check` in the everyday edit-check-build loop.
