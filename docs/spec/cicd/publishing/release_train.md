# Release Train Automator (`prepare_release_train.py`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/release/prepare_release_train.py`](../../../../scripts/release/prepare_release_train.py) |
| **Last Verified** | `2026-12-03` |

## Summary

The Release Train Automator (`scripts/release/prepare_release_train.py`) computes synchronized release versions and changelogs for Solix's on-demand `dev -> master` release workflow ([`release.yml`](../../../../.github/workflows/release.yml)). It inspects all non-merge Conventional Commits between a production base reference (`origin/master` by default) and the integration head (`--head-ref`, passed as `origin/dev` in `release.yml`), determines the next Semantic Version (`X.Y.Z`), and emits structured JSON metadata alongside a standalone release-notes changelog section (and an optional PR preview body when `--pr-body-out` is passed).

When invoked with `--write` and at least one queued commit, the script atomically synchronizes the computed version across every versioned artifact in the repository: the root Cargo workspace manifest, internal workspace crate dependencies, C and Rust FFI SDK headers and manifests, the VS Code extension manifests and packaged `.vsix` asset, `Cargo.lock`, and six Keep-a-Changelog files. It then delegates to [Solix Package Version Bumper (`bump_solix_projects.py`)](version_bump.md) so first-party packages under `libraries/` and `examples/` advance in parallel according to their own path-scoped commit histories.

> [!NOTE]
> The on-demand `workflow_dispatch` [Production Release Workflow](../workflows/production_release.md) invokes `prepare_release_train.py --base-ref origin/master --head-ref origin/dev --override "$OVERRIDE" --write --json-out ... --changelog-out ...` inside its `prepare-release` job before verifying and promoting `master`. The script also retains optional `--pr-labels` and `--pr-body-out` CLI flags for manual preview runs.

## CLI Invocation & Flag Reference

Running without `--write` performs a safe read-only preview of the next SemVer version, reason, and changelog without modifying manifests or lockfiles.

```bash
# Dry-run preview of dev -> master release calculation
python3 scripts/release/prepare_release_train.py \
  --base-ref origin/master \
  --head-ref origin/dev \
  --override auto \
  --json-out /tmp/release_meta.json \
  --changelog-out /tmp/release_changelog.md

# Production write invocation used by release.yml
python3 scripts/release/prepare_release_train.py \
  --base-ref origin/master \
  --head-ref origin/dev \
  --override auto \
  --write \
  --json-out /tmp/release_meta.json \
  --changelog-out /tmp/release_changelog.md
```

| Flag | Default | Behavior |
| :--- | :--- | :--- |
| `--base-ref <ref>` | `origin/master` | Production branch reference read for current workspace version and commit base. |
| `--head-ref <ref>` | `HEAD` | Integration branch reference (`origin/dev` in `release.yml`). |
| `--override <val>` | `auto` | Bump override: `auto`, `patch`, `minor`, `major`, or exact `X.Y.Z` (or `vX.Y.Z`). |
| `--pr-labels <csv>` | `""` | Comma-separated PR labels checked for `release:major`, `release:minor`, `release:patch`. |
| `--write` | `false` | Apply version bumps, lockfile sync, changelog edits, and `bump_solix_projects.py`. |
| `--no-lock-sync` | `false` | Skip `cargo update --workspace --offline` lockfile synchronization when `--write` is set. |
| `--json-out <path>` | `None` | Write `{has_changes, current_version, next_version, reason, commit_count}` JSON. |
| `--pr-body-out <path>` | `None` | Write optional Markdown PR preview summary. |
| `--changelog-out <path>` | `None` | Write standalone Markdown changelog section for the new release version. |

## Conventional Commit Analysis & SemVer Precedence

Release calculation begins by reading `[workspace.package].version` from `Cargo.toml` on `--base-ref` via `git show <base_ref>:Cargo.toml`, falling back to the working-tree `Cargo.toml` if the git object cannot be resolved. Commit history is collected with `git log --no-merges --format=%H%x1f%s%x1f%b%x1e <base_ref>..<head_ref>`, and records whose subject begins with `chore(release):` or `Merge ` are filtered out so prior release bookkeeping never inflates subsequent version bumps. Each remaining subject is matched against Conventional Commit syntax (`type(scope)!: description`), while commit bodies are scanned for `BREAKING CHANGE:` or `BREAKING-CHANGE:` footers; non-conforming subjects default to type `chore`.

`determine_bump_kind` resolves the target bump or exact version using a strict five-tier precedence hierarchy:
1. An explicit `X.Y.Z` (or `vX.Y.Z`) value passed via `--override` takes absolute precedence and sets the exact target version.
2. A manual bump keyword (`major`, `minor`, or `patch`) passed via `--override` forces that SemVer increment regardless of commit content.
3. Optional comma-separated labels passed via `--pr-labels` are checked in descending severity (`release:major`, then `release:minor`, then `release:patch`) when invoked manually for PR-based previews.
4. Any commit flagged with `!` or a breaking-change footer triggers a `major` bump (`X+1.0.0`).
5. Any `feat` commit triggers a `minor` bump (`X.Y+1.0`); otherwise, all non-breaking fixes, documentation, refactoring, and tooling commits produce a `patch` bump (`X.Y.Z+1`).

## Synchronized Workspace & SDK Propagation

Passing `--write` applies the calculated version across all repository surfaces whenever at least one non-excluded commit exists ahead of `--base-ref`. In root `Cargo.toml`, `update_cargo_toml_version` updates `[workspace.package].version` and rewrites internal path/version declarations for `solix-common`, `solix-compilation`, `solix-runtime`, `solix-lsp`, and `solix-dap`. Lockfile parity is preserved by running `cargo update --workspace --offline` (falling back to `cargo metadata --format-version 1` if offline update fails) unless `--no-lock-sync` is supplied.

Native and editor SDKs stay locked to the same release version. `update_c_ffi_version` updates `project(solix_ffi VERSION X.Y.Z LANGUAGES ...)` in `ffi/c/CMakeLists.txt` along with `SOLIX_FFI_VERSION` and `SOLIX_FFI_VERSION_{MAJOR,MINOR,PATCH}` macros in `ffi/c/include/solix_ffi.h`. `update_rust_ffi_version` updates the standalone `ffi/rust/Cargo.toml` package version. `update_vscode_extension_version` updates `version` in `editors/vscode/package.json` and `editors/vscode/package-lock.json`, and when `editors/vscode/node_modules/` and `npm` are present, executes `npm run package` and stages `editors/vscode/build/solix-language.vsix` into `crates/solix-toolchain/assets/vscode/solix-language.vsix`. Finally, if `scripts/release/bump_solix_projects.py` exists, it is invoked as a subprocess with `--base-ref`, `--head-ref`, and `--write`.

> [!IMPORTANT]
> Because `--write` is gated on `bool(commits)`, invoking `prepare_release_train.py --write` when `origin/master..HEAD` has zero non-release commits is a safe no-op that still emits JSON metadata with `"has_changes": false`.

## Changelog Rendering & Release Train Outputs

`render_changelog_section` formats commits into a Keep-a-Changelog section (`## [<next_version>] - YYYY-MM-DD`) grouped under `cliff.toml`-aligned headings (`Build System`, `Continuous Integration`, `Documentation`, `Features`, `Bug Fixes`, `Performance`, `Refactoring`, `Style`, `Testing`, and `Miscellaneous Tasks`). When `--write` is active, `prepend_changelog_section` inserts this section into `CHANGELOG.md`, `crates/solix-common/CHANGELOG.md`, `crates/solix-compilation/CHANGELOG.md`, `crates/solix-runtime/CHANGELOG.md`, `ffi/rust/CHANGELOG.md`, and `ffi/c/CHANGELOG.md`, skipping any file that already contains `## [<next_version>]` to guarantee idempotency across repeated PR syncs.

Workflows consume the script's outputs through three optional file flags: `--json-out` writes `{has_changes, current_version, next_version, reason, commit_count}`, `--changelog-out` writes the standalone version section consumed by `release.yml` for GitHub Release notes, and `--pr-body-out` optionally renders a Markdown preview summary for manual dry-run or PR-review workflows.

---

## References

### Uses / Redirects To
- [Publishing Index](README.md) — Parent category overview organizing all release and documentation publishing tools.
- [Solix Package Version Bumper (`bump_solix_projects.py`)](version_bump.md) — Subprocess invoked by `prepare_release_train.py --write` to bump `libraries/*` and `examples/*` independently.

### Used By / Referenced From
- [Publishing Index](README.md) — Indexes `prepare_release_train.py` as the release-train coordinator.
- [Production Release Workflow](../workflows/production_release.md) — Calls `prepare_release_train.py --write` during `workflow_dispatch` releases to compute version bumps and stage release notes.
- [CICD Architecture](../../../architecture/cicd.md) — Documents the on-demand `dev -> master` production release pipeline powered by this script.
