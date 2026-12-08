# Rolling Dev Pre-Release Workflow (`dev-release.yml`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`.github/workflows/dev-release.yml`](../../../../.github/workflows/dev-release.yml) |
| **Last Verified** | `2026-12-08` |

## Summary

The Rolling Dev Pre-Release workflow (`.github/workflows/dev-release.yml`, named `Dev Release`) maintains the continuous nightly distribution channel for the Solix toolchain. Every time a commit lands on the `dev` integration trunk (or when a maintainer triggers `workflow_dispatch`), the workflow compiles fresh `x86_64-unknown-linux-gnu` release/debug binaries and `x86_64-pc-windows-msvc` release binaries in parallel, packages standalone `.tar.gz`/`.tar.xz` (Linux) and `.zip` (Windows) archives alongside SHA-256 checksums plus `solix-toolchain-installer.sh` and `solix-toolchain-installer.ps1`, collects cross-language benchmark telemetry, code coverage, and sensitive-path audits, and force-updates the rolling `dev` Git tag and GitHub Pre-Release via `publish-dev-release`.

Unlike pull request CI, `dev-release.yml` requires write access to repository tags and releases, so it restricts top-level `permissions:` to `contents: read` and elevates `contents: write` solely on `publish-dev-release` (with `issues: write` on `build-and-publish-dev-release`). It pins `actions/checkout`, `actions/upload-artifact`, `actions/download-artifact`, and `actions/cache` to immutable 40-character commit SHAs enforced by `zizmor`, and uses `persist-credentials: true` on `actions/checkout` (alongside explicit `x-access-token:${GH_TOKEN}` push authentication) so `publish-dev-release` can force-push `refs/tags/dev`.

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

The single `build-and-publish-dev-release` job (`ubuntu-latest`) elevates `contents: write` and `issues: write`. All GitHub tag pushes and release API mutations use `${{ github.token }}`; no custom secrets are required.

## Job Execution, Artifacts & Telemetry Pipeline

`build-and-publish-dev-release` checks out `dev` with `fetch-depth: 0` and `persist-credentials: true`, provisions Rust (`llvm-tools-preview`, `ci-linux` cache), Python, and `solix-bundled-dev-all` via [Composite Setup Action (`solix-setup`)](solix_setup.md), restores SHA-256-verified `cargo-llvm-cov` v0.9.1, and unconditionally installs `rust-src` plus `cross` so containerized native builds during workspace tests succeed even on a bundled-libs cache hit.

| Stage | Key Commands / Tools | Outputs / Artifacts |
| :--- | :--- | :--- |
| **Build & Bundle** | `scripts/docs/build_docs_site.py`, `cargo build --release --bin solix`, `cargo build --bin solix`, `build_default_libraries.py --profiles release,debug --target host` (on cache miss) | Release and debug `solix` binaries with embedded offline wiki and default packages |
| **Package Archives** | `tar -czf` / `tar -cJf`, `sha256sum`, heredoc installer script | `solix-toolchain-x86_64-unknown-linux-gnu.tar.{gz,xz}` + `.sha256`, `solix-toolchain-installer.sh` |
| **Benchmarks** | `scripts/bench/solix_bench.py run --pin-cpu --warmup 2 --iterations 5` + `compare --same-host --cross-language --min-delta-ms 0.5` | `$RUNNER_TEMP/telemetry/benchmark_report.md` (with CI hardware variance notice) |
| **Coverage & Risk** | `cargo llvm-cov --fail-under-lines 55`, `render_coverage_summary.py`, `pr_risk_audit.py --base-ref "$LATEST_STABLE_TAG" --head-ref HEAD` | `coverage_report.md`, `sensitive_audit.md` |
| **Release Notes** | `scripts/release/assemble_dev_release_notes.py` (with UTC timestamp, merge title, and 40-commit changelog preview) | `$RUNNER_TEMP/dev_release_notes.md` |
| **Publish Pre-Release** | `git tag -f dev HEAD`, `git push ... refs/tags/dev --force`, `gh release edit`/`create dev --prerelease` + `gh release upload --clobber` | Updated rolling `dev` Git tag and `Solix Dev (Nightly) Build` pre-release |

## Publishing & Failure Modes

In the final step, the job configures `github-actions[bot]` Git identity, force-tags `dev` at `HEAD`, pushes `refs/tags/dev --force`, and either edits the existing `dev` GitHub Pre-Release (`gh release edit dev --prerelease` + `gh release upload dev --clobber`) or creates it if absent.

> [!WARNING]
> Because `cargo llvm-cov --fail-under-lines 55` executes before the tag push and release upload, any commit merged to `dev` that drops workspace line coverage below 55% or breaks `solix_bench.py` aborts the rolling `dev` release update while leaving the previous `dev` pre-release intact.

If `LATEST_STABLE_TAG` has no downloadable Linux archive (for example, before the first stable release), the telemetry step gracefully falls back to `--no-fallback --cross-language` single-host benchmarking and skips the `pr_risk_audit.py` diff (`|| true`).

---

## References

### Uses / Redirects To
- [Workflows Index](README.md) — Parent category index for all GitHub Actions workflows.
- [Composite Setup Action (`solix-setup`)](solix_setup.md) — Provisions Rust with `llvm-tools-preview`, `ci-linux` Cargo cache, Python 3.12, and `solix-bundled-dev-all`.
- [Docs Site Builder](../publishing/docs_site_builder.md) — Builds embedded offline HTML documentation before binary compilation.
- [Library Builder](../publishing/library_builder.md) — Rebuilds host release/debug bundled packages on cache miss.
- [Benchmark Harness](../benchmarks/harness.md) — Executes cross-language and stable-vs-dev A/B benchmarks.
- [Coverage Gate](../verification/coverage_gate.md) — Enforces the 55% line coverage floor and renders `coverage_report.md`.
- [PR Risk Audit](../verification/pr_risk_audit.md) — Audits sensitive path changes since the latest stable tag.
- [Dev Release Notes](../publishing/dev_release_notes.md) — Assembles rolling pre-release Markdown notes with UTC timestamps and merge titles.

### Used By / Referenced From
- [Workflows Index](README.md) — Lists `dev-release.yml` as the rolling `dev` pre-release pipeline.
- [Production Release Workflow (`release.yml`)](production_release.md) — Complements `dev-release.yml` by promoting `dev` commits into immutable `master` releases.
