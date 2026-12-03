# Release & Publishing Scripts Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/release/`](../../../../../scripts/release/), [`scripts/docs/`](../../../../../scripts/docs/) |
| **Last Verified** | `2026-12-03` |

## Summary
Specifies release-train scripts building bundled packages, bumping workspace versions, assembling release notes, generating offline HTML docs, and syncing GitHub Wiki.

## Publishing Scripts

- [Default Library Cross-Builder (`build_default_libraries.py`)](library_builder.md) — Builds universal cross-platform `solixlib` `.slxp` archives across Linux, Windows, and macOS triples insi
- [Bundled Packages Merger (`merge_bundled_packages.py`)](bundle_merger.md) — Merges platform-specific native libraries produced across CI runners into unified multi-platform `.slxp` 
- [Solix Package Version Bumper (`bump_solix_projects.py`)](version_bump.md) — Reads Conventional Commits affecting `libraries/*` and `examples/*`, bumps `manifest.yaml` versions clean
- [Release Train Automator (`prepare_release_train.py`)](release_train.md) — Calculates SemVer bump from `origin/master..HEAD` commits, synchronizes root/crate/VS Code/C/Rust FFI ver
- [Dev Pre-Release Notes Assembler (`assemble_dev_release_notes.py`)](dev_release_notes.md) — Renders rolling `dev` Pre-Release Markdown featuring UTC update timestamp (`--updated-at`), latest trigge
- [Offline HTML Documentation Builder (`build_docs_site.py`)](docs_site_builder.md) — Generates self-contained static HTML, navigation tree (`app.js`), and client-side search index (`search_i
- [GitHub Wiki One-Way Mirror (`sync_github_wiki.py`)](wiki_sync.md) — Flattens `docs/` user pages (`README`, `guide/`, `architecture/`, `spec/`) into GitHub Wiki Markdown file

---

## References

### Uses / Redirects To
- [Default Library Cross-Builder (`build_default_libraries.py`)](library_builder.md) — Builds universal cross-platform `solixlib` `.slxp` archives across Linux, Windows, and mac
- [Bundled Packages Merger (`merge_bundled_packages.py`)](bundle_merger.md) — Merges platform-specific native libraries produced across CI runners into unified multi-pl
- [Solix Package Version Bumper (`bump_solix_projects.py`)](version_bump.md) — Reads Conventional Commits affecting `libraries/*` and `examples/*`, bumps `manifest.yaml`
- [Release Train Automator (`prepare_release_train.py`)](release_train.md) — Calculates SemVer bump from `origin/master..HEAD` commits, synchronizes root/crate/VS Code
- [Dev Pre-Release Notes Assembler (`assemble_dev_release_notes.py`)](dev_release_notes.md) — Renders rolling `dev` Pre-Release Markdown featuring UTC update timestamp (`--updated-at`)
- [Offline HTML Documentation Builder (`build_docs_site.py`)](docs_site_builder.md) — Generates self-contained static HTML, navigation tree (`app.js`), and client-side search i
- [GitHub Wiki One-Way Mirror (`sync_github_wiki.py`)](wiki_sync.md) — Flattens `docs/` user pages (`README`, `guide/`, `architecture/`, `spec/`) into GitHub Wik
- [Bundling Index](../../compilation/bundling/README.md) — `.slxp` archive packaging.
- [Solixlib Packaging](../../solixlib/packaging/README.md) — Bundled stdlib outputs.
- [Wiki Generator Tool](../../toolchain/tools/wiki_generator.md) — Offline `solix wiki` bundle.

### Used By / Referenced From
- [CICD Index](../README.md) — Parent CICD tree.
- [Dev Release Workflow](../workflows/dev_release.md) — Calls notes & library builders.
- [Production Release Workflow](../workflows/production_release.md) — Calls release train, docs & wiki sync.
