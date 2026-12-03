# `solix test` — Project Test Suite Execution

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/workflow.rs`](../../../../crates/solix-toolchain/src/commands/workflow.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix test` command compiles a Solix project under its test build profile and executes every discovered test function in an isolated Virtual Machine instance. Rather than requiring developers to maintain a separate test harness binary manually, `solix test` builds the full project archive—including any declared native Rust, C, or C++ libraries—and inspects the primary bytecode container's function table to discover and run test entrypoints automatically.

Mechanically, `execute_test` in [`crates/solix-toolchain/src/commands/workflow.rs`](../../../../crates/solix-toolchain/src/commands/workflow.rs) resolves the project root directory, parses `manifest.yaml` (or `manifest.toml`), validates the requested profile (defaulting to `test`), and delegates artifact compilation to [Project Builder](../../compilation/bundling/project_builder.md). Once `build/<profile>/<name>.slxp` (or `.slxarc`) is produced, `solix test` extracts the archive into a temporary directory, bootstraps bundled standard library packages into the local [Package Store](../store/package_store.md), and scans the primary `BinaryProgram` for zero-argument functions whose short symbol name begins with `test_`.

> [!NOTE]
> Each discovered test function runs in a fresh `VirtualMachine` initialized with a `32MB` virtual heap, standard console builtins (`print`, `println`, `Console::print`, `Console::println`), and all native and secondary binaries from the built archive, ensuring test cases cannot pollute each other's heap state.

If no `test_*` functions match, `solix test` falls back to the profile's configured `entrypoint` symbol (such as `TestRunner::test`) when present in the primary binary; if still no candidates exist, it prints `"No matching test functions found."` and exits cleanly with status `0`. When tests do run, the driver reports per-test pass/fail status with millisecond timings and exits with code `1` if any test traps or fails, or `0` when all tests pass.

## Synopsis & Discovery Mechanics

```bash
solix test [PATH] [-p, --profile <PROFILE>] [--filter <PATTERN>] [--pkg-dir <DIR>] [--no-verify] [--jit <MODE>]
```

The optional `[PATH]` positional argument specifies the project root directory containing `manifest.yaml` and defaults to the current directory (`.`). If the current working directory has been deleted or is inaccessible, `resolve_project_directory` emits an explicit diagnostic instructing the user to `cd` into an existing directory or supply an explicit project path.

Test discovery operates directly over `primary_program.functions` in the compiled archive. For every function entry, `solix test` extracts the trailing segment after the last `::` namespace separator and checks two invariants: the short name must start with `test_` and `func_info.param_count` must equal `0`. Functions taking parameters are skipped during automatic discovery. Only if zero `test_*` functions are discovered (after applying any `--filter` substring check) does the runner check whether `resolved_profile.entrypoint` matches an exact function symbol or `::<entrypoint>` suffix in the primary binary.

> [!IMPORTANT]
> Because `solix test` invokes `execute_build` prior to discovery, test-only sources or `TestRunner::test` entrypoints must be reachable under the selected profile's `sources` configuration in `manifest.yaml`.

## Flag Reference & Runtime Behavior

The `-p, --profile <PROFILE>` flag selects which manifest profile to build and execute, defaulting to `"test"`. Passing a custom profile name resolves that profile from `manifest.yaml`, builds into `build/<profile>/`, and uses that profile's configured `entrypoint` as the fallback if no `test_*` functions are found.

The `--filter <PATTERN>` flag restricts automatic test discovery to functions whose full symbol name contains `<PATTERN>` as a substring. Filtering is case-sensitive and is evaluated against `func_info.symbol` (including class or namespace qualifiers such as `MathTests::test_addition`), allowing targeted execution of a single test class or specific test case.

The `--pkg-dir <DIR>` flag overrides the local package store root directory used when bootstrapping bundled packages and instantiating `ClientModuleSolver` for dependency resolution. The `--no-verify` flag (with visible alias `--ignore-checksum`) bypasses cryptographic SHA-256 checksum verification inside each test VM's `RuntimeOptions` when loading dependencies or native libraries.

The `--jit <MODE>` flag accepts `off`, `tiered`, or `eager` and applies a global Cranelift JIT mode override both to `execute_build` during compilation and to each test's `RuntimeOptions` during execution. When `--jit` is omitted, each test function executes according to the JIT mode stamped into its compiled binary metadata by the profile.

## References

### Uses / Redirects To
- [Commands Index](README.md) — Lists all 19 Solix CLI subcommands and links to each command specification.
- [CLI Dispatcher](../cli/dispatcher.md) — Documents global CLI argument parsing and subcommand dispatch.
- [Project Builder](../../compilation/bundling/project_builder.md) — Specifies the build phases invoked by `solix test` to produce the test `.slxp` archive.
- [Package Store](../store/package_store.md) — Describes the local package store directory overridden by `--pkg-dir`.
- [Virtual Machine](../../runtime/embedding/virtual_machine.md) — Details VM frame execution and runtime error handling for each isolated test run.

### Used By / Referenced From
- [Commands Index](README.md) — Indexes `solix test` as the project test suite execution command.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introduces `solix test` in the beginner CLI workflow guide.
