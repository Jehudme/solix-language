# `solix test` - Project Test Suite Execution

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/workflow.rs`](../../../../crates/solix-toolchain/src/commands/workflow.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-06` |

## Summary

The `solix test` command compiles a Solix project under its `test` profile (including any declared native Rust, C, or C++ libraries), inspects the primary compiled binary's function table, and executes every discovered zero-argument `test_*` function in an isolated Virtual Machine instance.

> [!NOTE]
> Each discovered test function is resolved by symbol in the loaded `RuntimeContext`, runs static initializers (`initialize_statics()`), and executes in a fresh `VirtualMachine` initialized with a `32MB` virtual heap, standard console builtins (`print`, `println`, `Console::print`, `Console::println`), and all native and secondary binaries from the built archive, ensuring tests cannot pollute each other's heap state or invoke the package entrypoint.

## Synopsis

```bash
solix test [PATH] [OPTIONS]
```

## Options & Flags

Positional arguments:
- `[PATH]`: Optional project root directory containing `manifest.yaml` (default: `.`).

| Flag / Alias | Value | Default | Description |
| :--- | :--- | :--- | :--- |
| `-p`, `--profile` | `<PROFILE>` | `test` | Target manifest profile to build and execute. |
| `--filter` | `<PATTERN>` | `None` | Case-sensitive substring filter matched against full test symbol names (e.g., `MathTests::test_add`). |
| `--pkg-dir` | `<DIR>` | `~/.solix/packages` | Override the local package store root directory for dependency resolution. |
| `--no-verify` (`--ignore-checksum`) | flag | `false` | Bypass cryptographic SHA-256 checksum verification for dependencies and native libraries. |
| `--jit` | `<off\|tiered\|eager>` | Profile metadata | Global Cranelift JIT mode override applied to both the build and each test VM instance. |
| `--thread-mode` | `<os\|fiber>` | `.slxb` header (`os`) | Override guest `new Thread()` execution mode for test execution. |
| `--entry-thread-mode` | `<os\|fiber>` | `fiber` | Override host entrypoint execution mode (`fiber` default, or `os`). |

## Behavioral Workflow

1. **Build & Archive Extraction:** `execute_test` resolves `[PATH]`, validates the requested profile in `manifest.yaml` (default `test`), and invokes `solix build` to produce `build/<profile>/<name>.slxp`. The archive is extracted into a temporary directory and bundled standard library packages are verified in the local store.
2. **Test Discovery & Fallback:** The driver scans `primary_program.functions`, extracting the trailing identifier after the last `::`. Every function whose short name starts with `test_` and whose `param_count == 0` is selected (filtered by `--filter` if provided). If zero `test_*` functions match, the runner falls back to the profile's configured `entrypoint` (such as `TestRunner::test`) if present in the binary.
3. **Isolated Execution & Exit Codes:** Each selected test executes in its own `VirtualMachine` (via `with_entry_point`) with per-test pass/fail status and millisecond timings printed to `stdout`. A test fails if it traps with a runtime error, returns `false`, or returns a non-zero integer (`i32`/`i64`) or sets a non-zero VM exit code. If no matching tests or fallback entrypoint exist, `solix test` prints `"No matching test functions found."` and exits `0`. Otherwise it exits `0` when all tests succeed and `1` if any test traps or fails.

> [!IMPORTANT]
> Because `solix test` delegates compilation to `solix build`, test sources or `TestRunner::test` entrypoints must be included under the selected profile's `sources` in `manifest.yaml`.

## Usage Examples

Run all discovered `test_*` functions in the current project:

```bash
solix test
```

```text
Running 3 test(s)...
  PASS  MathTests::test_addition (0.4 ms)
  PASS  MathTests::test_division (0.3 ms)
  PASS  ParserTests::test_literals (1.1 ms)
Test result: ok. 3 passed; 0 failed.
```

Run only tests matching a substring filter with Cranelift JIT disabled for deterministic debugging:

```bash
solix test ./my_project --filter MathTests --jit off
```

```text
Running 2 test(s)...
  PASS  MathTests::test_addition (0.5 ms)
  PASS  MathTests::test_division (0.4 ms)
Test result: ok. 2 passed; 0 failed.
```

---

## References

### Uses / Redirects To
- [Commands Index](README.md): Lists all 19 Solix CLI subcommands and links to each command specification.
- [CLI Dispatcher](../cli/dispatcher.md): Documents global CLI argument parsing and subcommand dispatch.
- [Project Builder](../../compilation/bundling/project_builder.md): Specifies the build phases invoked by `solix test` to produce the test `.slxp` archive.
- [Package Store](../store/package_store.md): Describes the local package store directory overridden by `--pkg-dir`.
- [Virtual Machine](../../runtime/embedding/virtual_machine.md): Details VM frame execution and runtime error handling for each isolated test run.

### Used By / Referenced From
- [Commands Index](README.md): Indexes `solix test` as the project test suite execution command.
- [CLI Overview Guide](../../../guide/03_cli_overview.md): Introduces `solix test` in the beginner CLI workflow guide.
