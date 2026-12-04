# Solix Package Version Bumper (`bump_solix_projects.py`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/release/bump_solix_projects.py`](../../../../scripts/release/bump_solix_projects.py) |
| **Last Verified** | `2026-12-03` |

## Summary

The Solix Package Version Bumper (`scripts/release/bump_solix_projects.py`) manages independent Semantic Versioning for all first-party Solix packages under `libraries/*` and example projects under `examples/*`. Rather than forcing every standard library or sample project to share the compiler workspace version, it evaluates path-scoped git history for each package directory so packages only bump when their own source files change.

When a library package receives a version bump under `--write`, the script updates that library's `manifest.yaml` and prepends a Keep-a-Changelog entry to its local `CHANGELOG.md`, then cascades the new library version into the dependency declarations of any sibling library or example `manifest.yaml` that depends on it. It can be executed standalone against `origin/dev..HEAD` or invoked automatically by [Release Train Automator (`prepare_release_train.py`)](release_train.md) during `dev -> master` release preparation.

> [!NOTE]
> Path-scoped package bumping ensures that modifying only `crates/solix-runtime/` never causes spurious version churn in `libraries/solixlib/`, while changes inside `libraries/solixlib/` automatically propagate to dependent example manifests.

## CLI Invocation & Flag Reference

Omitting `--write` previews which `libraries/*` and `examples/*` packages would bump and which downstream dependencies would cascade without modifying any files.

```bash
# Dry-run preview against origin/dev with JSON telemetry
python3 scripts/release/bump_solix_projects.py \
  --base-ref origin/dev \
  --head-ref HEAD \
  --json-out /tmp/project_bumps.json

# Persist version bumps, dependency cascades, and per-package changelogs
python3 scripts/release/bump_solix_projects.py \
  --base-ref origin/master \
  --head-ref origin/dev \
  --write
```

| Flag | Default | Behavior |
| :--- | :--- | :--- |
| `--base-ref <ref>` | `origin/dev` | Base git reference used for path-scoped `git log` queries. |
| `--head-ref <ref>` | `HEAD` | Head git reference compared against `--base-ref`. |
| `--write` | `false` | Persist updates to `manifest.yaml`, cascaded consumer dependencies, and per-package `CHANGELOG.md`. |
| `--json-out <path>` | `None` | Write structured JSON telemetry containing `bumped_projects` and `cascaded_dependency_updates`. |

## Package Discovery & Path-Scoped Commit Analysis

`discover_solix_projects` scans `libraries/` (`is_library=True`) and `examples/` (`is_library=False`) in sorted directory order for subdirectories containing a `manifest.yaml` file with a `version:` field. Each package's display name defaults to its directory name and is overridden by the `name:` field in `manifest.yaml` when present.

For every discovered project, `collect_project_commits` runs `git log --no-merges --format=%H%x1f%s%x1f%b%x1e <base_ref>..HEAD -- <project_relative_path>`, where `--base-ref` defaults to `origin/dev` and `--head-ref` defaults to `HEAD`. Commits whose subjects start with `chore(release):` or `Merge ` are excluded. `determine_project_bump_strategy` returns `None` when no commits touched the project path; otherwise it selects `major` if any commit uses `!` or a `BREAKING CHANGE:` / `BREAKING-CHANGE:` footer, `minor` if any commit has type `feat`, and `patch` for all other non-breaking changes.

## Manifest Updating, Dependency Cascading & Per-Package Changelogs

When `--write` is passed, each bumped project undergoes three deterministic updates. First, `update_manifest_package_version` rewrites the first `version: "..."` (or `'...'`) scalar in `manifest.yaml` to the incremented `X.Y.Z` string. Second, `prepend_project_changelog` formats the project's commits into a `## [<new_version>] - YYYY-MM-DD` section grouped by Conventional Commit type (`Features`, `Bug Fixes`, `Performance`, `Documentation`, `Refactoring`, `Testing`, `Build System`, `Continuous Integration`, `Style`, and `Miscellaneous Tasks`) and inserts it into `<project_dir>/CHANGELOG.md` unless `## [<new_version>]` is already present.

Third, once all individual project bumps are applied, `cascade_dependency_versions` iterates over every discovered project manifest and updates any `<library_name>: ... version: "<old>"` dependency block whose library was bumped during the run, recording each `(consumer_project, dependency_name, new_version)` tuple. Whether run in dry-run preview mode or `--write` mode, passing `--json-out <path>` emits structured telemetry containing `bumped_projects` and `cascaded_dependency_updates` arrays.

> [!IMPORTANT]
> Dependency cascading matches `<library_name>:` followed by a nested `version:` field in `manifest.yaml`; consumer `CHANGELOG.md` files are only updated when commits directly modify the consumer's own directory.

---

## References

### Uses / Redirects To
- [Publishing Index](README.md) — Parent category overview organizing all release and documentation publishing tools.
- [Release Train Automator (`prepare_release_train.py`)](release_train.md) — Invokes `bump_solix_projects.py --write` during `dev -> master` release preparation.

### Used By / Referenced From
- [Publishing Index](README.md) — Indexes `bump_solix_projects.py` as the per-package SemVer manager.
- [Release Train Automator (`prepare_release_train.py`)](release_train.md) — Delegates `libraries/*` and `examples/*` bumping to this script.
- [CICD Architecture](../../../architecture/cicd.md) — Documents independent first-party package versioning within the release pipeline.
