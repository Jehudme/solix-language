# Production Release Workflow (`release.yml`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`.github/workflows/release.yml`](../../../../.github/workflows/release.yml) |
| **Last Verified** | `2026-12-03` |

## Summary

The Production Release workflow (`.github/workflows/release.yml`, named `Release`) is the unified, maintainer-dispatched pipeline that promotes verified `dev` commits to `master` and publishes official Solix artifacts. It verifies `origin/dev` CI check runs, applies synchronized SemVer bumps and changelogs across the workspace, validates post-bump compilation, and pushes the immutable `vX.Y.Z` tag and `master` release commit.

Downstream jobs then publish all four crates to crates.io, build universal five-target bundled `.slxarc` archives, package `cargo-dist` multi-platform binaries and installers, run same-host release benchmarks, publish the GitHub Release, mirror versioned docs to the GitHub Wiki, and sync `master` back into `dev`. Privileged mutations stay isolated behind `secrets.RELEASE_TOKEN` and `secrets.CARGO_REGISTRY_TOKEN`, while `dry_run: true` exercises builds and packaging without mutating Git refs or publishing packages.

> [!CAUTION]
> Protected branch pushes to `master`, immutable `vX.Y.Z` tags, GitHub Wiki pushes, and `[skip ci]` sync PR merges back into `dev` require `secrets.RELEASE_TOKEN` (a maintainer PAT or app token with bypass/write authority), because GitHub's default `GITHUB_TOKEN` cannot push to protected branches or trigger downstream workflows.

## Triggers, Inputs & Permissions

The workflow triggers exclusively via `workflow_dispatch` with `SOLIX_RELEASE_CHANNEL: release` set globally and `run-name: "Release | ${{ inputs.version || inputs.bump || 'auto' }}${{ inputs.dry_run && ' (dry-run)' || '' }}"`.

```yaml
on:
  workflow_dispatch:
    inputs:
      bump:
        description: "Version bump strategy (auto from Conventional Commits, patch, minor, or major)"
        type: choice
        required: true
        default: "auto"
        options: [auto, patch, minor, major]
      version:
        description: "Optional exact SemVer override X.Y.Z (overrides bump choice)"
        type: string
        required: false
        default: ""
      dry_run:
        description: "Validate full release workflow without pushing master, tagging, or publishing"
        type: boolean
        required: false
        default: false
```

Top-level `permissions:` restricts `contents` to `read`; only `prepare-release`, `host`, `sync-wiki`, and `sync-dev` elevate `contents: write`. All third-party actions pin 40-character commit SHAs enforced by `zizmor`, with `promote` carrying `# zizmor: ignore[use-trusted-publishing]` for `CARGO_REGISTRY_TOKEN`.

## Job DAG & Execution Stages

The pipeline fans out from `prepare-release` into parallel asset, distribution, and benchmark jobs, converges at `host` to publish the GitHub Release, and finishes by mirroring docs and syncing `master` back to `dev`.

```mermaid
flowchart LR
    PREP["prepare-release"]
    VSC["build-vscode-extension"]
    LIBS["build-bundled-libs"]
    PLAN["plan"]
    BENCH["benchmark-release"]
    LOCAL["build-local-artifacts (matrix)"]
    GLOBAL["build-global-artifacts"]
    HOST["host (dry_run != true)"]
    WIKI["sync-wiki (continue-on-error)"]
    DEV["sync-dev"]

    PREP --> VSC
    PREP --> LIBS
    PREP --> PLAN
    PREP --> BENCH
    PLAN --> BENCH
    PREP --> LOCAL
    PLAN --> LOCAL
    LIBS --> LOCAL
    VSC --> LOCAL
    PREP --> GLOBAL
    PLAN --> GLOBAL
    LOCAL --> GLOBAL
    PREP --> HOST
    PLAN --> HOST
    VSC --> HOST
    LIBS --> HOST
    LOCAL --> HOST
    GLOBAL --> HOST
    BENCH --> HOST
    HOST --> WIKI
    HOST --> DEV
    PREP --> WIKI
    PREP --> DEV
```

### Job Summary Table

| Job | Runner | Needs | Condition | Key Artifacts / Secrets |
| :--- | :--- | :--- | :--- | :--- |
| `prepare-release` | `ubuntu-latest` | — | Always | Uploads `staged-offline-docs`, `artifacts-release-notes`; `RELEASE_TOKEN`, `CARGO_REGISTRY_TOKEN` |
| `build-vscode-extension` | `ubuntu-latest` | `prepare-release` | Always | Uploads `artifacts-vscode-extension` (`solix-language.vsix`) |
| `build-bundled-libs` | `ubuntu-latest` | `prepare-release` | Always | Cache `solix-bundled-release-universal-*`; uploads `bundled-packages-universal` |
| `plan` | `ubuntu-latest` | `prepare-release` | Always | Uploads `cargo-dist-cache`, `artifacts-plan-dist-manifest`; `GITHUB_TOKEN` |
| `benchmark-release` | `ubuntu-latest` | `prepare-release`, `plan` | Always | Downloads `staged-offline-docs`; uploads `artifacts-benchmarks`; `GITHUB_TOKEN` |
| `build-local-artifacts` | `${{ matrix.runner }}` | `prepare-release`, `plan`, `build-bundled-libs`, `build-vscode-extension` | `artifacts_matrix.include != null` | Downloads bundled libs, `.vsix`, docs; uploads `artifacts-build-local-*` |
| `build-global-artifacts` | `ubuntu-latest` | `prepare-release`, `plan`, `build-local-artifacts` | Always | Downloads `cargo-dist-cache`, `artifacts-*`; uploads `artifacts-build-global` |
| `host` | `ubuntu-latest` | All 7 upstream jobs | `dry_run != 'true'` and upstream `success` (`build-global-artifacts` may be `skipped`) | Uploads `artifacts-dist-manifest`; publishes GitHub Release (`GITHUB_TOKEN`) |
| `sync-wiki` | `ubuntu-latest` | `prepare-release`, `host` | `dry_run != 'true'` and `host == 'success'` (`continue-on-error: true`) | Pushes `.wiki.git` via `RELEASE_TOKEN` |
| `sync-dev` | `ubuntu-latest` | `prepare-release`, `host` | `dry_run != 'true'` and `host == 'success'` | Creates and `--admin` merges sync PR to `dev` via `RELEASE_TOKEN` |

### `prepare-release` (`Prepare Release, Verify Bump & Promote master`)

Checks out `dev` (`fetch-depth: 0`) and configures [Composite Setup Action (`solix-setup`)](solix_setup.md). It queries GitHub check runs on the latest non-`[skip ci]` commit on `origin/dev` (falling back to its merged PR head SHA) to verify `Lint, Formatting & Documentation Gate`, `Security & Supply-Chain Audit`, and all three `Test Matrix` OSes succeeded (warning-only on `dry_run`).

Next, it verifies `origin/master..origin/dev` has commits ahead and runs [Release Train](../publishing/release_train.md) (`prepare_release_train.py --write`) to emit `version`, `tag`, `dist_tag`, and `previous_tag` plus `staging-release-notes/release_changelog.md`. After staging `staged-offline-docs`, running `cargo test --workspace --locked`, verifying crate version parity, and dry-running `cargo package` for `solix-common` and `solix-ffi`, the `promote` step (skipped on `dry_run`) commits as `solix-release-bot`, tags `vX.Y.Z`, pushes to `master` via `RELEASE_TOKEN`, publishes `solix-common` and `solix-ffi`, polls the crates.io index (up to 12 attempts x 10s), publishes `solix-compilation` and `solix-runtime`, and uploads `artifacts-release-notes`.

### `build-vscode-extension` & `build-bundled-libs`

`build-vscode-extension` checks out `master` (or the dispatch branch on `dry_run`), sets up Node.js 22 via `solix-setup`, runs `npm ci && npm run compile && npm run package`, and uploads `artifacts-vscode-extension` (`solix-language.vsix`).

`build-bundled-libs` restores `solix-bundled-release-universal-*` or installs all five desktop Rust targets (`x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-pc-windows-gnu`, `x86_64-apple-darwin`, `aarch64-apple-darwin`), `cross` v0.2.5, and `cmake`. It runs `scripts/release/build_default_libraries.py --profiles release --no-install` (see [Library Builder](../publishing/library_builder.md)), verifies every `raylib-*` `.slxarc` contains binaries for all five triples, and uploads `bundled-packages-universal`.

### `plan` & `benchmark-release`

`plan` caches `cargo-dist` v0.28.0 (`cargo-dist-cache`), runs `dist host --steps=create "--tag=${TAG_VALUE}" --output-format=json` to compute `artifacts_matrix`, and uploads `artifacts-plan-dist-manifest`.

`benchmark-release` downloads `staged-offline-docs`, builds the release `solix` binary, downloads the previous release's Linux archive (falling back to `--download-previous`), runs `scripts/bench/solix_bench.py` (`--same-host --cross-language --min-delta-ms 0.5`), appends the CI hardware variance warning, and uploads `artifacts-benchmarks`.

### `build-local-artifacts` & `build-global-artifacts`

`build-local-artifacts` fans out across `artifacts_matrix`, installing `zig` `0.13.0` + `cargo-zigbuild` for Linux `aarch64` or `musl-tools` for `x86_64-unknown-linux-musl`. It downloads `bundled-packages-universal`, `artifacts-vscode-extension`, and `staged-offline-docs`, stages non-colliding `.slxp` archives on Linux `x86_64`, runs `dist build`, and uploads `artifacts-build-local-*`.

`build-global-artifacts` downloads `cargo-dist-cache` and all `artifacts-*`, runs `dist build --artifacts=global` to produce shell/PowerShell installers and checksums, and uploads `artifacts-build-global`.

### `host`, `sync-wiki` & `sync-dev`

`host` runs `dist host --steps=upload --steps=release`, combines `release_changelog.md`, `cargo-dist` announcement notes, and `benchmark_comparison.md`, and edits or creates the `vX.Y.Z` GitHub Release with all collected assets.

`sync-wiki` (`continue-on-error: true`) clones `${REPO}.wiki.git` via `RELEASE_TOKEN` and runs [Wiki Sync](../publishing/wiki_sync.md) (`sync_github_wiki.py --version <X.Y.Z>`). `sync-dev` merges `origin/master` back into `dev` on `chore/sync-master-to-dev-<sha>` and auto-merges a `[skip ci]` PR with `--admin` so `dev` stays synchronized without re-triggering CI.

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
