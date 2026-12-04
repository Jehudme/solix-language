# Release Train Automator (`prepare_release_train.py`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/release/prepare_release_train.py`](../../../../scripts/release/prepare_release_train.py) |
| **Last Verified** | `2026-12-03` |

## Summary

The Release Train Automator (`scripts/release/prepare_release_train.py`) drives Solix's two-wave `dev -> master` release gate (`release-plz/dev-to-master`). It inspects all non-merge Conventional Commits between a production base reference (`origin/master` by default) and the integration head (`HEAD`), determines the next Semantic Version (`X.Y.Z`), and generates both structured JSON metadata and a formatted Release Train pull request description for maintainer review.

When invoked with `--write` and at least one queued commit, the script atomically synchronizes the computed version across every versioned artifact in the repository: the root Cargo workspace manifest, internal workspace crate dependencies, C and Rust FFI SDK headers and manifests, the VS Code extension manifests and packaged `.vsix` asset, `Cargo.lock`, and six Keep-a-Changelog files. It then delegates to [Solix Package Version Bumper (`bump_solix_projects.py`)](version_bump.md) so first-party packages under `libraries/` and `examples/` advance in parallel according to their own path-scoped commit histories.

> [!NOTE]
> The [Production Release Workflow](../workflows/production_release.md) runs `prepare_release_train.py` both in preview mode to maintain the `release-plz/dev-to-master` PR body and in write mode when maintainer labels or manual overrides adjust the target version before merging into `master`.

## Conventional Commit Analysis & SemVer Precedence

Release calculation begins by reading `[workspace.package].version` from `Cargo.toml` on `--base-ref` via `git show <base_ref>:Cargo.toml`, falling back to the working-tree `Cargo.toml` if the git object cannot be resolved. Commit history is collected with `git log --no-merges --format=%H%x1f%s%x1f%b%x1e <base_ref>..HEAD`, and records whose subject begins with `chore(release):` or `Merge ` are filtered out so prior release-train bookkeeping never inflates subsequent version bumps. Each remaining subject is matched against Conventional Commit syntax (`type(scope)!: description`), while commit bodies are scanned for `BREAKING CHANGE:` or `BREAKING-CHANGE:` footers; non-conforming subjects default to type `chore`.

`determine_bump_kind` resolves the target bump or exact version using a strict five-tier precedence hierarchy:
1. An explicit `X.Y.Z` (or `vX.Y.Z`) value passed via `--override` takes absolute precedence and sets the exact target version.
2. A manual bump keyword (`major`, `minor`, or `patch`) passed via `--override` forces that SemVer increment regardless of commit content.
3. Comma-separated pull request labels passed via `--pr-labels` are checked in descending severity (`release:major`, then `release:minor`, then `release:patch`), enabling maintainers to adjust the Release Train PR directly from the GitHub UI.
4. Any commit flagged with `!` or a breaking-change footer triggers a `major` bump (`X+1.0.0`).
5. Any `feat` commit triggers a `minor` bump (`X.Y+1.0`); otherwise, all non-breaking fixes, documentation, refactoring, and tooling commits produce a `patch` bump (`X.Y.Z+1`).

## Synchronized Workspace & SDK Propagation

Passing `--write` applies the calculated version across all repository surfaces whenever at least one non-excluded commit exists ahead of `--base-ref`. In root `Cargo.toml`, `update_cargo_toml_version` updates `[workspace.package].version` and rewrites internal path/version declarations for `solix-common`, `solix-compilation`, `solix-runtime`, `solix-lsp`, and `solix-dap`. Lockfile parity is preserved by running `cargo update --workspace --offline` (falling back to `cargo metadata --format-version 1` if offline update fails) unless `--no-lock-sync` is supplied.

Native and editor SDKs stay locked to the same release version. `update_c_ffi_version` updates `project(solix_ffi VERSION X.Y.Z LANGUAGES ...)` in `ffi/c/CMakeLists.txt` along with `SOLIX_FFI_VERSION` and `SOLIX_FFI_VERSION_{MAJOR,MINOR,PATCH}` macros in `ffi/c/include/solix_ffi.h`. `update_rust_ffi_version` updates the standalone `ffi/rust/Cargo.toml` package version. `update_vscode_extension_version` updates `version` in `editors/vscode/package.json` and `editors/vscode/package-lock.json`, and when `editors/vscode/node_modules/` and `npm` are present, executes `npm run package` and stages `editors/vscode/build/solix-language.vsix` into `crates/solix-toolchain/assets/vscode/solix-language.vsix`. Finally, if `scripts/release/bump_solix_projects.py` exists, it is invoked as a subprocess with `--base-ref`, `--head-ref`, and `--write`.

> [!IMPORTANT]
> Because `--write` is gated on `bool(commits)`, invoking `prepare_release_train.py --write` when `origin/master..HEAD` has zero non-release commits is a safe no-op that still emits JSON metadata with `"has_changes": false`.

## Changelog Rendering & Release Train Outputs

`render_changelog_section` formats commits into a Keep-a-Changelog section (`## [<next_version>] - YYYY-MM-DD`) grouped under `cliff.toml`-aligned headings (`Build System`, `Continuous Integration`, `Documentation`, `Features`, `Bug Fixes`, `Performance`, `Refactoring`, `Style`, `Testing`, and `Miscellaneous Tasks`). When `--write` is active, `prepend_changelog_section` inserts this section into `CHANGELOG.md`, `crates/solix-common/CHANGELOG.md`, `crates/solix-compilation/CHANGELOG.md`, `crates/solix-runtime/CHANGELOG.md`, `ffi/rust/CHANGELOG.md`, and `ffi/c/CHANGELOG.md`, skipping any file that already contains `## [<next_version>]` to guarantee idempotency across repeated PR syncs.

Workflows consume the script's outputs through three optional file flags: `--json-out` writes `{has_changes, current_version, next_version, reason, commit_count}`, `--pr-body-out` writes the formatted Release Train PR description documenting label override instructions (`release:patch`, `release:minor`, `release:major`) and the changelog preview, and `--changelog-out` writes the standalone version section for release notes or tagging steps.

---

## References

### Uses / Redirects To
- [Publishing Index](README.md) — Parent category overview organizing all release and documentation publishing tools.
- [Solix Package Version Bumper (`bump_solix_projects.py`)](version_bump.md) — Subprocess invoked by `prepare_release_train.py --write` to bump `libraries/*` and `examples/*` independently.

### Used By / Referenced From
- [Publishing Index](README.md) — Indexes `prepare_release_train.py` as the release-train coordinator.
- [Production Release Workflow](../workflows/production_release.md) — Calls `prepare_release_train.py` to manage the `dev -> master` release pull request and version bumps.
- [CICD Architecture](../../../architecture/cicd.md) — Documents the two-wave `dev -> master` release train model powered by this script.
