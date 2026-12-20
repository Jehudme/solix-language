# Release & Publishing Scripts Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/release/`](../../../../scripts/release/), [`scripts/docs/`](../../../../scripts/docs/) |
| **Last Verified** | `2026-12-03` |

## Summary

The Release & Publishing Scripts category specifies the deterministic Python automation under [`scripts/release/`](../../../../scripts/release/) and [`scripts/docs/`](../../../../scripts/docs/) that governs how Solix packages, versions, release notes, offline documentation portals, and GitHub Wiki mirrors are produced and synchronized. Rather than embedding complex version arithmetic, archive assembly, or HTML generation inside inline GitHub Actions YAML steps, Solix isolates each publishing concern into a standalone, testable CLI script that runs identically in CI workflows and local maintainer environments.

Across the integration and release lifecycle, these tools coordinate two distinct delivery tracks. On every verified push to `dev`, [Dev Pre-Release Notes Assembler (`assemble_dev_release_notes.py`)](dev_release_notes.md) combines benchmark, coverage, and risk-audit telemetry into rolling nightly notes. When changes graduate from `dev` to `master`, [Release Train Automator (`prepare_release_train.py`)](release_train.md) computes Conventional Commit SemVer bumps and synchronizes workspace, FFI, and VS Code versions.

> [!NOTE]
> Documentation artifacts follow the same repository-first discipline: [Offline HTML Documentation Builder (`build_docs_site.py`)](docs_site_builder.md) compiles user-facing Markdown into the self-contained portal embedded by [`solix wiki`](../../toolchain/tools/wiki_generator.md), while [GitHub Wiki One-Way Mirror (`sync_github_wiki.py`)](wiki_sync.md) stages flattened Markdown pages for the public GitHub Wiki without ever accepting reverse edits.

## Publishing Scripts

| Script | Specification | Primary Responsibility |
| :--- | :--- | :--- |
| `scripts/release/prepare_release_train.py` | [Release Train Automator](release_train.md) | Computes `dev -> master` SemVer bumps, syncs workspace/FFI/VS Code versions and changelogs, and emits PR metadata. |
| `scripts/release/assemble_dev_release_notes.py` | [Dev Pre-Release Notes Assembler](dev_release_notes.md) | Assembles rolling `dev` Pre-Release Markdown with UTC timestamps, merge titles, Linux/macOS & Windows 1-liner install commands, benchmarks, coverage, and risk audits. |
| `scripts/docs/build_docs_site.py` | [Offline HTML Documentation Builder](docs_site_builder.md) | Renders `docs/` user pages into standalone offline HTML, `app.js`, and `search_index.js` for `solix wiki`. |
| `scripts/docs/sync_github_wiki.py` | [GitHub Wiki One-Way Mirror](wiki_sync.md) | Flattens `docs/` user pages into GitHub Wiki filenames (`Home.md`, `_Sidebar.md`) with release banners. |

---

## References

### Uses / Redirects To
- [Release Train Automator (`prepare_release_train.py`)](release_train.md) — Specifies `origin/master..HEAD` SemVer calculation, lockstep workspace/FFI/VS Code synchronization, and release-train PR generation.
- [Dev Pre-Release Notes Assembler (`assemble_dev_release_notes.py`)](dev_release_notes.md) — Specifies rolling `dev` Pre-Release Markdown composition from CI telemetry artifacts.
- [Offline HTML Documentation Builder (`build_docs_site.py`)](docs_site_builder.md) — Specifies static HTML generation, relative link rewriting, and `file://` search indexing for `solix wiki`.
- [GitHub Wiki One-Way Mirror (`sync_github_wiki.py`)](wiki_sync.md) — Specifies filename flattening, `_Sidebar.md` construction, and version-banner injection for GitHub Wiki staging.
- [Bundling Index](../../compilation/bundling/README.md) — Defines the underlying `.slxp` and `.slxarc` archive formats produced by the compiler.
- [Wiki Generator Tool](../../toolchain/tools/wiki_generator.md) — Specifies how the `solix wiki` CLI command extracts and launches the HTML bundle built by `build_docs_site.py`.

### Used By / Referenced From
- [CICD Architecture](../../../architecture/cicd.md) — Integrates all publishing scripts into the end-to-end Solix CI/CD pipeline architecture.
- [CICD Index](../README.md) — Indexes this publishing category alongside workflows, verification gates, and benchmark harnesses.
- [Dev Release Workflow](../workflows/dev_release.md) — Invokes `build_default_libraries.py` and `assemble_dev_release_notes.py` on verified `dev` trunk builds.
- [Production Release Workflow](../workflows/production_release.md) — Invokes `prepare_release_train.py`, `build_default_libraries.py`, `build_docs_site.py`, and `sync_github_wiki.py` for `master` releases.
