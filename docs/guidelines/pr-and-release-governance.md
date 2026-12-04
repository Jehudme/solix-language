# CI, Sensitive-Path Governance & On-Demand Release Protocol

## Document Metadata
* **Guideline ID:** GL-0014
* **Scope:** Repository Governance, CI/CD Workflows, Sensitive-Path Audits & On-Demand Release (`dev -> master`)
* **Status:** Final Implementation Standard
* **Audience:** All Contributors, Core Maintainers & Release Admins (`@Jehudme`)
* **Normative Conformance:** RFC 2119 / RFC 8174 (`MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHALL NOT`, `SHOULD`, `SHOULD NOT`, `RECOMMENDED`, `MAY`, `OPTIONAL`)

---

## 1. Executive Summary & Purpose

Continuous integration, supply-chain hardening, and release automation protect the Solix compiler, virtual machine, native FFI bridges, and offline documentation portal from unreviewed drift and security regressions. Without explicit workflow boundaries, external fork pull requests could access release secrets, mutable third-party GitHub Action tags could compromise builds, or unverified commits could land directly on the production trunk.

This specification defines Solix's dual-trunk CI and release governance model (`dev -> master`), sensitive-path review protocol, automated security gates, and offline `solix wiki` publication pipeline across [`.github/workflows/`](../../.github/workflows/) and [`scripts/`](../../scripts/).

---

## 2. Normative Invariants & Core Principles

All contributors, maintainers, and CI workflows **MUST** uphold the following binding governance invariants:

1. **Dual-Trunk Isolation (`dev -> master`):** All feature, fix, Dependabot, and documentation PRs **MUST** target `dev`; direct pushes to `dev` or `master` and contributor PRs targeting `master` are **STRICTLY PROHIBITED**. Only [`release.yml`](../../.github/workflows/release.yml) promotes verified `dev` commits to `master`.
2. **Immutable Supply-Chain Pinning & Least Privilege:** Every workflow **MUST** declare top-level `permissions: contents: read` and pin all third-party GitHub Actions to full 40-character commit SHAs with exact version comments, validated by `zizmor`, `actionlint`, and consolidated `CodeQL`.
3. **Zero Privileged Fork Execution:** Workflows triggered by external pull requests **MUST NOT** check out untrusted fork code under `pull_request_target`; PR comments and labels for forks **MUST** be synchronized via artifacts consumed by [`pr-discussion-sync.yml`](../../.github/workflows/pr-discussion-sync.yml) on `workflow_run`.
4. **Non-Blocking Sensitive-Path Auditing:** [`scripts/ci/pr_risk_audit.py`](../../scripts/ci/pr_risk_audit.py) **MUST ALWAYS** exit `0`, attaching the `sensitive` label and concise notice table for CODEOWNER (`@Jehudme`) review rather than failing CI on legitimate infrastructure improvements.
5. **No Automated `crates.io` Pollution from `dev`:** Rolling nightly builds (`dev-release.yml`) **MUST NOT** publish to `crates.io`; crate publishing occurs exclusively through on-demand [`release.yml`](../../.github/workflows/release.yml) runs.
6. **Repository-First Documentation Source of Truth:** User documentation (`docs/guide/`, `docs/architecture/`, `docs/spec/`) **MUST** live in Git and build cleanly into the offline `solix wiki` portal on every PR and release.

---

## 3. Structural Specification & Governance Architecture

### 3.1 Two-Workflow Architecture (`ci.yml` + `release.yml`)

Solix separates daily development integration (`dev`) from production releases (`master`) using two dedicated GitHub Actions workflows:

```mermaid
flowchart LR
    TopicBranch["Contributor Topic Branch (feat / fix / docs)"] -->|"PR targeting dev"| IntegrationCI["ci.yml: Lint, Docs, Security, Risk Notice, 3-OS Tests & FFI Suite"]
    IntegrationCI -->|"Pass + Up-to-Date + Admin Approval"| DevBranch["Protected Integration Trunk: dev"]
    DevBranch -->|"Manual workflow_dispatch (release.yml)"| ReleaseGate["Bump Version + Post-Bump Tests + cargo package dry-run"]
    ReleaseGate -->|"Fast-Forward dev -> master + Tag vX.Y.Z"| MasterBranch["Protected Release Trunk: master"]
    MasterBranch -->|"crates.io + Installers + Same-Host Benchmarks + Wiki"| Published["Published Release + Sync master -> dev"]
```

#### Integration Workflow ([`.github/workflows/ci.yml`](../../.github/workflows/ci.yml))
All feature work, bug fixes, dependency bumps (`.github/dependabot.yml`), and documentation PRs **MUST** target **`dev`**.
* **Single-Pass PR Execution (Zero Post-Merge Test Duplication):** Because `dev` enforces pull-request-only merges with strict up-to-date status checks, `ci.yml` executes on `pull_request` (plus weekly `schedule` and manual `workflow_dispatch`) without re-running the test suite a second time on `push` to `dev`. When [`release.yml`](../../.github/workflows/release.yml) runs, its pre-flight check verifies the required CI checks directly on `origin/dev` or its associated merged pull request `head.sha`.
* **Action Pinning, Security Scanning & Bundled Artifact Caching:** All third-party GitHub Actions are pinned to immutable commit SHAs with version annotations (`# v2`), validated continuously by `zizmor`, `actionlint`, and a consolidated conditional `codeql` job (`actions` and `python`) inside `ci.yml`. Shared checkout-adjacent Rust toolchain setup, `Swatinem/rust-cache`, Python/Node setup, and bundled package cache restoration live in [`.github/actions/solix-setup`](../../.github/actions/solix-setup/action.yml). Prebuilt `actionlint`, `cargo-audit`, and `cargo-deny` binaries (`~/.cache/solix-ci-tools`), `staged-offline-docs` (`crates/solix-toolchain/assets/docs/`), bundled default libraries (`crates/solix-toolchain/assets/packages`), `cargo-llvm-cov`, and the `origin/dev` benchmark baseline binary are cached or shared across `lint-and-docs`, `test-matrix`, `coverage`, `pr-benchmark`, and `dev-release.yml`.
* **End-to-End Multi-Platform Command Lifecycle Matrix (`GL-0009`):** Continuous integration executes `scripts/tests/test_cli_lifecycle_matrix.py`, `scripts/tests/run_ffi_suite.py`, and the headless VS Code LSP/DAP JSON-RPC suite (`npm test`) across Linux, macOS, and Windows runners, validating all 19 CLI commands (`new`, `compile`, `build`, `run`, `info`, `install`, `uninstall`, `list`, `export`, `lsp`, `dap`, `fmt`, `doc`, `wiki`, `clean`, `check`, `test`, `init`, `add`) in hermetic package store isolation (`--pure-solix-only` / `--standalone-only` on macOS and Windows until host-native C/Rust builds arrive in `#301`).
* **No Direct Pushes to `dev`:** The `dev` Repository Ruleset configures Repository Admin with **`pull_request` bypass mode** (blocking direct `git push origin dev` for everyone, including Admins) while enabling strict up-to-date status checks (**"Require branches to be up to date before merging"**).
* **Dependabot Auto-Merge ([`dependabot-auto-merge.yml`](../../.github/workflows/dependabot-auto-merge.yml)):** Dependency PRs opened by `dependabot[bot]` against `dev` receive automated approval and `--auto` squash-merge so GitHub merges them into `dev` only after all required CI checks pass; failing PRs remain open for manual investigation.
* **Admin-Only Approval Gate:** Pull requests touching [`.github/CODEOWNERS`](../../.github/CODEOWNERS) sensitive paths **MUST** pass all required status checks and receive maintainer approval (`@Jehudme`).

#### On-Demand Release Workflow ([`.github/workflows/release.yml`](../../.github/workflows/release.yml))
Direct contributor pushes and topic PRs into **`master`** are **STRICTLY PROHIBITED**.
* Releases are triggered explicitly on demand via `workflow_dispatch` on [`release.yml`](../../.github/workflows/release.yml) with selectable bump strategy (`auto`, `patch`, `minor`, `major`) or an explicit SemVer override (`X.Y.Z`), plus an optional `dry_run` mode for workflow validation.
* [`scripts/release/prepare_release_train.py`](../../scripts/release/prepare_release_train.py) computes the version bump from commits ahead of `master`, updates workspace manifests and changelogs (`Cargo.toml`, `Cargo.lock`, root & crate `CHANGELOG.md` files, project `manifest.yaml` files, `editors/vscode/package.json`, and `package-lock.json`), rebuilds and stages bundled default libraries, `staged-offline-docs`, and `solix-language.vsix` for downstream jobs and post-bump workspace verification, runs post-bump workspace tests, workspace version-parity verification across all four publishable crates (`solix-common`, `solix-ffi`, `solix-compilation`, `solix-runtime`), and leaf `cargo package` dry-runs (`solix-common`, `solix-ffi`), promotes `dev -> master` via `RELEASE_TOKEN`, tags `vX.Y.Z`, publishes crates in dependency order, builds cross-platform binaries/installers + universal bundled packages directly on a single `ubuntu-latest` Docker runner across all 5 desktop targets (using `cross-rs` containers for Linux/Windows and `solix/apple-darwin-cross:15.5-ubuntu` OSXCross for Apple Darwin) + `solix-language.vsix` + offline `solix wiki`, runs cached same-host release and cross-language benchmarks via [`scripts/bench/solix_bench.py`](../../scripts/bench/solix_bench.py) (with `.slxb` pre-compilation, hardware telemetry extraction, iteration controls, and multi-engine parity across Solix, C, Python, Lua, and Java), publishes clean emoji-free release notes (skipping duplicate `artifacts/release_changelog.md` prepending in [`release.yml`](../../.github/workflows/release.yml) when `## Release Notes` is already present), mirrors GitHub Wiki, and syncs `master -> dev` via a `[skip ci]` pull request without re-running CI.

### 3.2 Rolling Dev Pre-Release Workflow ([`.github/workflows/dev-release.yml`](../../.github/workflows/dev-release.yml))
Whenever pull requests are accepted and merged into `dev` (or triggered on demand via `workflow_dispatch`), GitHub Actions automatically executes `dev-release.yml`:
* **Bleeding-Edge Pre-Release:** Builds release toolchain binaries (`solix`), compiles bundled standard libraries via [`scripts/release/build_default_libraries.py`](../../scripts/release/build_default_libraries.py), packages standalone distribution archives (`.tar.gz`, `.tar.xz`) along with cryptographic SHA-256 checksums, and updates a rolling GitHub Pre-Release tagged **`dev`** (`Solix Dev (Nightly) Build`).
* **Dependabot Grouping, Auto-Merge & Strict Rebase Hygiene:** [`.github/dependabot.yml`](../../.github/dependabot.yml) groups tightly coupled packages (`cranelift*`, `github/codeql-action*`, `actions/*`, `vscode-languageclient*`/`vscode-languageserver*`) so synchronized upgrades never create split-version failures. [`.github/workflows/dependabot-auto-merge.yml`](../../.github/workflows/dependabot-auto-merge.yml) triggers on `workflow_run` (after `Solix Continuous Integration`), `push` to `dev`, and `workflow_dispatch` (avoiding `pull_request_target`) to approve Dependabot PRs, arm auto-merge, and update `BEHIND` branches automatically under strict status-check rules. [`scripts/ci/doc_sync_check.py`](../../scripts/ci/doc_sync_check.py) exempts pure dependency/lockfile/pinned-action SHA version bumps from subsystem documentation trigger failures while enforcing full doc parity on substantive code and workflow changes.
* **Comprehensive Telemetry Release Notes:** Generates a build header with the exact UTC update timestamp and latest merge PR / triggering commit summary alongside host hardware telemetry (`### Benchmark Environment` table), streamlined cross-language runtime benchmarks (Solix VM vs Python 3, `luac`-precompiled Lua, LuaJIT, C -O3, and Java OpenJDK), expanded self-comparison tables (`Prev`/`Curr` VM execution, compilation latency, and peak RSS deltas) against the latest official stable release tag, cumulative test coverage, sensitive path modifications since the last stable release, and full commit changelogs via [`scripts/release/assemble_dev_release_notes.py`](../../scripts/release/assemble_dev_release_notes.py).
* **Crates.io Registry Policy:** Automated dev releases **MUST NOT** publish to `crates.io`. `crates.io` enforces permanent version immutability and strictly discourages continuous integration registry pollution. External Rust dependencies consume dev builds directly via Cargo Git dependencies (`solix-runtime = { git = "...", branch = "dev" }`), while CLI developers install dev binaries via `curl -sSL https://raw.githubusercontent.com/Jehudme/solix-language/dev/scripts/install.sh | sh` or direct download from the rolling `dev` release.

### 3.3 Independent Module Versioning (`release-plz` & Solix Projects)
* **Cargo Workspace Crates:** Configured via [`release-plz.toml`](../../release-plz.toml) at the repository root. `release-plz` detects commits affecting individual crate directories (`crates/*`, `ffi/rust`), maintains per-crate `CHANGELOG.md` files, and bumps versions independently without forcing universal workspace bumps when auxiliary components change.
* **Solix Native Packages & Examples:** Automated via [`scripts/release/bump_solix_projects.py`](../../scripts/release/bump_solix_projects.py). Inspects Conventional Commits touching `libraries/*` and `examples/*`, bumps `manifest.yaml` versions (`major`, `minor`, `patch`), cascades updated library versions to dependent example projects, and prepends per-project `CHANGELOG.md` files.

### 3.4 Sensitive-Path Governance & Concise Notices

Editing CI workflows, engineering guidelines, build scripts, or runtime security paths **IS NOT banned** — contributors are welcome to improve CI, docs, or tooling. Such edits trigger a concise automated notice and require `@Jehudme` CODEOWNER approval.

#### Protected Path Matrix (`.github/CODEOWNERS`)

All sensitive categories emit a single **`sensitive`** label via [`scripts/ci/pr_risk_audit.py`](../../scripts/ci/pr_risk_audit.py):

| Category | Protected Paths | Security Rationale |
| :--- | :--- | :--- |
| **CI Workflows & Automation** | `.github/**` | Protects secrets (`RELEASE_TOKEN`, `CARGO_REGISTRY_TOKEN`) and workflow triggers. |
| **Engineering Guidelines & Scripts** | `docs/guidelines/**`, `CONTRIBUTING.md`, governance Python scripts | Protects `GL-0011`, test gates, and doc invariants. |
| **Supply Chain & Build Scripts** | `Cargo.toml`, `Cargo.lock`, `deny.toml`, `cliff.toml`, `scripts/**`, `**/build.rs`, `libraries/*/scripts/**`, `crates/solix-toolchain/assets/**` | `build.rs`, `manifest.yaml` pre/post hooks, and release Python helpers execute during builds and cross-platform packaging (`manifest.yaml` & legacy `manifest.toml`). |
| **Runtime Security, Archives & FFI** | `crates/solix-common/src/project.rs`, `crates/solix-common/src/hash.rs`, `crates/solix-runtime/src/native/**`, `ffi/**` | Safeguards Zip-Slip archive checks, SHA-256 verification, `.slxp` `supported_platforms` host enforcement, and `unsafe` C-ABI boundaries. |

#### Non-Blocking Auditor (`scripts/ci/pr_risk_audit.py`)
* [`scripts/ci/pr_risk_audit.py`](../../scripts/ci/pr_risk_audit.py) **MUST ALWAYS** exit `0` so valid improvements never fail CI solely for touching protected files. Writing to `$GITHUB_STEP_SUMMARY` is guarded by an explicit `--step-summary` flag, ensuring unit test executions never pollute CI job step summaries.
* When sensitive files change, the job attaches the single `sensitive` label and upserts a concise `## Sensitive Paths Modified` table; when subsequent PR commits revert all sensitive changes, CI automatically removes the `sensitive` label and deletes the sticky notice. Both `pr-risk-audit` and `pr-benchmark` avoid checking out untrusted fork code in privileged `pull_request_target` jobs.
* **3-Phase Staged Pipeline & Targeted Benchmarking:** PR workflow execution uses `scripts/ci/detect_changed_subsystems.py` to identify modified paths (`crates/`, `libraries/`, `editors/vscode/`, `docs/`). When a pull request modifies exclusively documentation (`docs_only == true`), heavy multi-platform test matrices, code coverage, and performance benchmarks are skipped. Performance benchmarks execute when `crates/` or Cargo workspace files change (`benchmarks_needed == true`), posting sticky PR benchmark results (`<!-- solix-pr-benchmark -->`) directly to same-repo PR conversations and publishing reports to Step Summaries alongside an explicit runner hardware noise advisory notice without generating persistent static baseline files (`prev_baseline.json`). In Phase 2 integration testing, library execution runs via `scripts/ci/run_library_tests_with_recovery.py`, implementing automated clean recompilation recovery when pre-built bytecode from cached artifacts encounters evolving runtime ABI changes before reporting errors. `cargo-llvm-cov` generates targeted PR coverage summaries highlighting modified crates and line coverage deltas against `dev`. To ensure discussion comments are reliably delivered across all pull requests (including external forks where PR event tokens are read-only), `pr-risk-audit`, `pr-benchmark`, and `coverage` upsert sticky comments on same-repo PRs and stage output artifacts (`pr-risk-audit`, `pr-benchmark-report`, and `pr-coverage-report`), which [`pr-discussion-sync.yml`](../../.github/workflows/pr-discussion-sync.yml) consumes on `workflow_run` to synchronize sticky comments and sensitive labels for fork PRs without executing untrusted code. Benchmark child process telemetry in `solix_bench.py` samples per-process peak resident set size directly while child processes are active to prevent cumulative memory contamination across benchmark runs.

### 3.5 Automated Security Gates

Every PR targeting `dev`, push to `dev`, and scheduled weekly security run executes:
1. **`cargo-deny`** ([`deny.toml`](../../deny.toml)): Validates compatible open-source licenses, blocks unapproved registries/git sources, and checks RustSec advisories.
2. **`cargo-audit` (`--deny warnings`):** Scans `Cargo.lock` against RustSec vulnerability, yanked-crate, and soundness advisories.
3. **`actionlint`, `zizmor`, and Consolidated `CodeQL`**: Statically analyzes `.github/workflows/*.yml` and `.github/actions/*/action.yml` for YAML issues, script injection, overly permissive tokens, Python/Actions security patterns, and unpinned actions.
4. **`cargo-llvm-cov` Coverage Gate**: Enforces a minimum workspace line coverage floor (`55%`) in [`.github/workflows/ci.yml`](../../.github/workflows/ci.yml) using `llvm-tools-preview`. [`scripts/ci/render_coverage_summary.py`](../../scripts/ci/render_coverage_summary.py) formats llvm-cov summary metrics into a structured GitHub Flavored Markdown table aggregating total, executed, and missed lines and function coverage percentages by crate subsystem alongside collapsible raw details.
5. **Immutable SHA Pinning:** Third-party GitHub Actions in `.github/workflows/*.yml` and `.github/actions/*/action.yml` **MUST** pin full 40-character commit SHAs alongside exact release version comments (e.g., `# v7.1.0` rather than mutable major-tag aliases like `# v7` so upstream tag updates do not break `zizmor` online audits; internal shared composite setup references `./.github/actions/solix-setup` annotated with `# zizmor: ignore[self-repository]` until `actionlint` adds support for GitHub's `$/` self-repository syntax), with top-level `permissions: contents: read`.

### 3.6 Documentation Source-of-Truth & Versioned `solix wiki`

User documentation (`docs/guide/`, `docs/architecture/`, `docs/spec/`) **MUST** remain inside the main Git repository (`GL-0013`).
* Every `solix` release builds [`scripts/docs/build_docs_site.py`](../../scripts/docs/build_docs_site.py) to bundle static HTML + offline `search_index.js` directly inside `crates/solix-toolchain/assets/docs/` (serving `solix wiki` locally without internet or an HTTP daemon), alongside universal cross-platform default libraries (`solix-release`, `raylib-release` built directly across all 5 desktop targets inside Docker containers on a single runner into universal `bin/<target_triple>/` archives). Versioned CLI auto-bootstrap overrides stale default packages in `~/.solix/packages/` automatically on version upgrades.
* Optional one-way GitHub Wiki mirroring ([`scripts/docs/sync_github_wiki.py`](../../scripts/docs/sync_github_wiki.py)) runs during releases and injects a version header directing older-version users to their Git tag's `/docs` tree or local `solix wiki` command.

---

## 4. Anti-Patterns & Counter-Examples (What NOT to Do)

### Anti-Pattern 1: Pinning Mutable GitHub Action Tags (`@v4`)
* **Flawed Practice:** Referencing `uses: actions/checkout@v4` or omitting exact release comments in `.github/workflows/*.yml`.
* **Failure Mode:** Compromised upstream tags can silently inject arbitrary code into privileged release or integration runners and immediately fail `zizmor` and `test_governance_and_docs.py`.
* **Corrected Form:** Pin the immutable 40-character commit SHA with an exact version annotation (for example `uses: actions/checkout@<40-char-sha> # v4.2.2`).

### Anti-Pattern 2: Checking Out Fork PR Code Inside `pull_request_target`
* **Flawed Practice:** Using `pull_request_target` to run `pr_risk_audit.py` or post PR comments while checking out the pull request head ref.
* **Failure Mode:** Grants untrusted fork code execution access to repository write tokens and CI secrets.
* **Corrected Form:** Run untrusted PR jobs under unprivileged `pull_request` with `permissions: contents: read`, upload report artifacts, and let [`pr-discussion-sync.yml`](../../.github/workflows/pr-discussion-sync.yml) synchronize comments/labels safely on `workflow_run`.

### Anti-Pattern 3: Publishing Nightly `dev` Builds to `crates.io` or Pushing Directly to `master`
* **Flawed Practice:** Triggering `cargo publish` from `dev-release.yml` or pushing hotfixes directly to `master`.
* **Failure Mode:** Pollutes `crates.io`'s immutable version namespace with unstable snapshots, breaks workspace version parity across crates/FFI/VS Code, and bypasses `prepare_release_train.py`.
* **Corrected Form:** Keep `dev-release.yml` limited to rolling GitHub Pre-Release artifacts and run [`release.yml`](../../.github/workflows/release.yml) on demand to promote `dev -> master` cleanly.

---

## 5. Verification & Compliance Checklist

- [ ] **Workflow Pinning & Permissions:** All workflows declare `permissions: contents: read` and pin 40-character commit SHAs (`python3 -m unittest discover -s scripts/tests -v` passes).
- [ ] **Zero `pull_request_target` Checkout:** External PR comment/label sync routes through [`pr-discussion-sync.yml`](../../.github/workflows/pr-discussion-sync.yml).
- [ ] **All 19 CLI Commands Verified:** `scripts/tests/test_cli_lifecycle_matrix.py` covers all 19 commands across Linux, macOS, and Windows.
- [ ] **Security & Coverage Gates Green:** `cargo-deny`, `cargo-audit`, `actionlint`, `zizmor`, CodeQL, and the `55%` `cargo-llvm-cov` coverage floor pass cleanly.
- [ ] **Offline Docs Bundled:** `scripts/docs/build_docs_site.py` stages `docs/guide/`, `docs/architecture/`, and `docs/spec/` cleanly while excluding `docs/guidelines/`.
