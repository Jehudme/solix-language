# Production Release Workflow (`release.yml`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`.github/workflows/release.yml`](../../../../.github/workflows/release.yml) |
| **Last Verified** | `2026-12-03` |

## Summary

The Production Release workflow (`.github/workflows/release.yml`, named `Release`) is the unified, maintainer-dispatched pipeline that promotes verified `dev` commits to `master` and publishes every official Solix artifact. In a single coordinated DAG, it verifies that `origin/dev` passed all required CI status checks, computes and applies synchronized SemVer bumps and changelogs across Cargo crates, C/Rust FFI headers, bundled libraries, examples, and the VS Code extension, validates the post-bump workspace, pushes the release commit and immutable `vX.Y.Z` tag to `master`, publishes all four workspace crates to crates.io, builds universal five-target bundled `.slxarc` archives, orchestrates `cargo-dist` multi-platform binaries and installers, runs same-host release benchmarks, publishes the GitHub Release, mirrors versioned documentation to the GitHub Wiki, and merges the release commit back into `dev`.

To protect `master` branch protection rules and crates.io credentials, the workflow isolates privileged mutations inside `prepare-release`, `sync-wiki`, and `sync-dev` using `secrets.RELEASE_TOKEN` and `secrets.CARGO_REGISTRY_TOKEN`, while keeping `dry_run: true` non-destructive so maintainers can validate the entire build and packaging pipeline without mutating Git refs or publishing packages.

> [!CAUTION]
> Protected branch pushes to `master`, immutable `vX.Y.Z` tags, GitHub Wiki pushes, and `[skip ci]` sync PR merges back into `dev` require `secrets.RELEASE_TOKEN` (a maintainer PAT or app token with bypass/write authority), because GitHub's default `GITHUB_TOKEN` cannot push to protected branches or trigger downstream workflows.

## Triggers, Inputs & Permissions

The workflow triggers exclusively via `workflow_dispatch` with three inputs: `bump` (`auto`, `patch`, `minor`, `major`, defaulting to `auto` for Conventional Commit inference), `version` (an optional exact `X.Y.Z` SemVer override), and `dry_run` (boolean, defaulting to `false`). Its `run-name` displays `Release | <version-or-bump>` with an optional `(dry-run)` suffix, and it sets `SOLIX_RELEASE_CHANNEL: release` globally.

Top-level `permissions:` restricts `contents` to `read`. Only `prepare-release`, `host`, `sync-wiki`, and `sync-dev` elevate `contents: write`. All third-party actions (`actions/checkout`, `actions/cache`, `actions/upload-artifact`, `actions/download-artifact`, `dtolnay/rust-toolchain`, `Swatinem/rust-cache`, `mlugg/setup-zig`) pin 40-character commit SHAs enforced by `zizmor`, with `promote` carrying `# zizmor: ignore[use-trusted-publishing]` for `CARGO_REGISTRY_TOKEN` usage.

## Job DAG & Execution Stages

1. **`prepare-release` (`Prepare Release, Verify Bump & Promote master`):** Checks out `dev` (`fetch-depth: 0`, `persist-credentials: false`) and configures [Composite Setup Action (`solix-setup`)](solix_setup.md). It queries GitHub check runs on the latest non-`[skip ci]` commit on `origin/dev` (falling back to its merged PR head SHA) to verify that `Lint, Formatting & Documentation Gate`, `Security & Supply-Chain Audit`, and all three `Test Matrix` OSes succeeded (downgrading missing checks to `::warning::` when `dry_run` is `true`). Next, it verifies `origin/master..origin/dev` has commits ahead and invokes [Release Train](../publishing/release_train.md) (`scripts/release/prepare_release_train.py --write`) to compute `version`, `tag`, `dist_tag`, and `previous_tag` and stage `staging-release-notes/release_changelog.md`. After building offline docs (`staged-offline-docs`) and running `cargo test --workspace --locked` plus version-parity assertions and `cargo package --locked --allow-dirty` dry-runs on `solix-common` and `solix-ffi`, the `promote` step (skipped on `dry_run`) commits all bumped files as `solix-release-bot`, creates annotated tag `vX.Y.Z`, pushes `HEAD:refs/heads/master` and `refs/tags/vX.Y.Z` using `RELEASE_TOKEN`, and publishes `solix-common`, `solix-ffi`, (after polling crates.io index up to 12 attempts x 10s) `solix-compilation`, and `solix-runtime`. It finishes by uploading `artifacts-release-notes`.
2. **`build-vscode-extension` (`Build & Package VS Code Extension`):** Depends on `prepare-release`. Checks out `master` (or the dispatch branch on `dry_run`), provisions Node.js 22 via `solix-setup`, runs `npm ci && npm run compile && npm run package`, and uploads `artifacts-vscode-extension` (`solix-language.vsix`).
3. **`build-bundled-libs` (`Build Universal Bundled Libraries (Docker Containerized)`):** Depends on `prepare-release`. Restores `solix-bundled-release-universal-*` cache or installs all five desktop Rust targets (`x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-pc-windows-gnu`, `x86_64-apple-darwin`, `aarch64-apple-darwin`), `cross` v0.2.5, and `cmake`, runs `scripts/release/build_default_libraries.py --profiles release --no-install` (see [Library Builder](../publishing/library_builder.md)), verifies every `raylib-*` `.slxarc` contains native binaries for all five triples, and uploads `bundled-packages-universal`.
4. **`plan` (`Plan Multi-Platform Distribution`):** Depends on `prepare-release`. Caches `cargo-dist` v0.28.0 (`cargo-dist-cache`), runs `dist host --steps=create "--tag=${TAG_VALUE}" --output-format=json` to compute the `artifacts_matrix`, and uploads `artifacts-plan-dist-manifest`.
5. **`benchmark-release` (`Run Same-Host Release Benchmarks`):** Depends on `prepare-release` and `plan`. Downloads `staged-offline-docs`, builds the release `solix` binary, downloads the previous release's Linux archive (or falls back to `--download-previous`), runs `scripts/bench/solix_bench.py` (`--same-host --cross-language --min-delta-ms 0.5`), appends the CI hardware variance warning, and uploads `artifacts-benchmarks`.
6. **`build-local-artifacts` (`build-local-artifacts (${{ join(matrix.targets, ', ') }})`):** Depends on `prepare-release`, `plan`, `build-bundled-libs`, and `build-vscode-extension`. Executes across the `cargo-dist` `artifacts_matrix`, installing `zig` `0.13.0` + `cargo-zigbuild` for Linux `aarch64` or `musl-tools` for `x86_64-unknown-linux-musl`, downloading `bundled-packages-universal`, `artifacts-vscode-extension`, and `staged-offline-docs`, staging non-colliding `.slxp` files on Linux `x86_64`, running `dist build`, and uploading `artifacts-build-local-*`.
7. **`build-global-artifacts` (`Build Global Release Installers`):** Depends on `prepare-release`, `plan`, and `build-local-artifacts`. Downloads `cargo-dist-cache` and all `artifacts-*`, runs `dist build --artifacts=global` to generate shell/PowerShell installers and checksums, and uploads `artifacts-build-global`.
8. **`host` (`Publish GitHub Release`):** Depends on all upstream build/benchmark jobs and runs only when `dry_run != 'true'` and every required job succeeded (allowing `build-global-artifacts` to be `skipped` or `success`). It runs `dist host --steps=upload --steps=release`, merges `release_changelog.md`, `cargo-dist` announcement notes, and `benchmark_comparison.md`, and edits or creates the `vX.Y.Z` GitHub Release with all collected assets.
9. **`sync-wiki` & `sync-dev`:** Both depend on `prepare-release` and `host` (running only when `dry_run != 'true'` and `host` succeeded). `sync-wiki` (`continue-on-error: true`) clones `${REPO}.wiki.git` via `RELEASE_TOKEN` and runs [Wiki Sync](../publishing/wiki_sync.md) (`scripts/docs/sync_github_wiki.py --version <X.Y.Z>`). `sync-dev` merges `origin/master` back into `dev` via a temporary `chore/sync-master-to-dev-<sha>` branch and auto-merges a PR titled `chore(release): sync master release state back to dev [skip ci]` with `--admin` so `dev` stays synchronized without re-triggering CI.

> [!IMPORTANT]
> `build-local-artifacts` requires `build-bundled-libs`, `build-vscode-extension`, and `staged-offline-docs` to finish before `dist build` runs so every distributed `solix` binary embeds the exact release-versioned standard library packages, VS Code `.vsix`, and offline HTML wiki.

## Artifacts & Failure Modes

If `origin/dev` lacks passing CI check runs or has zero commits ahead of `master` (when `dry_run` is `false`), `prepare-release` fails immediately before modifying any manifests or tags. If `crates.io` index propagation for `solix-common` takes longer than 120 seconds, `cargo publish -p solix-compilation` fails safely after the `master` tag is pushed, allowing a maintainer to re-run or publish remaining crates without losing tag consistency.

Because `sync-wiki` sets `continue-on-error: true` and exits cleanly when the `.wiki.git` remote is uninitialized, a missing GitHub Wiki never blocks `sync-dev` or marks a valid production release as failed.

---

## References

### Uses / Redirects To
- [Workflows Index](README.md) — Parent category index for all GitHub Actions workflows.
- [Composite Setup Action (`solix-setup`)](solix_setup.md) — Provisions Rust, Cargo caches, Python, Node.js, and bundled library caches across release jobs.
- [Continuous Integration Workflow (`ci.yml`)](ci.md) — Supplies the required `origin/dev` check runs verified by `prepare-release`.
- [Release Train](../publishing/release_train.md) — Specifies `prepare_release_train.py` version bumping and changelog staging.
- [Version Bump](../publishing/version_bump.md) — Specifies synchronized workspace version mutation rules.
- [Library Builder](../publishing/library_builder.md) — Builds universal five-target `.slxarc` standard library archives.
- [Docs Site Builder](../publishing/docs_site_builder.md) — Generates the embedded offline HTML portal packaged into release binaries.
- [Wiki Sync](../publishing/wiki_sync.md) — Mirrors versioned documentation to the GitHub Wiki in `sync-wiki`.
- [Benchmark Comparison](../benchmarks/comparison.md) — Produces same-host A/B release comparison Markdown for `host`.

### Used By / Referenced From
- [Workflows Index](README.md) — Lists `release.yml` as the production release pipeline.
- [Rolling Dev Pre-Release Workflow (`dev-release.yml`)](dev_release.md) — Publishes rolling `dev` snapshots between `release.yml` promotions.
