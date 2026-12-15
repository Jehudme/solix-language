# Rolling Dev Pre-Release Workflow (`dev-release.yml`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`.github/workflows/dev-release.yml`](../../../../.github/workflows/dev-release.yml) |
| **Last Verified** | `2026-12-08` |

## Summary

The Rolling Dev Pre-Release workflow (`.github/workflows/dev-release.yml`, named `Dev Release`) maintains the continuous nightly distribution channel for the Solix toolchain. Every time a commit lands on the `dev` integration trunk (or when a maintainer triggers `workflow_dispatch`), the workflow compiles fresh `x86_64-unknown-linux-gnu` release binaries (`build-linux-dev-artifact`) and `x86_64-pc-windows-msvc` release binaries (`build-windows-dev-artifact`) in parallel, runs `dev-telemetry` in parallel with the Windows build using the compiled Linux `solix` binary to collect cross-language benchmark telemetry, reuse the merged PR's `pr-coverage-report` (without re-running `cargo test` or `cargo llvm-cov`), and run sensitive-path audits, and then force-updates the rolling `dev` Git tag and GitHub Pre-Release via `publish-dev-release`.

Unlike pull request CI, `dev-release.yml` requires write access to repository tags and releases, so it restricts top-level `permissions:` to `contents: read` and elevates `contents: write` solely on `publish-dev-release` (with `actions: read` on `dev-telemetry` to download `pr-coverage-report`). It pins `actions/checkout`, `actions/upload-artifact`, `actions/download-artifact`, and `actions/cache` to immutable 40-character commit SHAs enforced by `zizmor`, and uses `persist-credentials: true` on `actions/checkout` (alongside explicit `x-access-token:${GH_TOKEN}` push authentication) in `publish-dev-release` so it can force-push `refs/tags/dev`.

> [!NOTE]
> The rolling `dev` pre-release is intentionally mutable and covers Linux (`x86_64-unknown-linux-gnu`) and Windows (`x86_64-pc-windows-msvc`) for rapid nightly validation; immutable multi-platform SemVer releases and crates.io publications are handled exclusively by [Production Release Workflow (`release.yml`)](production_release.md).

## Triggers, Concurrency & Permissions

The workflow triggers on `push` to `dev` and manual `workflow_dispatch`, using `Dev Release | ${{ github.sha }}` as its `run-name`. Disabling `cancel-in-progress` serializes overlapping merges so tag pushes and `gh release upload --clobber` calls never abort mid-flight.

```yaml
on:
  push:
    branches: [dev]
  workflow_dispatch:

permissions:
  contents: read

concurrency:
  group: dev-release
  cancel-in-progress: false
```

The workflow splits work across four jobs: `build-linux-dev-artifact` and `build-windows-dev-artifact` compile platform binaries in parallel, `dev-telemetry` runs as soon as `build-linux-dev-artifact` finishes (in parallel with Windows), and `publish-dev-release` elevates `contents: write` to update the `dev` tag and pre-release. All GitHub tag pushes and release API mutations use `${{ github.token }}`; no custom secrets are required.

## Job Execution, Artifacts & Telemetry Pipeline

`build-linux-dev-artifact` checks out `dev` with `fetch-depth: 0`, provisions Rust, Python, and `solix-bundled-dev-all` via [Composite Setup Action (`solix-setup`)](solix_setup.md), builds the embedded docs site and release `solix` binary, packages `dev-artifacts-linux`, and uploads `internal-linux-solix-bin` for `dev-telemetry`.

| Stage | Key Commands / Tools | Outputs / Artifacts |
| :--- | :--- | :--- |
| **Build & Bundle** | `scripts/docs/build_docs_site.py`, `cargo build --release --bin solix`, `build_default_libraries.py` (on cache miss) | Release `solix` binary with embedded offline wiki and default packages (`internal-linux-solix-bin`) |
| **Package Archives** | `tar -czf` / `tar -cJf`, `sha256sum`, heredoc installer script | `solix-toolchain-x86_64-unknown-linux-gnu.tar.{gz,xz}` + `.sha256`, `solix-toolchain-installer.sh` |
| **Benchmarks (`dev-telemetry`)** | `scripts/bench/solix_bench.py run --pin-cpu --warmup 2 --iterations 5` + `compare --same-host --cross-language --min-delta-ms 0.5` | `$RUNNER_TEMP/telemetry/benchmark_report.md` (with CI hardware variance notice) |
| **Coverage Reuse & Risk (`dev-telemetry`)** | `gh run download` (`pr-coverage-report` from merged PR's `ci.yml` run, or sticky PR comment fallback), `pr_risk_audit.py --base-ref "$LATEST_STABLE_TAG" --head-ref HEAD` | `coverage_report.md`, `sensitive_audit.md` |
| **Release Notes (`dev-telemetry`)** | `scripts/release/assemble_dev_release_notes.py` (with UTC timestamp, merge title, and 40-commit changelog preview) | `dev-release-notes` (`$RUNNER_TEMP/dev_release_notes.md`) |
| **Publish Pre-Release (`publish-dev-release`)** | `git tag -f dev HEAD`, `git push ... refs/tags/dev --force`, `gh release edit`/`create dev --prerelease` + `gh release upload --clobber` | Updated rolling `dev` Git tag and `Solix Dev (Nightly) Build` pre-release |

## Publishing & Failure Modes

In `publish-dev-release`, the job configures `github-actions[bot]` Git identity, force-tags `dev` at `HEAD`, pushes `refs/tags/dev --force`, and either edits the existing `dev` GitHub Pre-Release (`gh release edit dev --prerelease` + `gh release upload dev --clobber`) or creates it if absent.

> [!NOTE]
> Code coverage (`cargo llvm-cov --fail-under-lines 55`) is enforced on the PR CI pipeline (`ci.yml`) and reused by `dev-telemetry` via the `pr-coverage-report` artifact (or sticky PR comment fallback) rather than re-running the test suite during `dev-release.yml`.

If `LATEST_STABLE_TAG` has no downloadable Linux archive (for example, before the first stable release), the telemetry step gracefully falls back to `--no-fallback --cross-language` single-host benchmarking and skips the `pr_risk_audit.py` diff (`|| true`).

---

## References

### Uses / Redirects To
- [Workflows Index](README.md) — Parent category index for all GitHub Actions workflows.
- [Composite Setup Action (`solix-setup`)](solix_setup.md) — Provisions Rust with `llvm-tools-preview`, `ci-linux` Cargo cache, Python 3.12, and `solix-bundled-dev-all`.
- [Docs Site Builder](../publishing/docs_site_builder.md) — Builds embedded offline HTML documentation before binary compilation.
- [Benchmark Harness](../benchmarks/harness.md) — Executes cross-language and stable-vs-dev A/B benchmarks.
- [Coverage Gate](../verification/coverage_gate.md) — Enforces the 55% line coverage floor and renders `coverage_report.md`.
- [PR Risk Audit](../verification/pr_risk_audit.md) — Audits sensitive path changes since the latest stable tag.
- [Dev Release Notes](../publishing/dev_release_notes.md) — Assembles rolling pre-release Markdown notes with UTC timestamps and merge titles.

### Used By / Referenced From
- [Workflows Index](README.md) — Lists `dev-release.yml` as the rolling `dev` pre-release pipeline.
- [Production Release Workflow (`release.yml`)](production_release.md) — Complements `dev-release.yml` by promoting `dev` commits into immutable `master` releases.
