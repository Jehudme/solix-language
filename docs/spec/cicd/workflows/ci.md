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

When a pull request originates from an external fork, GitHub Actions restricts `GITHUB_TOKEN` to read-only permissions, preventing `ci.yml` from posting PR comments or applying labels directly. Instead of using `pull_request_target`, `ci.yml` uploads structured audit, coverage, and benchmark artifacts with a 1-day retention window so [Fork PR Discussion Sync Workflow (`pr-discussion-sync.yml`)](pr_discussion_sync.md) can synchronize discussion state safely in a subsequent `workflow_run`.

> [!IMPORTANT]
> Third-party actions in `ci.yml` **MUST** pin full 40-character commit SHAs alongside `# vX.Y.Z` comments, enforced by `zizmor` in the `security-audit` job and by [PR & Release Governance (`GL-0014`)](../../../guidelines/pr-and-release-governance.md).

## Triggers, Concurrency & Permissions

The workflow triggers on three event families: `pull_request` targeting `dev` (for `opened`, `synchronize`, `reopened`, and `ready_for_review` activity types), a weekly `schedule` (`"0 6 * * 1"`, Monday at 06:00 UTC) for recurring dependency and workflow security re-scans, and manual `workflow_dispatch`. A dynamic `run-name` formats either `CI | PR #<number> (<head_ref>)` for pull requests or `CI | <ref_name> (<event_name>)` for scheduled and manual runs.

Concurrency is scoped to `${{ github.workflow }}-${{ github.ref }}`. In-progress runs are canceled automatically (`cancel-in-progress: ${{ github.ref != 'refs/heads/dev' }}`) on feature and PR refs so rapid force-pushes do not queue stale builds, while runs on `refs/heads/dev` are never canceled mid-flight.

Top-level `permissions:` grants only `contents: read`. Only three jobs declare elevated job-level permissions: `pr-risk-audit`, `coverage`, and `pr-benchmark` add `pull-requests: write` and `issues: write` for sticky PR comments and labels, and `codeql` adds `security-events: write` for SARIF upload.

## Job DAG & Path Gating

The workflow forms a two-tier directed acyclic graph (DAG) rooted at `pr-risk-audit` and `security-audit`:

1. **`pr-risk-audit` (`Sensitive-Path Risk Audit`):** Runs on `ubuntu-latest` for `pull_request` events targeting `dev`. For same-repo PRs it checks out `github.sha`, whereas for fork PRs it checks out `github.base_ref` so untrusted fork code is never executed during metadata inspection. It provisions Python via [Composite Setup Action (`solix-setup`)](solix_setup.md), fetches the PR file list via `gh api --paginate repos/${REPO_NAME}/pulls/${PR_NUMBER}/files`, runs `scripts/ci/pr_risk_audit.py` (see [PR Risk Audit](../verification/pr_risk_audit.md)), and runs `scripts/ci/detect_changed_subsystems.py` (see [Subsystem Detection](../verification/subsystem_detection.md)) to emit `has_codeql_changes`, `has_crates`, `has_libraries`, `has_vscode`, `has_docs`, `benchmarks_needed`, and `docs_only`. It uploads the `pr-risk-audit` artifact (`report.json`, `advisory.md`, `pr_number.txt`, `changed_files.json`) and, for same-repo PRs, upserts or deletes the `<!-- solix-pr-risk-audit -->` sticky comment and `sensitive` label.
2. **`security-audit` (`Security & Supply-Chain Audit`):** Runs in parallel with `pr-risk-audit` on `ubuntu-latest` for `schedule`, `workflow_dispatch`, and `pull_request` targeting `dev`. It restores `~/.cache/solix-ci-tools` (`actions/cache`), downloads and SHA-256-verifies `actionlint` v1.7.12, runs `zizmorcore/zizmor-action` v0.9.2 (`persona: regular`, `annotations: true`), and executes SHA-256-verified `cargo-deny` v0.19.0 (`cargo-deny check`) and `cargo-audit` v0.23.0 (`cargo-audit audit --deny warnings --ignore RUSTSEC-2025-0141`).
3. **`codeql` (`CodeQL (${{ matrix.language }})`):** Depends on `pr-risk-audit` and runs a `fail-fast: false` matrix over `actions` and `python`. It executes on `schedule`, `workflow_dispatch`, or when `pr-risk-audit` succeeds with `has_codeql_changes == 'true'` (`.github/` or `.py` file changes).
4. **`lint-and-docs` (`Lint, Formatting & Documentation Gate`):** Depends on `pr-risk-audit` and runs on `ubuntu-latest` for `workflow_dispatch` and `pull_request` targeting `dev` (using `fetch-depth: 0` for git diff checks). It sets up Rust (`rustfmt`, `clippy`), Cargo cache (`ci-linux`), Python, and Node.js via `solix-setup`, then enforces `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and strict production safety Clippy lints (`-D clippy::unwrap_used -D clippy::expect_used -D clippy::panic -D clippy::min_ident_chars` excluding `solix-tests`). It then runs [Doc Sync Gate](../verification/doc_sync_gate.md) (`scripts/ci/doc_sync_check.py --base` and `--all-docs`), [Doc Verification](../verification/doc_verification.md) (`scripts/ci/verify_docs.py`), [Doc Link Audit](../verification/doc_link_audit.md) (`scripts/ci/verify_doc_links.py`), [Docs Site Builder](../publishing/docs_site_builder.md) (`scripts/docs/build_docs_site.py`), [Governance Tests](../verification/governance_tests.md) (`python3 -m unittest discover -s scripts/tests -v`), and VS Code extension checks (`npm ci`, `compile`, `test:unit`, `test:contract`, `test:grammar`, `package`, verifying `build/solix-language.vsix`). Finally, it uploads `crates/solix-toolchain/assets/docs/` as the `staged-offline-docs` artifact (1-day retention).
5. **`test-matrix` (`Test Matrix (${{ matrix.os }})`):** Depends on `pr-risk-audit` and `lint-and-docs`, running across `[ubuntu-latest, macos-latest, windows-latest]` (`fail-fast: false`) unless `docs_only == 'true'` on a PR. Each runner enables `core.longpaths` on Windows, restores `solix-setup` with `restore-bundled-libs: "true"`, installs OS packages (`cmake`, `libgl1-mesa-dev`, X11 headers, `lua5.4`, `luajit`, `gcc` on Linux; `cmake`, `lua` on macOS), downloads `staged-offline-docs`, builds `solix`, and on Linux builds host bundled libraries on cache miss and runs [Library Test Runner](../verification/library_test_runner.md) (`scripts/ci/run_library_tests_with_recovery.py`). All OSes execute `cargo test --workspace --all-targets`, the C/C++ FFI CTest suite (`ffi/c`), standalone embedded `solix wiki` verification (asserting `internals` and `guidelines` exclusion), `scripts/bench/solix_bench.py verify`, [FFI Runner](../verification/ffi_runner.md) (`scripts/tests/run_ffi_suite.py`, `--standalone-only` on non-Linux), [CLI Lifecycle Runner](../verification/cli_lifecycle_runner.md) (`scripts/tests/test_cli_lifecycle_matrix.py`, `--pure-solix-only` on non-Linux), and headless VS Code LSP/DAP JSON-RPC tests (`npm test`). Linux additionally runs `solix list` and `examples/breakout` build/run smoke tests.
6. **`coverage` (`Workspace Code Coverage Gate`):** Depends on `pr-risk-audit` and `lint-and-docs`, running on `ubuntu-latest` when `docs_only != 'true'` (or on `workflow_dispatch`). It installs `llvm-tools-preview`, caches `cargo-llvm-cov` v0.9.1 (SHA-256 verified), downloads `staged-offline-docs`, runs `cargo llvm-cov --workspace --all-targets --ignore-filename-regex '(/rustc/|/tests/)' --fail-under-lines 55 --summary-only`, and invokes `scripts/ci/render_coverage_summary.py` (see [Coverage Gate](../verification/coverage_gate.md)). On PRs, it uploads `pr-coverage-report` (`coverage.md`, `coverage.json`, `pr_number.txt`) and upserts the `<!-- solix-pr-coverage -->` sticky comment on same-repo PRs.
7. **`pr-benchmark` (`PR Performance Benchmark (vs dev)`):** Depends on `pr-risk-audit` and `lint-and-docs`, running on `ubuntu-latest` only for PRs targeting `dev` when `benchmarks_needed == 'true'`. It resolves `origin/dev` SHA, caches the `origin/dev` release binary (`solix-dev-bench-bin-${{ runner.os }}-${{ steps.dev-sha.outputs.sha }}`), builds the PR head release binary (and `dev` worktree binary on cache miss), and runs `scripts/bench/solix_bench.py` (`--pin-cpu --warmup 2 --iterations 5 --solix-only`) followed by `compare --same-host --min-delta-ms 0.5` (see [Benchmark Comparison](../benchmarks/comparison.md)). It appends the hardware variance warning, writes to `$GITHUB_STEP_SUMMARY`, uploads `pr-benchmark-report`, and upserts `<!-- solix-pr-benchmark -->` on same-repo PRs.

> [!WARNING]
> Because `test-matrix`, `coverage`, and `pr-benchmark` are gated by `needs.lint-and-docs.result == 'success'`, any formatting, Clippy, documentation sync, or Python unit test failure aborts downstream compilation and test execution immediately.

## Artifacts & Failure Modes

Short-lived artifacts (`retention-days: 1`) decouple expensive generation steps from downstream consumers and fork PR synchronization: `staged-offline-docs` passes compiled HTML documentation from `lint-and-docs` to `test-matrix`, `coverage`, and `pr-benchmark`, while `pr-risk-audit`, `pr-coverage-report`, and `pr-benchmark-report` carry Markdown/JSON payloads for `pr-discussion-sync.yml`.

Sticky comment updates on same-repo PRs wrap `gh api` calls in error-handling guards or `if: always()` upload blocks so transient GitHub API errors never mask underlying test or benchmark results. Conversely, binary integrity failures (SHA-256 mismatch on `actionlint`, `cargo-deny`, `cargo-audit`, or `cargo-llvm-cov`), coverage drops below 55% lines, or strict Clippy violations fail their respective jobs hard and block merge under `dev` branch protection.

---

## References

### Uses / Redirects To
- [Workflows Index](README.md) — Parent category index for all GitHub Actions workflows.
- [Composite Setup Action (`solix-setup`)](solix_setup.md) — Shared composite action invoked by `pr-risk-audit`, `lint-and-docs`, `test-matrix`, `coverage`, and `pr-benchmark`.
- [Fork PR Discussion Sync Workflow (`pr-discussion-sync.yml`)](pr_discussion_sync.md) — Consumes uploaded `pr-risk-audit`, `pr-coverage-report`, and `pr-benchmark-report` artifacts for external fork PRs.
- [Verification Index](../verification/README.md) — Detailed specifications for `pr_risk_audit.py`, `detect_changed_subsystems.py`, `doc_sync_check.py`, `verify_docs.py`, `verify_doc_links.py`, `render_coverage_summary.py`, and test runners.
- [Benchmarks Index](../benchmarks/README.md) — Detailed specifications for `solix_bench.py` verification and same-host PR comparison.
- [Docs Site Builder](../publishing/docs_site_builder.md) — Offline HTML portal builder run in `lint-and-docs` and verified in `test-matrix`.

### Used By / Referenced From
- [Workflows Index](README.md) — Lists `ci.yml` as the primary repository validation workflow.
- [Dependabot Auto-Merge Workflow (`dependabot-auto-merge.yml`)](dependabot_auto_merge.md) — Triggers on `workflow_run` completion of `Solix Continuous Integration`.
- [Fork PR Discussion Sync Workflow (`pr-discussion-sync.yml`)](pr_discussion_sync.md) — Triggers on `workflow_run` completion of `Solix Continuous Integration`.
- [Production Release Workflow (`release.yml`)](production_release.md) — Verifies that `ci.yml` check runs succeeded on `origin/dev` before promoting to `master`.
