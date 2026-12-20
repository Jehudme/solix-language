# Continuous Integration Workflow (`ci.yml`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`.github/workflows/ci.yml`](../../../../.github/workflows/ci.yml) |
| **Last Verified** | `2026-12-03` |

## Summary

The Continuous Integration workflow (`.github/workflows/ci.yml`, named `Solix Continuous Integration`) serves as the primary pre-merge quality, security, and performance gate for the repository. It validates every pull request targeting `dev`, re-runs weekly supply-chain and CodeQL scans on a scheduled cadence, and supports manual `workflow_dispatch` execution for full-workspace verification. Rather than running every expensive build and benchmark unconditionally, the workflow begins with a fast metadata and path-detection phase that classifies changed files and routes downstream jobs according to actual risk and subsystem impact.

Security and least-privilege isolation shape the workflow's permission and checkout model. The top-level `permissions:` block restricts `contents` to `read`, while individual jobs elevate only the exact scopes they require (`pull-requests: write` and `issues: write` for sticky PR comments and labels, or `security-events: write` for CodeQL SARIF uploads). All third-party actions pin immutable 40-character commit SHAs alongside `# vX.Y.Z` version comments, and every checkout disables credential persistence (`persist-credentials: false`).

When a pull request originates from an external fork, GitHub Actions restricts `GITHUB_TOKEN` to read-only permissions, preventing `ci.yml` from posting PR comments or applying labels directly without exposing `pull_request_target`.

> [!IMPORTANT]
> Third-party actions in `ci.yml` **MUST** pin full 40-character commit SHAs alongside `# vX.Y.Z` comments, enforced by `zizmor` in the `security-audit` job and by [PR & Release Governance (`GL-0014`)](../../../guidelines/pr-and-release-governance.md).

## Triggers, Concurrency & Permissions

The workflow triggers on three event families: `pull_request` targeting `dev`, a weekly Monday `schedule` (`0 6 * * 1` UTC) for recurring supply-chain scans, and manual `workflow_dispatch`. A dynamic `run-name` formats `CI | PR #<number> (<head_ref>)` for pull requests or `CI | <ref_name> (<event_name>)` otherwise.

```yaml
on:
  pull_request:
    branches: [dev]
    types: [opened, synchronize, reopened, ready_for_review]
  schedule:
    - cron: "0 6 * * 1"
  workflow_dispatch:

permissions:
  contents: read

concurrency:
  group: ${{ github.workflow }}-${{ github.ref }}
  cancel-in-progress: ${{ github.ref != 'refs/heads/dev' }}
```

In-progress runs cancel automatically on feature and PR refs so rapid pushes do not queue stale builds, while `refs/heads/dev` runs never cancel mid-flight. Only four jobs elevate beyond `contents: read`: `pr-risk-audit`, `coverage`, and `pr-benchmark` add `pull-requests: write` and `issues: write`, while `codeql` adds `security-events: write`.

## Job DAG & Path Gating

The workflow forms a two-tier DAG rooted at `pr-risk-audit` and `security-audit`, routing expensive build, coverage, CodeQL, and benchmark jobs using outputs emitted during path classification.

```mermaid
flowchart LR
    PRA["pr-risk-audit"]
    SEC["security-audit"]
    CQL["codeql (actions, python)"]
    LNT["lint-and-docs"]
    TST["test-matrix (ubuntu, macos, windows)"]
    COV["coverage"]
    BMK["pr-benchmark"]

    PRA -->|"has_codeql_changes == true or schedule/dispatch"| CQL
    PRA -->|"PR to dev or dispatch"| LNT
    PRA -->|"docs_only != true"| TST
    LNT -->|"success"| TST
    PRA -->|"docs_only != true"| COV
    LNT -->|"success"| COV
    PRA -->|"benchmarks_needed == true"| BMK
    LNT -->|"success"| BMK
```

### Job Summary Table

| Job | Runner | Needs | Condition | Key Artifacts / Secrets |
| :--- | :--- | :--- | :--- | :--- |
| `pr-risk-audit` | `ubuntu-latest` | — | `pull_request` targeting `dev` | Uploads `pr-risk-audit`; `github.token` (`pull-requests: write`, `issues: write`) |
| `security-audit` | `ubuntu-latest` | — | `schedule`, `workflow_dispatch`, or `pull_request` targeting `dev` | Cache `~/.cache/solix-ci-tools`; `contents: read` |
| `codeql` | `ubuntu-latest` (`actions`, `python`) | `pr-risk-audit` | `!cancelled()` and (`schedule`, `workflow_dispatch`, or `has_codeql_changes == 'true'`) | SARIF upload (`security-events: write`) |
| `lint-and-docs` | `ubuntu-latest` | `pr-risk-audit` | `workflow_dispatch` or `pull_request` targeting `dev` | Uploads `staged-offline-docs`; `contents: read` |
| `test-matrix` | `ubuntu-latest`, `macos-latest`, `windows-latest` | `pr-risk-audit`, `lint-and-docs` | `lint-and-docs == 'success'` and (`workflow_dispatch` or `docs_only != 'true'`) | Downloads `staged-offline-docs`; restores `solix-bundled` cache |
| `solixlib-compat` | `ubuntu-latest` | `pr-risk-audit`, `lint-and-docs`, `test-matrix` | `vars.ENABLE_SOLIXLIB_COMPAT == 'true'` (temporarily disabled during unified FFI migration) | Downloads `solix-bin-ubuntu-latest`; runs historical `solix-*-test.slxp` releases (`--jit off`, `--jit tiered`) |
| `coverage` | `ubuntu-latest` | `pr-risk-audit`, `lint-and-docs` | `lint-and-docs == 'success'` and (`workflow_dispatch` or `docs_only != 'true'`) | Downloads `staged-offline-docs`; uploads `pr-coverage-report`; `github.token` |
| `pr-benchmark` | `ubuntu-latest` | `pr-risk-audit`, `lint-and-docs` | `lint-and-docs == 'success'`, `pull_request` to `dev`, and `benchmarks_needed == 'true'` | Downloads `staged-offline-docs`; caches `origin/dev` binary; uploads `pr-benchmark-report` |

### `pr-risk-audit` (`Sensitive-Path Risk Audit`)

Checks out `github.sha` for same-repo PRs or `github.base_ref` for fork PRs so untrusted fork code is never executed during metadata inspection. It provisions Python via [Composite Setup Action (`solix-setup`)](solix_setup.md) and fetches the PR file list with `gh api --paginate repos/${REPO_NAME}/pulls/${PR_NUMBER}/files`.

Next, it runs `scripts/ci/pr_risk_audit.py` (see [PR Risk Audit](../verification/pr_risk_audit.md)) and `scripts/ci/detect_changed_subsystems.py` (see [Subsystem Detection](../verification/subsystem_detection.md)) to emit `has_codeql_changes`, `has_crates`, `has_libraries`, `has_vscode`, `has_docs`, `benchmarks_needed`, and `docs_only`. It uploads `pr-risk-audit` (`report.json`, `advisory.md`, `pr_number.txt`, `changed_files.json`) and, on same-repo PRs, upserts or deletes the `<!-- solix-pr-risk-audit -->` sticky comment and `sensitive` label.

### `security-audit` (`Security & Supply-Chain Audit`)

Runs in parallel with `pr-risk-audit` on `ubuntu-latest`. It restores `~/.cache/solix-ci-tools` (`actions/cache`) and downloads SHA-256-verified release binaries on cache miss.

The job executes four scanners: `actionlint` v1.7.12, `zizmorcore/zizmor-action` v0.9.2 (`advanced-security: false`, `annotations: true`, `persona: regular`), `cargo-deny` v0.19.0 (`cargo-deny check`), and `cargo-audit` v0.23.0 (`cargo-audit audit --deny warnings --ignore RUSTSEC-2025-0141`).

### `codeql` (`CodeQL (${{ matrix.language }})`)

Runs a `fail-fast: false` matrix over `actions` and `python` using `github/codeql-action/init` and `analyze` v4.39.5. On pull requests, it executes only when `pr-risk-audit` detects `.github/` or `.py` file changes (`has_codeql_changes == 'true'`).

### `lint-and-docs` (`Lint, Formatting & Documentation Gate`)

Checks out the repository with `fetch-depth: 0` and provisions Rust (`rustfmt`, `clippy`), Cargo cache (`ci-linux`), Python, and Node.js via `solix-setup`. It enforces `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and strict production Clippy lints (`-D clippy::unwrap_used -D clippy::expect_used -D clippy::panic -D clippy::min_ident_chars`, excluding `solix-tests`).

It then validates documentation and editor tooling: [Doc Sync Gate](../verification/doc_sync_gate.md) (`doc_sync_check.py --base` and `--all-docs`), [Doc Verification](../verification/doc_verification.md) (`verify_docs.py`, `verify_error_code_tests.py`, and `verify_stdlib_test_coverage.py`), [Doc Link Audit](../verification/doc_link_audit.md) (`verify_doc_links.py`), [Docs Site Builder](../publishing/docs_site_builder.md) (`build_docs_site.py`), [Governance Tests](../verification/governance_tests.md) (`unittest discover -s scripts/tests -v`), and VS Code extension checks (`npm ci`, `compile`, `test:unit`, `test:contract`, `test:grammar`, `package` producing `build/solix-language.vsix`). Finally, it uploads `crates/solix-toolchain/assets/docs/` as `staged-offline-docs`.

### `test-matrix` (`Test Matrix (${{ matrix.os }})`)

Executes across `[ubuntu-latest, macos-latest, windows-latest]` (`fail-fast: false`) whenever a run is not `docs_only`. It enables `core.longpaths` on Windows, restores `solix-setup` with `restore-bundled-libs: "true"`, installs OS packages (`cmake`, OpenGL/X11 headers, `lua5.4`, `luajit`, `gcc` on Linux; `cmake`, `lua` on macOS), downloads `staged-offline-docs`, and builds `solix`.

### `solixlib-compat` (`Multi-Version solixlib:test VM Compatibility Gate`)

Currently gated on `vars.ENABLE_SOLIXLIB_COMPAT == 'true'` while temporarily disabled during the unified FFI migration (avoids `actionlint` constant-`false` `[if-cond]` errors). When enabled, downloads `solix-bin-ubuntu-latest` from `test-matrix`, queries `Jehudme/solix-standart` releases for published `solix-*-test.slxp` test-profile packages, and executes each historical release on the PR's newly built VM under both `--jit off` and `--jit tiered`. Standalone package repositories (`solix-standart`, `solix-raylib`) reuse `.github/workflows/reusable-package-release.yml`, which provisions `cross` and optional `apt_packages` / `platform` overrides before running `solix build`.

All OSes run `cargo test --workspace --all-targets`, the C/C++ FFI CTest suite (`ffi/c`), standalone embedded `solix wiki` verification, `scripts/bench/solix_bench.py verify`, [FFI Runner](../verification/ffi_runner.md) (`--standalone-only` on non-Linux), [CLI Lifecycle Runner](../verification/cli_lifecycle_runner.md) (`--pure-solix-only` on non-Linux), and headless VS Code LSP/DAP tests (`npm test`, plus `xvfb-run -a npm run test:e2e` on Linux).

### `coverage` (`Workspace Code Coverage Gate`)

Runs on `ubuntu-latest` for non-`docs_only` runs. It provisions `llvm-tools-preview`, caches SHA-256-verified `cargo-llvm-cov` v0.9.1, downloads `staged-offline-docs`, and builds bundled libraries on cache miss before compiling `solix`.

The job enforces `cargo llvm-cov --workspace --all-targets --ignore-filename-regex '(/rustc/|/tests/)' --fail-under-lines 55 --summary-only` and invokes `scripts/ci/render_coverage_summary.py` (see [Coverage Gate](../verification/coverage_gate.md)). On PRs, it uploads `pr-coverage-report` (`coverage.md`, `coverage.json`, `pr_number.txt`) and upserts `<!-- solix-pr-coverage -->` on same-repo PRs.

### `pr-benchmark` (`PR Performance Benchmark (vs dev)`)

Runs on `ubuntu-latest` for PRs targeting `dev` when `benchmarks_needed == 'true'`. It resolves `origin/dev` SHA, restores or builds the `origin/dev` release binary via a temporary `git worktree` cached under `solix-dev-bench-bin-${{ runner.os }}-${{ steps.dev-sha.outputs.sha }}`, and builds the PR head release binary.

Both binaries run through `scripts/bench/solix_bench.py run --pin-cpu --warmup 2 --iterations 5 --solix-only` followed by `compare --same-host --min-delta-ms 0.5` (see [Benchmark Comparison](../benchmarks/comparison.md)). It appends the CI hardware variance warning, writes to `$GITHUB_STEP_SUMMARY`, uploads `pr-benchmark-report`, and upserts `<!-- solix-pr-benchmark -->` on same-repo PRs.

### Reusable Package Release (`.github/workflows/reusable-package-release.yml`)

External package repositories (`Jehudme/solix-standart`, `Jehudme/solix-raylib`, and scaffolded `solix new` projects) call `.github/workflows/reusable-package-release.yml`, which defaults `profile` to `release`, `solix_version` (compiler version) to `latest`, `target_version` to the tag without leading `v`, `run_tests` to `false`, and optionally accepts `apt_packages`, `platform`, and `extra_build_args`.

> [!WARNING]
> Because `test-matrix`, `coverage`, and `pr-benchmark` are gated by `needs.lint-and-docs.result == 'success'`, any formatting, Clippy, documentation sync, or Python unit test failure aborts downstream compilation and test execution immediately.

## Artifacts & Failure Modes

Short-lived artifacts (`retention-days: 1`) decouple expensive generation steps from downstream consumers: `staged-offline-docs` passes compiled HTML documentation from `lint-and-docs` to `test-matrix`, `coverage`, and `pr-benchmark`, and `solix-bin-<os>` shares the compiled `solix` binary per OS.

Sticky comment updates on same-repo PRs wrap `gh api` calls in error-handling guards or `if: always()` upload blocks so transient GitHub API errors never mask underlying test or benchmark results. Conversely, binary integrity failures (SHA-256 mismatch on `actionlint`, `cargo-deny`, `cargo-audit`, or `cargo-llvm-cov`), coverage drops below 55% lines, or strict Clippy violations fail their respective jobs hard and block merge under `dev` branch protection.

---

## References

### Uses / Redirects To
- [Workflows Index](README.md) — Parent category index for all GitHub Actions workflows.
- [Composite Setup Action (`solix-setup`)](solix_setup.md) — Shared composite action invoked by `pr-risk-audit`, `lint-and-docs`, `test-matrix`, `coverage`, and `pr-benchmark`.
- [Verification Index](../verification/README.md) — Detailed specifications for `pr_risk_audit.py`, `detect_changed_subsystems.py`, `doc_sync_check.py`, `verify_docs.py`, `verify_doc_links.py`, `render_coverage_summary.py`, and test runners.
- [Benchmarks Index](../benchmarks/README.md) — Detailed specifications for `solix_bench.py` verification and same-host PR comparison.
- [Docs Site Builder](../publishing/docs_site_builder.md) — Offline HTML portal builder run in `lint-and-docs` and verified in `test-matrix`.

### Used By / Referenced From
- [Workflows Index](README.md) — Lists `ci.yml` as the primary repository validation workflow.
- [Dependabot Auto-Merge Workflow (`dependabot-auto-merge.yml`)](dependabot_auto_merge.md) — Triggers on `workflow_run` completion of `Solix Continuous Integration`.
- [Production Release Workflow (`release.yml`)](production_release.md) — Verifies that `ci.yml` check runs succeeded on `origin/dev` before promoting to `master`.
