# CICD Architecture

| Field | Value |
| :--- | :--- |
| **Tier** | Architecture |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`.github/`](../../.github/), [`scripts/`](../../scripts/) |
| **Last Verified** | `2026-12-03` |

## Summary

The CICD Architecture governs Solix's automated verification, security auditing, documentation parity enforcement, cross-language performance benchmarking, dependency automation, and multi-platform release engineering. Rather than coupling daily code integration with package publishing or trusting unverified branch merges, the architecture enforces a dual-trunk Git topology separating the protected integration trunk (`dev`) from the immutable production release trunk (`master`), anchored by rulesets codified in [PR and Release Governance](../guidelines/pr-and-release-governance.md) and [Branching Conventions](../guidelines/branching-conventions.md). Every contributor topic branch and Dependabot update targets `dev` via pull request under strict up-to-date status checks, whereas promotion from `dev` to `master` executes exclusively through explicit maintainer-dispatched release automation.

At the security and trust boundary, the continuous integration pipeline pairs path-gated job scheduling with fail-closed supply-chain controls and single-pass pull request execution. Because `dev` enforces `pull_request`-only merges (blocking direct `git push origin dev` even for administrators) and requires branches to be current with `origin/dev` before merging, [ci.yml](../../.github/workflows/ci.yml) executes its full lint, security, test, coverage, and benchmark stages on `pull_request` events without re-running duplicate test suites on post-merge `push` events to `dev`. Third-party GitHub Actions are pinned to immutable 40-character commit SHAs accompanied by exact version comments audited by `zizmor`, workflows declare top-level `permissions: contents: read`, and untrusted fork pull requests never execute inside privileged `pull_request_target` workflows.

Across code, documentation, and runtime verification layers, dedicated Python orchestrators inside [scripts/](../../scripts/) coordinate Cargo workspace tooling, C/C++ CMake FFI SDKs, standard library packages, Node.js VS Code extensions, and comparative language runtimes. Subsystem detection in [detect_changed_subsystems.py](../../scripts/ci/detect_changed_subsystems.py) skips multi-OS build matrices, coverage gates, and benchmarks when a pull request edits exclusively documentation, while [doc_sync_check.py](../../scripts/ci/doc_sync_check.py), [verify_docs.py](../../scripts/ci/verify_docs.py), [verify_doc_links.py](../../scripts/ci/verify_doc_links.py), and [build_docs_site.py](../../scripts/docs/build_docs_site.py) guarantee zero semantic drift across CLI commands, flags, diagnostic codes, FFI exports, and embedded offline documentation portals. Execution gates across Linux, macOS, and Windows then exercise workspace unit/property tests, C/C++ CTest suites, self-healing stdlib test runners, 14-phase CLI lifecycle matrices, headless VS Code LSP/DAP protocol tests, a 55% LLVM line coverage floor, and CPU-pinned same-host regression benchmarks.

In the distribution layer, the CICD Architecture acts as the integration and packaging fabric uniting all peer Solix domains. It builds the `solix` CLI binary and embeds static HTML documentation for the [Toolchain Architecture](toolchain.md), validates compiler outputs and `.slxp` packaging contracts for the [Compilation Architecture](compilation.md), and verifies register VM execution, Cranelift JIT tiers, ARC reclamation, and `solix_vm_*` FFI boundaries for the [Runtime VM Architecture](runtime.md). Verified commits landing on `dev` feed both rolling nightly pre-releases via [dev-release.yml](../../.github/workflows/dev-release.yml) and coordinated `vX.Y.Z` production releases across `crates.io`, `cargo-dist` installers, GitHub Releases, and the GitHub Wiki via [release.yml](../../.github/workflows/release.yml). Full operational schemas for individual scripts and workflows are indexed under the [CICD Specifications Index](../spec/cicd/README.md).

> [!IMPORTANT]
> Pull requests MUST target `dev` with strict up-to-date status checks enabled, and third-party actions across `.github/` MUST pin full 40-character commit SHAs alongside exact release comments. Automated `dev` builds NEVER publish to `crates.io`; crate publishing, `vX.Y.Z` tagging, `cargo-dist` installers, and `master -> dev` `[skip ci]` synchronization occur exclusively through on-demand dispatch of [release.yml](../../.github/workflows/release.yml).

---

## Workflow Topology, Triggers, and Shared Runner Infrastructure

Five cooperating GitHub Actions workflows under [`.github/workflows/`](../../.github/workflows/) separate pull-request verification, fork comment synchronization, dependency maintenance, rolling nightly pre-releases, and production releases into isolated permission scopes and concurrency domains. Every workflow declares top-level `permissions: contents: read` as a baseline invariant verified by automated unit tests, restricting elevated write scopes (`pull-requests: write`, `issues: write`, `security-events: write`, or `contents: write`) strictly to individual jobs that mutate PR metadata, SARIF security reports, release tags, or wiki snapshots.

```mermaid
flowchart TD
    TopicPR["Contributor PR targeting dev"] -->|"pull_request (opened/sync/reopened/ready)"| CI["ci.yml: Solix Continuous Integration"]
    ScheduleDispatch["Weekly Cron / workflow_dispatch"] --> CI
    CI -->|"Same-Repo PR: direct gh api upsert"| PRComments["Sticky Risk, Coverage & Benchmark Comments"]
    DependabotPR["Dependabot PR targeting dev"] --> CI
    CI -->|"workflow_run success / push dev"| AutoMerge["dependabot-auto-merge.yml: Approve, Update Branch & Squash"]
    MergeToDev["Merged PR / push to dev"] --> DevRelease["dev-release.yml: Rolling dev Tag, Tarballs & Telemetry"]
    MaintainerDispatch["Maintainer workflow_dispatch"] --> ProdRelease["release.yml: Bump, Verify, Promote dev -> master, Publish & Sync"]
    ProdRelease -->|"vX.Y.Z"| CratesIO["crates.io + cargo-dist + GitHub Release + Wiki"]
    ProdRelease -->|"chore(release) [skip ci] PR"| MergeToDev
```

### Dual-Trunk Trigger Discipline and Concurrency Serialization

Workflow triggers and concurrency controls are tuned to prevent wasted compute on superseded PR commits while preserving strict ordering on release trunks. In [ci.yml](../../.github/workflows/ci.yml), runs trigger on `pull_request` targeting `dev` for `opened`, `synchronize`, `reopened`, and `ready_for_review` events, on a weekly Monday `06:00 UTC` cron (`"0 6 * * 1"`) to re-scan RustSec advisories and workflow security rules against evolving upstream vulnerability databases, and on manual `workflow_dispatch`.

In contrast, rolling pre-releases in [dev-release.yml](../../.github/workflows/dev-release.yml) listen on `push` to `dev` and `workflow_dispatch` under `group: dev-release` with `cancel-in-progress: false`. Serializing `dev-release` executions without cancellation prevents overlapping merges from racing over `git tag -f dev HEAD` force-pushes or partially overwriting uploaded release archives (`--clobber`) while benchmark and LLVM coverage passes are running.

### Single-Pass PR Validation and Pre-Flight Check-Run Verification

Solix avoids running the full multi-platform CI matrix twice—once on the pull request and a second time after merging into `dev`—by enforcing strict up-to-date branch protection on `dev` combined with check-run auditing inside `release.yml`. Because every PR targeting `dev` must already sit on top of the latest `origin/dev` commit and pass all required checks before GitHub allows merging, the resulting state on `dev` matches the tested PR graph.

If the merge commit on `origin/dev` itself lacks direct check-runs (for instance after a squash or merge commit), `prepare-release` resolves the associated pull request via `repos/${REPO_NAME}/commits/${target_sha}/pulls` and validates check-runs directly against that PR's `head.sha`. Five exact job names must report `status == "completed"` and `conclusion == "success"`: `Lint, Formatting & Documentation Gate`, `Security & Supply-Chain Audit`, `Test Matrix (ubuntu-latest)`, `Test Matrix (macos-latest)`, and `Test Matrix (windows-latest)`.

### Fork Trust Isolation via Artifact-Driven Discussion Sync

External fork pull requests create a classic CI security dilemma: contributors need sticky PR feedback (risk advisories, coverage deltas, and benchmark tables), yet GitHub intentionally downgrades `GITHUB_TOKEN` on `pull_request` events from forks to read-only, while running `pull_request_target` on untrusted PR code risks secret exfiltration and repository tampering. Solix resolves this boundary by banning `pull_request_target` completely and splitting execution from comment mutation across two workflows linked by static artifacts.

```mermaid
sequenceDiagram
    participant PRAuthor as PR Author
    participant CI as ci.yml
    participant PR as Pull Request Thread

    PRAuthor->>CI: Open or synchronize PR targeting dev
    Note over CI: pr-risk-audit checks out base_ref and queries GitHub API files
    CI->>PR: Add/remove sensitive label and upsert/delete sticky Markdown comments (same-repo PRs)
```

Within `ci.yml`, `pr-risk-audit`, `coverage`, and `pr-benchmark` conditionally execute direct `gh api` comment mutations only when `github.event.pull_request.head.repo.fork == false` for `<!-- solix-pr-risk-audit -->`, `<!-- solix-pr-benchmark -->`, and `<!-- solix-pr-coverage -->` alongside `sensitive` label synchronization.

### Composite Runner Setup and Tool Binary Caching

Shared environment provisioning across `ci.yml`, `dev-release.yml`, and `release.yml` is centralized inside [solix-setup](../../.github/actions/solix-setup/action.yml). The composite action exposes boolean and string inputs controlling Rust toolchain installation (`enable-rust`, `rust-components`, `rust-targets` via `dtolnay/rust-toolchain`), Cargo target caching (`enable-rust-cache`, preferring `rust-cache-shared-key` before falling back to `rust-cache-prefix-key` or default `Swatinem/rust-cache` behavior), Python `3.12` provisioning (`enable-python` via `actions/setup-python`), Node.js `22` provisioning with npm caching bound to `editors/vscode/package-lock.json` (`enable-node` via `actions/setup-node`), and bundled standard library artifact restoration (`restore-bundled-libs`, `bundled-libs-key-prefix`).

When `restore-bundled-libs` is `"true"`, `solix-setup` restores `crates/solix-toolchain/assets/packages` via `actions/cache` keyed by `${{ inputs.bundled-libs-key-prefix }}-${{ runner.os }}-${{ hashFiles('libraries/**', 'crates/solix-common/src/**', 'crates/solix-compilation/src/**', 'crates/solix-toolchain/assets/scripts/**', 'scripts/release/build_default_libraries.py') }}` and surfaces `bundled-libs-cache-hit` as an action output. By hashing compiler source crates alongside library sources and build scripts, any change to `.slxb` bytecode encoding or `.slxp` packaging invalidates cached bundled libraries automatically while allowing unrelated PRs to reuse pre-compiled archives.

> [!NOTE]
> Exact job matrices, environment variables, input defaults, and step permissions for every workflow and composite action are specified under [Workflows Index](../spec/cicd/workflows/README.md), including [ci.md](../spec/cicd/workflows/ci.md), [solix_setup.md](../spec/cicd/workflows/solix_setup.md), [dev_release.md](../spec/cicd/workflows/dev_release.md), [production_release.md](../spec/cicd/workflows/production_release.md), and [dependabot_auto_merge.md](../spec/cicd/workflows/dependabot_auto_merge.md).

---

## Path Gating, Sensitive-Path Governance, and Supply-Chain Security

Every pull request entering `ci.yml` passes through Phase 1 triage in `pr-risk-audit` before heavy build or test runners are provisioned. On same-repository PRs the job checks out `github.sha`, whereas on external fork PRs it checks out `github.base_ref` with `persist-credentials: false`, ensuring untrusted fork commits cannot hijack the audit script itself.

```mermaid
flowchart LR
    PRFiles["PR File Manifest (gh api pulls/N/files)"] --> Detect["detect_changed_subsystems.py"]
    PRFiles --> Risk["pr_risk_audit.py (Always Exit 0)"]
    Detect -->|"has_codeql_changes == true"| CodeQL["codeql (actions + python)"]
    Detect -->|"All PRs targeting dev"| LintDocs["lint-and-docs (fmt, clippy, docs, unit)"]
    Detect -->|"All PRs & Schedules"| SecAudit["security-audit (actionlint, zizmor, cargo-deny, cargo-audit)"]
    LintDocs -->|"docs_only != true"| Matrix["test-matrix (Linux, macOS, Windows)"]
    LintDocs -->|"docs_only != true"| Coverage["coverage (>= 55% lines)"]
    LintDocs -->|"benchmarks_needed == true"| Bench["pr-benchmark (vs origin/dev)"]
    Risk -->|"Same-Repo PR"| DirectSticky["Sticky Risk Notice + sensitive Label"]
```

### Phase 1 Subsystem Detection and Docs-Only Short-Circuiting

Path routing in [detect_changed_subsystems.py](../../scripts/ci/detect_changed_subsystems.py) transforms the list of modified repository-relative paths into boolean GitHub Actions outputs (`has_crates`, `has_libraries`, `has_vscode`, `has_docs`, `benchmarks_needed`, `docs_only`, and `changed_files_count`). When invoked on an empty file list (for example during scheduled runs or manual `workflow_dispatch`), `analyze_changed_subsystems` fails open by setting all subsystem flags and `benchmarks_needed` to `true` and `docs_only` to `false`, guaranteeing complete validation.

Two derived invariants govern cost and safety trade-offs across the pipeline. First, changes under `scripts/` or `.github/` set `has_other_code`, which forces `has_crates`, `has_libraries`, and `has_vscode` to `true` and blocks `docs_only` from turning `true`, ensuring automation or governance edits still trigger full runtime verification.

### Non-Blocking CODEOWNERS Risk Auditing

Protected-path governance bridges [.github/CODEOWNERS](../../.github/CODEOWNERS) with the non-blocking classifier in [pr_risk_audit.py](../../scripts/ci/pr_risk_audit.py). Because contributors are encouraged to submit improvements to CI workflows, engineering guidelines, build scripts, and FFI layers, `pr_risk_audit.py` is invariant-bound to exit `0` across all inputs and only writes to `$GITHUB_STEP_SUMMARY` when passed `--step-summary`, preventing local unit tests from mutating workflow summaries.

When one or more tiers match, `pr_risk_audit.py` emits non-blocking `::warning` annotations per file, renders a concise `## Sensitive Paths Modified` Markdown table tagged with `<!-- solix-pr-risk-audit -->`, and outputs JSON listing the unified `sensitive` label (triggering mandatory `@Jehudme` CODEOWNER approval).

> [!CAUTION]
> Every workflow checkout explicitly sets `persist-credentials: false` unless pushing tags or sync commits with an explicit token, and untrusted fork PR code never runs inside privileged `pull_request_target` triggers or `pr-risk-audit` checkout steps.

### Supply-Chain Security, SHA Pinning, and Production Clippy Enforcement

Supply-chain integrity and Rust memory-safety guarantees are enforced continuously across `security-audit`, `codeql`, and `lint-and-docs`.

In parallel, `codeql` runs `github/codeql-action/init` and `analyze` across `actions` and `python` (`fail-fast: false`, publishing SARIF under `security-events: write`) whenever `.github/` or `*.py` files change or on weekly Monday scans.

> [!NOTE]
> Formal contracts covering path detection outputs, risk tier regexes, and Dependabot configuration reside under [Verification Index](../spec/cicd/verification/README.md), specifically [subsystem_detection.md](../spec/cicd/verification/subsystem_detection.md) and [pr_risk_audit.md](../spec/cicd/verification/pr_risk_audit.md).

---

## Zero-Drift Documentation Verification and Offline Portal Staging

Solix treats specifications, CLI documentation, error catalogs, and offline HTML wiki bundles as compiled build artifacts governed by [Documentation Update Protocol](../guidelines/documentation-update-protocol.md) and [Common Documentation Standard](../guidelines/authoring-docs.md). Inside `lint-and-docs`, four sequential verification layers confirm that no Rust, C, Solix stdlib, VS Code, or script change lands out of sync with repository documentation before multi-platform test matrices execute.

### Code-to-Doc Trigger Matrix and GL-0011 Compliance

First, [doc_sync_check.py](../../scripts/ci/doc_sync_check.py) inspects modified files relative to `origin/${BASE_REF_INPUT}` on pull requests (or `BEFORE_SHA` / `origin/dev` on dispatches) and runs `--all-docs` across the entire `docs/` tree. Against the resolved merge-base (`_resolve_base_revision`), `filter_non_dependency_files` evaluates `is_pure_dependency_bump_diff` for every changed file so automated or manual dependency upgrades do not trigger false documentation failures.

Every remaining substantive path is evaluated against the 14-rule `TRIGGER_MATRIX` covering CLI commands, lexing, parsing, binder, optimizer, emitter, register VM/bytecode, native FFI, project scaffolding/manifest, diagnostics, LSP/formatter, CI workflows, benchmarks, and governance/release scripts. Any rule matching modified code requires at least one modified path under its mapped `required_docs` targets.

### Mechanical Parity and Bidirectional Integrity Auditing

Second, [verify_docs.py](../../scripts/ci/verify_docs.py) and [verify_doc_links.py](../../scripts/ci/verify_doc_links.py) enforce mechanical source-to-spec parity across the workspace. `verify_docs.py` extracts every variant from `pub enum Commands` and every non-hidden `#[arg(long)]` attribute in `crates/solix-toolchain/src/cli.rs`, failing if any subcommand or `--long` flag lacks coverage under `docs/spec/toolchain/commands/`.

In addition, `check_diagnostic_message_hygiene` audits production diagnostic enums and builders (excluding `#[cfg(test)]` blocks) to block accidental Rust Debug `{:?}` formatting leaks or stale `manifest.toml` strings from surfacing to users, while `check_ffi_symbol_parity` confirms every exported `pub unsafe extern "C" fn solix_vm_*` in `crates/solix-runtime/src/native/ffi.rs` and every `static inline` `solix_vm_*` helper in `ffi/c/include/solix_ffi.h` appears in the [C SDK Reference](../spec/runtime/ffi/c_sdk.md).

### Static HTML Portal Compilation and Asset Handoff

Third, [build_docs_site.py](../../scripts/docs/build_docs_site.py) compiles all user-facing documentation—`docs/README.md`, `docs/guide/`, `docs/architecture/`, and `docs/spec/`, strictly excluding `docs/guidelines/` and `internals/`—into a standalone static HTML site staged at `crates/solix-toolchain/assets/docs/`. Relative `.md` hyperlinks rewrite deterministically to `.html` routes (`README.md` mapping to `index.html`), whereas links targeting repository files outside the user documentation tree (such as `.github/`, `scripts/`, `crates/`, or `docs/guidelines/`) rewrite to versioned `https://github.com/Jehudme/solix-language/blob/v<version>/...` URLs using the workspace version from `Cargo.toml`.

The builder renders responsive dark/light CSS (`assets/style.css`), nested collapsible sidebar trees (`assets/app.js`), GitHub Flavored Markdown alert boxes (`.callout-*`), Mermaid code blocks, build metadata (`manifest.json`), and a CORS-free client-side search index (`assets/search_index.js` defining `window.SOLIX_DOCS_INDEX`) so `file://` navigation works offline without running an HTTP daemon. `lint-and-docs` uploads `crates/solix-toolchain/assets/docs/` as the `staged-offline-docs` artifact (`retention-days: 1`), enabling downstream `test-matrix`, `coverage`, `pr-benchmark`, and release jobs to download identical static documentation assets for binary embedding.

### Python Governance Unit Suites and VS Code Packaging Gates

Fourth, `lint-and-docs` runs `python3 -m unittest discover -s scripts/tests -v` alongside static VS Code extension verification in `editors/vscode/`.

> [!NOTE]
> Individual gate contracts for these tools live in [doc_sync_gate.md](../spec/cicd/verification/doc_sync_gate.md), [doc_verification.md](../spec/cicd/verification/doc_verification.md), [doc_link_audit.md](../spec/cicd/verification/doc_link_audit.md), [governance_tests.md](../spec/cicd/verification/governance_tests.md), and [docs_site_builder.md](../spec/cicd/publishing/docs_site_builder.md).

---

## Multi-Platform Execution Matrix, FFI Verification, and Coverage Telemetry

After `lint-and-docs` passes on non-documentation pull requests (`docs_only != 'true'`) and manual dispatches, `ci.yml` executes cross-platform validation in `test-matrix` alongside workspace coverage gating in `coverage`.

```mermaid
flowchart TD
    LintPass["lint-and-docs Success & docs_only != true"] --> MatrixLinux["test-matrix (ubuntu-latest)"]
    LintPass --> MatrixMac["test-matrix (macos-latest)"]
    LintPass --> MatrixWin["test-matrix (windows-latest)"]
    LintPass --> CovJob["coverage (ubuntu-latest)"]
    MatrixLinux --> LibRecovery["run_library_tests_with_recovery.py"]
    MatrixLinux --> FullFFI["run_ffi_suite.py + test_cli_lifecycle_matrix.py"]
    MatrixMac --> HostStandalone["run_ffi_suite.py --standalone-only + --pure-solix-only"]
    MatrixWin --> HostStandalone
    MatrixLinux --> CoreSuites["cargo test + ffi/c CTest + solix wiki + bench verify"]
    MatrixMac --> CoreSuites
    MatrixWin --> CoreSuites
    CovJob --> LlvmCov["cargo llvm-cov >= 55% + render_coverage_summary.py"]
```

### Three-OS Runner Provisioning

The `test-matrix` job runs with `fail-fast: false` across `ubuntu-latest`, `macos-latest`, and `windows-latest` so platform-specific regressions surface independently in a single CI pass. Windows runners enable `git config --global core.longpaths true` before checkout; every runner calls `.github/actions/solix-setup` with OS-keyed Rust caches (`ci-test-${{ matrix.os }}`) and Node.js `22`. Linux runners install `cmake`, Mesa/X11 development headers (`libgl1-mesa-dev`, `libx11-dev`, `libxcursor-dev`, `libxrandr-dev`, `libxinerama-dev`, `libxi-dev`), `lua5.4`, `luajit`, and `gcc`, while macOS runners ensure `cmake` and `lua` via Homebrew.

### Workspace, C/C++ CTest, Embedded Portal, and Polyglot FFI Verification

Across all three operating systems, `test-matrix` runs four universal runtime checks with `SOLIX_BIN` exported to the freshly compiled `target/debug/solix(.exe)` binary: `cargo test --workspace --all-targets` (covering unit, integration, property, Zip-Slip, and embedded `solix wiki` test cases), the standalone C11/C++17 CTest suite (`cmake -S ffi/c -B build-ffi-c -DSOLIX_FFI_BUILD_TESTS=ON` followed by Release build and `ctest --output-on-failure`), isolated embedded portal extraction (`SOLIX_HOME="$ISOLATED_HOME" SOLIX_FORCE_EMBEDDED_ASSETS=1 solix wiki --no-open --path` and `--output`, asserting that `index.html` and `assets/search_index.js` exist while `internals/` and `guidelines/` do not), and `python3 scripts/bench/solix_bench.py verify` checking cross-engine output parity across benchmark workloads.

Cross-language ABI compatibility is validated end-to-end by [run_ffi_suite.py](../../scripts/tests/run_ffi_suite.py). Across Linux, macOS, and Windows, the suite configures and runs CTest on `ffi/c` (`-DBUILD_TESTING=ON -DSOLIX_NATIVE_BUILD=OFF`), executes `cargo test` on `ffi/rust`, runs standalone CMake CTest and Rust unit tests on `examples/ffi_dual_backend/natives/{cmake_backend,rust_backend}`, and scaffolds a temporary polyglot application (`solix new --no-native` followed by `solix new native` for `c`, `cpp`, and `rust` modules), verifying standalone CMake and Cargo builds for each generated bridge.

### End-to-End CLI Lifecycle Matrix and Headless IDE Protocol Tests

User-facing CLI behavior and editor protocol integration are verified through [test_cli_lifecycle_matrix.py](../../scripts/tests/test_cli_lifecycle_matrix.py) and `editors/vscode` headless JSON-RPC suites.

### LLVM Line Coverage Floor and Delta Telemetry

On Linux (`coverage` job), `ci.yml` configures `llvm-tools-preview`, caches `cargo-llvm-cov` `0.9.1`, restores `staged-offline-docs`, ensures `solix` is built, and runs `cargo llvm-cov --workspace --all-targets --ignore-filename-regex '(/rustc/|/tests/)' --fail-under-lines 55 --summary-only`. Any drop below 55% workspace line coverage fails the gate immediately. The captured summary text is passed to [render_coverage_summary.py](../../scripts/ci/render_coverage_summary.py) together with comma-separated changed paths from `git diff --name-only origin/dev...HEAD`.

---

## Cross-Language and Same-Host Performance Benchmarking

When pull requests alter `crates/`, `ffi/`, `Cargo.toml`, or `Cargo.lock` (`benchmarks_needed == 'true'`), `ci.yml` activates the `pr-benchmark` job to evaluate compiler and runtime deltas against `origin/dev` on identical runner hardware.

```mermaid
flowchart LR
    Workloads["benchmarks/workloads/ (16 Suites)"] --> Verify["solix_bench.py verify (RESULT: Checksum Parity)"]
    PRHead["PR Head Release Build (target/release/solix)"] --> Precompile["solix compile --profile release (.slxb + 3-Pass Compile Median)"]
    DevCache["Cached or git-worktree origin/dev Binary"] --> Precompile
    Precompile --> Runner["Isolated Child Runner (taskset -c 0 + 1ms /proc/pid/status RSS)"]
    Runner --> Baselines["pr_baseline.json & dev_baseline.json"]
    Baselines --> Compare["solix_bench.py compare (--same-host --min-delta-ms 0.5)"]
    Compare --> Report["Step Summary + <!-- solix-pr-benchmark --> / pr-benchmark-report"]
```

### Isolated Execution, Pre-Compilation, and Per-Process RSS Sampling

Noise isolation and accurate per-process memory attribution define `BenchmarkRunner` in `solix_bench.py`. Prior to measuring VM execution, `compile_solix_workload` invokes `solix compile` with `--profile release` to emit a cached `.slxb` binary (unless `--no-precompile` disables pre-compilation), executes one unmeasured filesystem-cache warmup invocation, and captures the median across three compilation passes as `compile_ms`.

When `--pin-cpu` is active on Linux, `execute_command` prefixes child invocations with `taskset -c 0` to keep execution on core 0. Crucially, to prevent `RUSAGE_CHILDREN` peak-memory counters from leaking high-water marks across successive workloads, `execute_command` launches a 1 ms polling daemon thread reading `/proc/<pid>/status` (`VmHWM:` and `VmRSS:`) while the child process lives, falling back to `psutil`, `resource`, or Windows `GetProcessMemoryInfo` (`PeakWorkingSetSize`) only when `/proc` telemetry is unavailable.

### Multi-Language Parity Engines and Baseline Comparison Algebra

`solix_bench.py` supports three subcommands: `verify`, `run`, and `compare`. Under `run`, workloads execute across `solix_fast`, optional `solix_safe` (`--mode safe` or `parity` passing `--safe`), and—when `--solix-only` is omitted—five comparative engines configured in `benchmarks/config.json`: CPython 3 (`python3`), Lua 5.4 executing `.luac` bytecode precompiled via `luac` (`compile_lua_workload`), LuaJIT (`luajit`), native C compiled via `gcc -O3 -lm` (`compile_c_workload`), and OpenJDK compiled via `javac` and executed on HotSpot (`compile_java_workload`).

Under `compare`, two-way baseline comparison (`compare_benchmarks`) pairs `previous` and `current` JSON baselines on the selected engine (`solix_fast` by default), computing VM speedup ratios (`previous_ms / current_ms`), percentage changes, `compile_ms` deltas, peak RSS deltas in MB, geometric mean speedup, and per-workload badges (`FASTER`, `STABLE`, or `SLOWER`).

### Same-Host PR Regression Benchmarking and Hardware Variance Advisories

Inside `ci.yml`'s `pr-benchmark` job, the runner guarantees apple-to-apple comparison by benchmarking the PR head release binary and `origin/dev`'s release binary back-to-back on the exact same virtualized runner (`--same-host --min-delta-ms 0.5 --solix-only`). To avoid rebuilding `origin/dev` redundantly across concurrent pull requests, `pr-benchmark` resolves `origin/dev`'s commit SHA and checks an `actions/cache` key `solix-dev-bench-bin-${{ runner.os }}-${{ steps.dev-sha.outputs.sha }}` covering `${{ runner.temp }}/dev-bench-bin`.

> [!TIP]
> Full subcommand options, workload inventory descriptions, and Markdown report schemas are specified under [Benchmarks Index](../spec/cicd/benchmarks/README.md), [harness.md](../spec/cicd/benchmarks/harness.md), [workloads.md](../spec/cicd/benchmarks/workloads.md), and [comparison.md](../spec/cicd/benchmarks/comparison.md).

---

## Dependabot Grouping, Automated Rebasing, and Dependency Bump Exemptions

Dependency freshness across Rust crates, GitHub Actions, and the VS Code extension is governed by [.github/dependabot.yml](../../.github/dependabot.yml) in tandem with [dependabot-auto-merge.yml](../../.github/workflows/dependabot-auto-merge.yml) and `doc_sync_check.py`. Together they ensure coupled dependencies upgrade atomically without overwhelming maintainers or violating `dev`'s strict up-to-date branch protection.

### Ecosystem Grouping, Cooldowns, and ABI Pinning

Dependabot monitors Cargo (`/`), GitHub Actions (`/`), and npm (`/editors/vscode`) on weekly Monday schedules targeting `dev` exclusively, enforcing a seven-day stability cooldown (`default-days: 7`) on new upstream releases so newly published compromised or broken packages settle before PR creation. To preserve binary `.slxb` serialization ABI compatibility on `bincode` 1.3.x, `bincode >= 2.0.0` is ignored in Cargo updates, matching workspace `bincode = "1.3"` and the `RUSTSEC-2025-0141` entry in `deny.toml`.

### Event-Driven Auto-Merge and Strict BEHIND Branch Recovery

Because `dev` enforces both *"Require branches to be up to date before merging"* and CODEOWNER review approval on `Cargo.toml`, `Cargo.lock`, and `.github/`, Dependabot PRs would otherwise stall waiting for manual approvals and repeated branch updates whenever other PRs merge to `dev`.

Authenticated via `secrets.RELEASE_TOKEN` (skipping gracefully with a `::warning` if unset), the job runs `gh pr list --base dev --author app/dependabot --state open` filtering out drafts and extracting `reviewDecision`, `autoMergeRequest`, `mergeStateStatus`, and `mergeable`.

### Structural Diff Exemptions in Documentation Sync

Pure dependency updates pass `doc_sync_check.py`'s `TRIGGER_MATRIX` automatically through `is_pure_dependency_bump_diff`. Instead of whitelisting Dependabot by author string—which could be bypassed if a dependency bump bundled non-dependency code—`doc_sync_check.py` inspects the actual git diff of every modified file against the merge-base. Lockfiles pass unconditionally, `Cargo.toml` and `package.json` diffs pass only when stripped non-dependency structures match identically, and `.github/workflows/*.yml` or `.github/actions/*/action.yml` diffs pass only when every non-empty `-`/`+` line matches `uses: <action>@<40-hex-sha>` with matching sorted action identifiers.

---

## Rolling Dev Pre-Releases and Production Release Train

Verified code landing on `dev` powers two distinct publishing pipelines: automated rolling nightly pre-releases in [dev-release.yml](../../.github/workflows/dev-release.yml) and maintainer-dispatched production releases promoting `dev -> master` in [release.yml](../../.github/workflows/release.yml). Both pipelines embed freshly generated `staged-offline-docs` (`build_docs_site.py`) and cross-compiled stdlib archives (`build_default_libraries.py`), while adhering strictly to the registry policy prohibiting automated `dev` snapshots from publishing to `crates.io`.

```mermaid
flowchart LR
    DevPush["Push / Merge -> dev"] --> DevRel["dev-release.yml"]
    DevRel --> DevArtifacts["Release + Debug solix, Tarballs (.gz/.xz/.sha256), installer.sh"]
    DevRel --> DevNotes["assemble_dev_release_notes.py (UTC + Merge PR + Bench + Cov + Audit)"]
    DevNotes --> DevTag["Force-Update Tag dev + Pre-Release"]
    Dispatch["workflow_dispatch (release.yml)"] --> CheckCI["Verify 5 Required Checks on origin/dev"]
    CheckCI --> Prep["prepare_release_train.py on release/vX.Y.Z + Post-Bump Tests"]
    Prep --> StageDraft["stage-draft-release (Draft GitHub Release + Assets)"]
    StageDraft --> Promote["promote-and-publish (Push master + Tag vX.Y.Z + Ordered crates.io Publish + Publish Release)"]
    Promote --> Sync["sync-wiki + sync-dev ([skip ci] PR)"]
```

### Rolling Dev Pre-Release Packaging and Telemetry Assembly

Every merge or push to `dev` (as well as manual dispatch) invokes `build-and-publish-dev-release` in `dev-release.yml` under non-cancellable `dev-release` concurrency.

Telemetry collection inside `dev-release.yml` produces rich nightly release notes anchored against the latest official stable release tag (`gh release list --exclude-drafts --json tagName,isPrerelease` filtering `.isPrerelease == false`). First, `solix_bench.py run --pin-cpu --warmup 2 --iterations 5` evaluates current `dev` across Solix and all comparative languages; if a previous stable Linux binary exists, it runs same-host A/B `--solix-only` benchmarks against that binary and invokes `solix_bench.py compare --same-host --cross-language --min-delta-ms 0.5`, appending the CI hardware variance `[!WARNING]` advisory.

### Production Version Resolution, Cascade Bumping, and Post-Bump Gates

Official releases launch solely via maintainer `workflow_dispatch` on `release.yml`, accepting `bump` (`auto`, `patch`, `minor`, `major`), optional `version` (`X.Y.Z` override), and `dry_run` (`boolean`). Once `prepare-release` confirms all five required CI checks passed on `origin/dev` (or its merged PR head) and `git rev-list --count origin/master..origin/dev` is non-zero, it invokes [prepare_release_train.py](../../scripts/release/prepare_release_train.py) (`--base-ref origin/master --head-ref origin/dev --override "$OVERRIDE" --write`).

With `next_version` locked, `prepare_release_train.py` updates `[workspace.package].version` and internal `solix-*` dependency pins in [Cargo.toml](../../Cargo.toml), refreshes `Cargo.lock` (`cargo update --workspace --offline`), bumps [crates/solix-ffi/Cargo.toml](../../crates/solix-ffi/Cargo.toml), updates `project(solix_ffi VERSION ...)` in `ffi/c/CMakeLists.txt` plus `SOLIX_FFI_VERSION_{MAJOR,MINOR,PATCH}` and `SOLIX_FFI_VERSION` macros in `ffi/c/include/solix_ffi.h`, updates `editors/vscode/package.json` and `package-lock.json` (packaging `solix-language.vsix` into `crates/solix-toolchain/assets/vscode/` when `node_modules` is present), and prepends Keep-a-Changelog sections formatted consistently with [cliff.toml](../../cliff.toml) across root `CHANGELOG.md`, `crates/{solix-common,solix-compilation,solix-runtime,solix-ffi}/CHANGELOG.md`, and `ffi/c/CHANGELOG.md` (matching workspace crate definitions in [release-plz.toml](../../release-plz.toml)).

Before touching `master`, `prepare-release` rebuilds `staged-offline-docs` (`build_docs_site.py`, uploading the artifact for downstream release jobs), builds `solix`, executes `cargo test --workspace --locked` (setting `SOLIX_FFI_GIT_TAG: dev` because `vX.Y.Z` is not pushed yet), validates via `cargo metadata` that `solix-common`, `solix-ffi`, `solix-compilation`, and `solix-runtime` all report `next_version`, and dry-runs `cargo package --locked --allow-dirty` on leaf crates `solix-common` and `solix-ffi`.

### Master Promotion and Dependency-Ordered Crate Publishing

When `dry_run` is `false`, `promote` stages all modified version manifests, lockfiles, changelogs, and `.vsix` assets, commits `chore(release): release <next_version>`, creates an annotated `v<next_version>` tag, and pushes `HEAD:refs/heads/master` alongside `refs/tags/v<next_version>` using `secrets.RELEASE_TOKEN`.

### Cargo-Dist Distribution

Meanwhile, `build-local-artifacts` consumes the dynamic `artifacts_matrix` emitted by `plan` (covering `x86_64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-gnu` via Zig `0.13.0` + `cargo-zigbuild`, `x86_64-apple-darwin`, `aarch64-apple-darwin`, and `x86_64-pc-windows-msvc` as configured in `[workspace.metadata.dist]` of `Cargo.toml`), downloads `bundled-packages-universal`, `solix-language.vsix`, and `staged-offline-docs`, stages standalone `.slxp` archives on Linux `x86_64`, and runs `dist build --print=linkage`.

### Post-Release GitHub Wiki Mirroring and Trunk Back-Sync

Once `host` succeeds, two terminal post-release jobs run in parallel. First, `sync-wiki` (`continue-on-error: true`) clones `<repo>.wiki.git` using `RELEASE_TOKEN` (exiting cleanly if the wiki git remote is uninitialized) and invokes [sync_github_wiki.py](../../scripts/docs/sync_github_wiki.py) (`--version "${RELEASE_TAG#v}"`).

Second, `sync-dev` reconciles the version-bump commit from `master` back into `dev` without looping CI.

> [!NOTE]
> Granular specifications for each release automation tool live under [Publishing Index](../spec/cicd/publishing/README.md), including [release_train.md](../spec/cicd/publishing/release_train.md), [dev_release_notes.md](../spec/cicd/publishing/dev_release_notes.md), [docs_site_builder.md](../spec/cicd/publishing/docs_site_builder.md), and [wiki_sync.md](../spec/cicd/publishing/wiki_sync.md).

### Reusable Package Release Workflow & Multi-OS Dev Release Topology

Six workflows now operate under [`.github/workflows/`](../../.github/workflows/), adding [`reusable-package-release.yml`](../../.github/workflows/reusable-package-release.yml) as a shared `workflow_call` pipeline consumed by external Solix package repositories (such as `solix-standart` and `solix-test`) to download a specified or `latest` Solix toolchain, run optional tests, build `.slxp` archives, and publish GitHub Release assets.

Within `ci.yml`, `lint-and-docs` also runs `scripts/ci/verify_doc_examples.py` and `scripts/ci/verify_error_code_tests.py`, and an optional `solixlib-compat` job (`Multi-Version solixlib:test VM Compatibility Gate`) runs when `vars.ENABLE_SOLIXLIB_COMPAT == 'true'`. In `dev-release.yml`, rolling nightly publishing splits into five jobs: `build-linux-dev-artifact`, `dev-telemetry`, `build-windows-dev-artifact` (PowerShell installer + zip), `build-macos-dev-artifact` (ARM64/Intel tarballs), and `publish-dev-release`. In `release.yml`, `prepare-release` stages a `release/vX.Y.Z` branch, followed by `benchmark-release`, `build-local-artifacts`, `build-global-artifacts`, `stage-draft-release`, `promote-and-publish`, `sync-wiki`, and `sync-dev`.

---

## References

### Uses / Redirects To
- [CICD Specifications Index](../spec/cicd/README.md) — Master category hub indexing every workflow, verification gate, benchmark, and publishing specification under `docs/spec/cicd/`.
- [Workflows Index](../spec/cicd/workflows/README.md) — Normative contracts for [ci.yml](../spec/cicd/workflows/ci.md), [solix-setup](../spec/cicd/workflows/solix_setup.md), [dev-release.yml](../spec/cicd/workflows/dev_release.md), [production_release.md](../spec/cicd/workflows/production_release.md), and [dependabot-auto-merge.yml](../spec/cicd/workflows/dependabot_auto_merge.md).
- [Verification Index](../spec/cicd/verification/README.md) — Specifications for [subsystem detection](../spec/cicd/verification/subsystem_detection.md), [PR risk auditing](../spec/cicd/verification/pr_risk_audit.md), [doc verification](../spec/cicd/verification/doc_verification.md), [link auditing](../spec/cicd/verification/doc_link_audit.md), [doc sync gating](../spec/cicd/verification/doc_sync_gate.md), [coverage gates](../spec/cicd/verification/coverage_gate.md), [FFI test runner](../spec/cicd/verification/ffi_runner.md), [CLI lifecycle matrix](../spec/cicd/verification/cli_lifecycle_runner.md), [governance unit tests](../spec/cicd/verification/governance_tests.md), and [Dependabot policy](../spec/cicd/verification/dependabot_config.md).
- [Benchmarks Index](../spec/cicd/benchmarks/README.md) — Formal specifications for the [benchmark harness](../spec/cicd/benchmarks/harness.md), [standard workloads](../spec/cicd/benchmarks/workloads.md), and [cross-language and PR comparison reports](../spec/cicd/benchmarks/comparison.md).
- [Publishing Index](../spec/cicd/publishing/README.md) — Release script specifications for [release train automation](../spec/cicd/publishing/release_train.md), [dev pre-release notes](../spec/cicd/publishing/dev_release_notes.md), [offline HTML portal building](../spec/cicd/publishing/docs_site_builder.md), and [GitHub Wiki mirroring](../spec/cicd/publishing/wiki_sync.md).
- [PR and Release Governance](../guidelines/pr-and-release-governance.md) — Normative `GL-0014` standard governing dual-trunk protection, sensitive-path audits, security gates, and release approvals.
- [Documentation Update Protocol](../guidelines/documentation-update-protocol.md) — Normative `GL-0013` code-to-docs trigger matrix and mandatory pre-merge verification sequence.
- [Branching Conventions](../guidelines/branching-conventions.md) — Normative `GL-0002` `dev -> master` branching taxonomy and repository ruleset invariants.
- [Toolchain Architecture](toolchain.md) — Provides the `solix` CLI binary, embedded `solix wiki` portal assets, and `solix-language.vsix` extension built and tested across CI and release trains.
- [Compilation Architecture](compilation.md) — Defines `.slxb`/`.slxp` bundling, compiler diagnostics, and manifest schemas validated by `verify_docs.py` and packaged in release runs.
- [Runtime VM Architecture](runtime.md) — Supplies the register VM, Cranelift JIT, ARC memory manager, and `solix_vm_*` FFI surface benchmarked by `solix_bench.py` and verified by `run_ffi_suite.py`.
- [Bundling Specifications Index](../spec/compilation/bundling/README.md) — Details `.slxp` container construction and Docker cross-compilation mechanics.

### Used By / Referenced From
- [Architectures Index](README.md) — Top-level architecture hub introducing all six Solix domains and linking directly to `cicd.md`.
- [Specifications Hub](../spec/README.md) — Master specifications index pairing the `spec/cicd/` tree with its governing CICD Architecture monograph.
- [CICD Specifications Index](../spec/cicd/README.md) — Child specification tree routing back to this parent architecture monograph.
- [Documentation Update Protocol](../guidelines/documentation-update-protocol.md) — Requires `docs/architecture/cicd.md` synchronization when `.github/` workflows, `.github/dependabot.yml`, or `scripts/` automation change.
- [Authoring Specs Standard](../guidelines/authoring-specs.md) — Defines the `GL-0005` monograph depth and CICD ruleset governing this document.
