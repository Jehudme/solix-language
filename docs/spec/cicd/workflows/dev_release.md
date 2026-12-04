# Rolling Dev Pre-Release Workflow (`dev-release.yml`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`.github/workflows/dev-release.yml`](../../../../.github/workflows/dev-release.yml) |
| **Last Verified** | `2026-12-03` |

## Summary

The Rolling Dev Pre-Release workflow (`.github/workflows/dev-release.yml`, named `Dev Release`) maintains the continuous nightly distribution channel for the Solix toolchain. Every time a commit lands on the `dev` integration trunk (or when a maintainer triggers `workflow_dispatch`), the workflow compiles fresh `x86_64-unknown-linux-gnu` release and debug binaries, packages standalone `.tar.gz` and `.tar.xz` archives alongside SHA-256 checksums and a shell installer, collects cross-language benchmark telemetry, code coverage, and sensitive-path audits, and force-updates the rolling `dev` Git tag and GitHub Pre-Release.

Unlike pull request CI, `dev-release.yml` requires write access to repository tags and releases, so it restricts top-level `permissions:` to `contents: read` and elevates `contents: write` and `issues: write` solely on its single job (`build-and-publish-dev-release`). It pins `actions/checkout` and `actions/cache` to immutable 40-character commit SHAs enforced by `zizmor`, and uses `persist-credentials: true` on `actions/checkout` (alongside explicit `x-access-token:${GH_TOKEN}` push authentication) so the final step can force-push `refs/tags/dev`.

> [!NOTE]
> The rolling `dev` pre-release is intentionally mutable and Linux-x86_64-scoped for rapid nightly validation; immutable multi-platform SemVer releases and crates.io publications are handled exclusively by [Production Release Workflow (`release.yml`)](production_release.md).

## Triggers, Concurrency & Permissions

The workflow triggers on `push` to `dev` and manual `workflow_dispatch`, using `Dev Release | ${{ github.sha }}` as its `run-name`. It declares a single global concurrency group (`group: dev-release`) with `cancel-in-progress: false`. Disabling cancellation ensures that overlapping merges to `dev` serialize cleanly rather than aborting a mid-flight tag push or `gh release upload --clobber` operation.

Top-level `permissions:` grants `contents: read`, while the `build-and-publish-dev-release` job elevates `contents: write` and `issues: write`. No external custom secrets such as `RELEASE_TOKEN` or `CARGO_REGISTRY_TOKEN` are required; all GitHub tag pushes and release API mutations use `${{ github.token }}`.

## Job Execution, Artifacts & Telemetry Pipeline

The single `build-and-publish-dev-release` job runs on `ubuntu-latest` with `fetch-depth: 0` on `dev` so cumulative changelog generation (`git log ${BASE_REF}..HEAD`) and tag comparisons have full commit history. It invokes [Composite Setup Action (`solix-setup`)](solix_setup.md) with `rust-components: llvm-tools-preview`, `rust-cache-shared-key: ci-linux`, `restore-bundled-libs: "true"`, and `bundled-libs-key-prefix: solix-bundled-dev-all`. It also restores `~/.cache/solix-ci-tools/cargo-llvm-cov` (`solix-ci-llvm-cov-0.9.1`), installs Linux C++/OpenGL/Lua dependencies, and SHA-256-verifies `cargo-llvm-cov` v0.9.1 if uncached.

Before compiling, the job builds the embedded offline documentation portal via [Docs Site Builder](../publishing/docs_site_builder.md) (`scripts/docs/build_docs_site.py`), then compiles both `cargo build --release --bin solix` and `cargo build --bin solix`. When `bundled-libs-cache-hit != 'true'`, it installs `cross` v0.2.5 and runs [Library Builder](../publishing/library_builder.md) (`scripts/release/build_default_libraries.py --profiles release,debug --target host`) before rebuilding both binaries so the bundled `.slxp`/`.slxarc` assets are embedded.

Packaging stages `solix-toolchain-x86_64-unknown-linux-gnu` containing `bin/solix`, `packages/`, `README.md`, and `LICENSE` into `.tar.gz` and `.tar.xz` archives with `.sha256` sidecars under `$RUNNER_TEMP/dev-artifacts/`, plus a generated `solix-toolchain-installer.sh` script targeting the `dev` release tag on `x86_64` Linux. Telemetry generation then discovers the latest non-prerelease tag (`LATEST_STABLE_TAG`), runs [Benchmark Harness](../benchmarks/harness.md) (`scripts/bench/solix_bench.py run --pin-cpu --warmup 2 --iterations 5`) on both `dev` and the downloaded stable binary (via `compare --same-host --cross-language --min-delta-ms 0.5`), runs `cargo llvm-cov --fail-under-lines 55` via [Coverage Gate](../verification/coverage_gate.md), runs [PR Risk Audit](../verification/pr_risk_audit.md) between `LATEST_STABLE_TAG` and `HEAD`, extracts the UTC timestamp and merge PR title, and assembles `$RUNNER_TEMP/dev_release_notes.md` via [Dev Release Notes](../publishing/dev_release_notes.md) (`scripts/release/assemble_dev_release_notes.py`).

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
