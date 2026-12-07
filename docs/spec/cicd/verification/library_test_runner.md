# Standard Library Test Runner (`run_library_tests_with_recovery.py`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/ci/run_library_tests_with_recovery.py`](../../../../scripts/ci/run_library_tests_with_recovery.py) |
| **Last Verified** | `2026-12-07` |

## Summary

The standard library test runner executes `solix test ...` across every bundled Solix package under `libraries/` (including `solixlib` and `raylib`), building the `test` profile and running all discovered `test_*` / `TestRunner::test` entry points while automatically recovering from stale bytecode caches when compiler or VM runtime internals change. In multi-phase CI pipelines, cached library `build/` directories may have been compiled against an older bytecode layout or native ABI before a pull request modified `crates/solix-compilation` or `crates/solix-runtime`.

Instead of forcing an unconditional clean rebuild on every run or failing noisily on harmless cache skew, [`run_library_tests_with_recovery.py`](../../../../scripts/ci/run_library_tests_with_recovery.py) implements a two-phase execution and recovery loop per library. It first attempts to run tests with any existing cached artifacts; only if that initial attempt exits non-zero does it wipe the library's `build/` directory and recompile cleanly from source before deciding whether the test suite genuinely failed.

> [!NOTE]
> For how the `solix build` command compiles packages under `--profile test` and manages artifact caches, see the [Build Command Specification](../../toolchain/commands/build.md) and [CI Workflow](../workflows/ci.md).

This design preserves fast incremental CI feedback when runtime ABIs are stable while guaranteeing zero false negatives when opcode encodings, container formats, or native stdlib shims evolve. Ephemeral package resolution is isolated into a dedicated `--pkg-dir` directory so concurrent or repeated CI runs never pollute the user's global package store.

## Discovery and Ephemeral Package Isolation

Before scanning any libraries, `main` resolves `--solix-binary` and verifies that it exists as a regular executable file (`os.X_OK`), exiting immediately with status `1` if missing or non-executable.

```bash
python3 scripts/ci/run_library_tests_with_recovery.py \
  --solix-binary ./target/debug/solix \
  --libraries-dir libraries
```

| Flag / Exit Code | Default | Behavior |
| :--- | :--- | :--- |
| `--solix-binary <path>` | Required | Path to the compiled `solix` toolchain executable. |
| `--libraries-dir <dir>` | `libraries` | Root directory scanned lexicographically for immediate subdirectories containing `manifest.yaml`. |
| `--pkg-dir <dir>` | `$RUNNER_TEMP/solix_test_pkg_cache` (or `/tmp/solix_test_pkg_cache`) | Ephemeral package store isolating test installs from `~/.solix/`. |
| Exit `0` / `1` | — | Exits `0` when all libraries pass (initially or after clean recompilation); exits `1` if binary is invalid or any library fails after clean rebuild. |

Any immediate subdirectory lacking `manifest.yaml` is skipped cleanly with a diagnostic log message, and each valid library runs with its working directory set to the library root.

## Two-Phase Test and Recovery Algorithm

For each discovered library, `test_library_with_recovery` invokes `<solix-binary> test <library_dir> --pkg-dir <ephemeral_pkg_dir>` and captures both `stdout` and `stderr`. If this initial invocation returns exit code `0`, the library is marked as passing immediately without discarding any cached artifacts.

When the initial run returns a non-zero exit code, the runner logs a warning alongside the captured `stdout` and `stderr` output, diagnosing the failure as a potential stale cache or bytecode ABI mismatch. It then removes `<library_dir>/build` recursively using `shutil.rmtree(..., ignore_errors=True)` and re-executes the exact same `solix test <library_dir> --pkg-dir <ephemeral_pkg_dir>` command from clean source.

> [!IMPORTANT]
> If the clean recompilation pass succeeds with exit code `0`, the runner logs a notice confirming that the initial failure was caused by stale prebuilt bytecode matching an older runtime ABI and treats the library as passing. If the clean recompilation still fails, the runner logs both `stderr` and `stdout` as a fatal error and records the library name in `failed_libraries`.

After all subdirectories under `--libraries-dir` have been evaluated, `main` checks `failed_libraries`. If one or more libraries failed even after clean recompilation from source, the runner prints the full list of failing library names to `stderr` and exits with status `1`; otherwise, it prints a final success summary and exits with status `0`.

## References

### Uses / Redirects To
- [Verification Index](README.md) — Indexes all CI verification gates and test runners.
- [CI Workflow](../workflows/ci.md) — Invokes `run_library_tests_with_recovery.py` after building the `solix` toolchain binary.
- [Build Command Specification](../../toolchain/commands/build.md) — Defines `solix build --profile test` and `--pkg-dir` compilation behavior.

### Used By / Referenced From
- [Verification Index](README.md) — Lists this specification as the normative reference for `run_library_tests_with_recovery.py`.
- [CICD Architecture](../../../architecture/cicd.md) — Describes how standard library integration tests fit into multi-phase CI verification.
