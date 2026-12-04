# CLI Lifecycle Test Matrix (`test_cli_lifecycle_matrix.py`, `test_scaffold.py`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/tests/test_cli_lifecycle_matrix.py`](../../../../scripts/tests/test_cli_lifecycle_matrix.py), [`scripts/tests/test_scaffold.py`](../../../../scripts/tests/test_scaffold.py) |
| **Last Verified** | `2026-12-03` |

## Summary

The CLI lifecycle test matrix provides hermetic, end-to-end verification of the `solix` toolchain binary across Linux, macOS, and Windows runners. Rather than testing individual subcommands in isolation against mocked state, [`test_cli_lifecycle_matrix.py`](../../../../scripts/tests/test_cli_lifecycle_matrix.py) executes a continuous 14-phase developer workflow in a fresh temporary directory—from scaffolding a new project and formatting source code through building, running on the VM, inspecting containers, exporting/installing/listing/uninstalling packages, generating offline documentation, cleaning caches, and checking daemon protocol entrypoints.

Complementing the full binary matrix, [`test_scaffold.py`](../../../../scripts/tests/test_scaffold.py) unit-tests `solix_scaffold.py` directly to guarantee that newly scaffolded projects resolve and pin the active bundled `solix` standard library version accurately, honor `--no-std` freestanding mode, and respect explicit dependency version overrides.

> [!NOTE]
> Every active subcommand defined in `crates/solix-toolchain/src/cli.rs` is required to appear in `test_cli_lifecycle_matrix.py`, a mandate enforced automatically by [Governance & Docs Unit Tests](governance_tests.md). For individual flag contracts, see the [Toolchain Commands Index](../../toolchain/commands/README.md).

To prevent host environment contamination, `run_full_lifecycle_matrix` isolates `SOLIX_HOME` inside the temporary workspace, sets `SOLIX_FORCE_EMBEDDED_ASSETS=1` so embedded stdlib and documentation assets are exercised directly, and routes package store operations through an ephemeral store directory.

## Binary Resolution and Hermetic Execution

The runner resolves the `solix` executable via `resolve_solix_binary` in strict precedence: `--solix-binary`, `SOLIX_BIN`, `target/release/solix` or `target/debug/solix` (`.exe` on Windows), and `shutil.which("solix")`.

```bash
# Run full 14-phase CLI lifecycle matrix (Linux with Docker native builds)
python3 scripts/tests/test_cli_lifecycle_matrix.py --solix-binary ./target/debug/solix

# Run pure-Solix lifecycle matrix (macOS / Windows / no-Docker hosts)
python3 scripts/tests/test_cli_lifecycle_matrix.py \
  --solix-binary ./target/debug/solix --pure-solix-only

# Run standalone scaffold unit tests
python3 -m unittest scripts/tests/test_scaffold.py -v
```

| Flag / Mode | Default | Behavior |
| :--- | :--- | :--- |
| `--solix-binary <path>` | Auto-resolved | Explicit path to the `solix` executable (`main()` exits `1` if missing; `unittest` skips via `SkipTest`). |
| `--pure-solix-only` | `false` | Executes all 14 lifecycle phases while skipping Docker-backed `solix new native` plugin builds. |
| Exit `0` / `1` | — | Exits `0` when all 14 phases and negative failure checks match expectations; exits `1` on first failing step. |

Each command invocation passes through `execute_step` (asserting exit code `0`) or `execute_step_expecting_failure` (asserting non-zero exit for negative checks such as `solix fmt --check` on unformatted code).

> [!IMPORTANT]
> Hermetic isolation via `SOLIX_HOME` and `SOLIX_FORCE_EMBEDDED_ASSETS=1` ensures that CI runners test the exact standard library and offline documentation portal embedded inside the compiled `solix` binary rather than stale files in `~/.solix/`.

## The 14-Phase Command Lifecycle Matrix

Phase 1 scaffolds a fresh package with `solix new package` and, unless `--pure-solix-only` is set, exercises `solix new native` for Rust and C backends alongside `solix init` and `solix add` workflows. Phases 2 and 3 validate source formatting (`solix fmt` and `solix fmt --check`) and project documentation generation (`solix doc` in both HTML and Markdown formats).

Phases 4 and 5 exercise compilation and VM execution. `solix build` runs across `debug`, `release`, and `test` profiles (including building `libraries/solixlib` under `--profile test`) and `solix check` static validation, while `solix run` executes the compiled `.slxarc` archive across runtime flags including `--safe`, `--metrics`, `--heap-size`, `--max-stack`, `--cycle-collector`, and `--verbose`.

Phases 6 through 11 cover direct compilation, inspection, and package distribution. `solix compile` is tested in both single-source and package modes, followed by `solix info` (`--disasm`, `--json`, `--api`) to verify container metadata and disassembly output. `solix export` produces distributable package and binary archives, `solix install` installs them into the ephemeral package store, `solix list` queries the store with `--kind`, `--profile`, `--filter`, `--sort`, and `--json`, and `solix uninstall` removes both package and binary entries cleanly.

Phases 12 through 14 validate offline portal materialization, workspace hygiene, and IDE protocol entrypoints. `solix wiki` is tested with `--no-open`, `--path`, `--output`, and `--search`, `solix clean` verifies both `--cache-only` and full build cleanup, and `solix lsp --help` and `solix dap --help` confirm that the language server and debug adapter subcommands are wired and responsive.

## Bundled Standard Library Scaffold Unit Tests

`TestSolixScaffold` in [`scripts/tests/test_scaffold.py`](../../../../scripts/tests/test_scaffold.py) tests `solix_scaffold.py` independently of the compiled Rust binary. `test_parse_bundled_package_version_prefers_release_and_rejects_invalid` confirms that `parse_bundled_package_version` selects the `release` profile version over `debug` when both exist in `bundled_manifest.json` and returns `None` for malformed JSON or missing package names.

`test_generate_project_pins_active_bundled_solix_version` creates a temporary `SOLIX_BUNDLED_PACKAGES_DIR` containing a synthetic `bundled_manifest.json`, invokes `generate_project(..., no_native=True)`, and asserts that the generated `manifest.yaml` pins the bundled `solix` version rather than a hardcoded fallback. Finally, `test_generate_project_no_std_and_explicit_override` verifies that `no_std=True` omits `solix:` from `manifest.yaml` entirely, whereas passing `dependencies=["solix@4.5.6"]` writes the explicit version override.

## References

### Uses / Redirects To
- [Verification Index](README.md) — Indexes all CI verification specifications and test runners.
- [Toolchain Commands Index](../../toolchain/commands/README.md) — Normative reference for every `solix` CLI subcommand and flag exercised by the 14-phase matrix.
- [CI Workflow](../workflows/ci.md) — Invokes `test_cli_lifecycle_matrix.py` across target platforms after building the toolchain binary.

### Used By / Referenced From
- [Verification Index](README.md) — Lists this specification as the normative reference for `test_cli_lifecycle_matrix.py` and `test_scaffold.py`.
- [Governance & Docs Unit Tests (`test_governance_and_docs.py`)](governance_tests.md) — Asserts that `test_cli_lifecycle_matrix.py` is registered in CI and covers every active subcommand in `cli.rs`.
- [CICD Architecture](../../../architecture/cicd.md) — Describes how the CLI lifecycle matrix validates end-to-end toolchain behavior.
