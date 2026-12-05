# `solix check` — Semantic & Dependency Verification

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/workflow.rs`](../../../../crates/solix-toolchain/src/commands/workflow.rs), [`crates/solix-toolchain/src/commands/compile.rs`](../../../../crates/solix-toolchain/src/commands/compile.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The `solix check` subcommand performs fast static verification of a Solix project without running bytecode optimization, bytecode emission, or native Cargo/CMake builds. It delegates to `CompilationPipeline::check()`, validating dependency resolution, lexing, parsing, symbol discovery, type checking, and `private`/`public` visibility rules across the selected manifest profile.

> [!NOTE]
> `solix check` exercises the front-end stages documented in the [Compilation Pipeline](../../compilation/pipeline/README.md) specification and all six passes of the [Binder](../../compilation/pipeline/binder/README.md). If you need phase timing or JSON metrics during a check run, pass `--check` to [`solix compile`](compile.md).

## Synopsis

```bash
solix check [PATH] [OPTIONS]
```

## Options & Flags

Positional arguments:
- `[PATH]`: Optional project root directory containing `manifest.yaml` (default: `.`).

| Flag / Alias | Value | Default | Description |
| :--- | :--- | :--- | :--- |
| `-p`, `--profile` | `<PROFILE>` | `debug` | Target manifest build profile to verify (`debug`, `release`, `test`, or custom). |
| `--pkg-dir` | `<DIR>` | `~/.solix/packages` | Override the local package store root directory for dependency resolution. |
| `--no-verify` (`--ignore-checksum`) | flag | `false` | Bypass cryptographic SHA-256 checksum verification on resolved dependencies and native libraries. |

## Behavioral Workflow

1. **Manifest Discovery & Source Collection:** Canonicalizes `[PATH]` and searches upward (stopping at `.git` or the user's home directory) for `manifest.yaml`, resolves `--profile` (default `debug`), and collects all `.slx` source files from the profile's `sources` directories.
2. **Front-End Pipeline Execution:** Instantiates `ClientModuleSolver` against `--pkg-dir` (enforcing SHA-256 verification unless `--no-verify` or profile `verify_checksum: false` is set) and runs `CompilationPipeline::check()`, halting immediately after semantic binding without emitting `.slxb` bytecode.
3. **Output & Exit Codes:** Prints `Check passed (0 errors)` and exits with code `0` when all passes succeed. Emits source-spanned diagnostics and exits non-zero if any manifest, dependency, lexer, parser, or binder error occurs.

> [!CAUTION]
> Passing `--no-verify` (`--ignore-checksum`) disables cryptographic SHA-256 verification of dependency packages and native libraries. Reserve it for local development and never enable it in untrusted CI or release verification pipelines; see [Checksum Verification](../../compilation/dependency_system/checksum_verification.md).

## Usage Examples

Type-check the current project under the default `debug` profile:

```bash
solix check
```

```text
Check passed (0 errors)
```

Verify the `release` profile of a project against an isolated CI package store:

```bash
solix check ./services/api --profile release --pkg-dir /ci/solix-store
```

```text
Check passed (0 errors)
```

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
