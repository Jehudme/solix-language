# GitHub Wiki One-Way Mirror (`sync_github_wiki.py`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/docs/sync_github_wiki.py`](../../../../scripts/docs/sync_github_wiki.py) |
| **Last Verified** | `2026-12-03` |

## Summary

The GitHub Wiki One-Way Mirror (`scripts/docs/sync_github_wiki.py`) stages a clean, flattened copy of Solix's user-facing documentation into a target GitHub Wiki clone directory (`--output`) without modifying or deleting any source files in `docs/`. Because GitHub Wikis operate as flat Git repositories that do not preserve nested directory hierarchies in page URLs, the script translates nested paths into deterministic `--`-delimited wiki page names and generates both `Home.md` and `_Sidebar.md`.

Mirroring is strictly one-way from the repository `docs/` source of truth (`docs/README.md`, `docs/guide/`, `docs/architecture/`, and `docs/spec/`, excluding `docs/guidelines/`). Every staged wiki page is prefixed with a release-version banner tied to `[workspace.package].version` (or `--version`) so readers pinned to older releases are guided directly to their matching Git tag's `/docs` tree or to their local `solix wiki` offline portal.

> [!IMPORTANT]
> Never edit the GitHub Wiki directly through the GitHub web UI: the next release run of `sync_github_wiki.py` clears all non-`.git` files in `--output` and overwrites every page from `docs/`.

## CLI Invocation & Flag Reference

To test wiki flattening and link rewriting locally without touching a GitHub Wiki remote, stage into an empty temporary directory:

```bash
python3 scripts/docs/sync_github_wiki.py \
  --output /tmp/solix_wiki_preview \
  --version 3.0.0
```

| Flag | Default | Behavior |
| :--- | :--- | :--- |
| `--output <dir>` | Required | Target GitHub Wiki clone/staging directory (preserves `.git/`, clears all other stale files). |
| `--version <str>` | `[workspace.package].version` in `Cargo.toml` | Release version string injected into page banners, `_Sidebar.md`, and source blob URLs. |

## One-Way Mirroring, Filename Flattening & Sidebar Generation

When `stage_github_wiki` runs, it preserves any existing `.git` directory inside `--output` while removing all other stale files and subdirectories so deleted or renamed `docs/` pages do not linger in the published Wiki. It collects `docs/README.md` followed by all sorted `*.md` files under `MIRROR_DIRS = ("guide", "architecture", "spec")`.

`docs_rel_to_wiki_page_name` maps `README.md` to `Home`, and flattens every other path by stripping `.md` and replacing `/` with `--` (for example, `spec/cicd/publishing/wiki_sync.md` becomes `spec--cicd--publishing--wiki_sync`, written as `spec--cicd--publishing--wiki_sync.md`). As pages are staged, `stage_github_wiki` constructs `_Sidebar.md` starting with `## Solix v<version>`, a link to `Home`, a reminder to use `solix wiki` offline, and an indented hierarchy whose indentation depth is derived from the number of `--` segments in each page name.

## Link Rewriting & Version Banner Injection

Before writing each `.md` file, `build_version_banner` prepends a blockquote banner stating the published `Solix v<version>` tag (read from `Cargo.toml` `[workspace.package].version` or overridden via `--version`), linking to the exact repository source file on `https://github.com/Jehudme/solix-language/blob/v<version>/<repo_rel>`, and directing older-version users to `tags` or local `solix wiki`.

`rewrite_markdown_for_wiki` scans non-fenced lines (preserving ```` ``` ```` code blocks untouched) and transforms relative Markdown links (`LINK_RE`):
- Links targeting another mirrored page in `wiki_map` are rewritten to `<WikiPageName>#<anchor>`.
- Links targeting repository files outside the wiki mirror (such as `crates/`, `scripts/`, or `docs/guidelines/`) are rewritten to `https://github.com/Jehudme/solix-language/blob/v<version>/<repo_rel>#<anchor>`.
- Anchor-only (`#...`) and external (`http://`, `https://`, `mailto:`) links are preserved verbatim.

---

## References

### Uses / Redirects To
- [Publishing Index](README.md) — Parent category overview organizing all release and documentation publishing tools.
- [Offline HTML Documentation Builder (`build_docs_site.py`)](docs_site_builder.md) — Companion documentation builder producing the offline `solix wiki` HTML portal from the same `docs/` source set.

### Used By / Referenced From
- [Publishing Index](README.md) — Indexes `sync_github_wiki.py` as the GitHub Wiki one-way mirror.
- [Production Release Workflow](../workflows/production_release.md) — Invokes `sync_github_wiki.py` after `master` releases to publish updated Wiki documentation.
- [CICD Architecture](../../../architecture/cicd.md) — Documents one-way GitHub Wiki synchronization alongside offline portal generation.
