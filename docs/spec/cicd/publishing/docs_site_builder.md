# Offline HTML Documentation Builder (`build_docs_site.py`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/docs/build_docs_site.py`](../../../../scripts/docs/build_docs_site.py) |
| **Last Verified** | `2026-12-03` |

## Summary

The Offline HTML Documentation Builder (`scripts/docs/build_docs_site.py`) compiles Solix's user-facing Markdown documentation into a self-contained static HTML portal staged at `crates/solix-toolchain/assets/docs/` (or a custom `--output` path). Because `solix wiki` opens local HTML files directly in the user's browser via `file://` without running a background HTTP server or relying on external CDNs, the generated site embeds all CSS, navigation logic, and search data locally.

The builder enforces a strict boundary between user documentation and internal contributor governance: it collects `docs/README.md` (`home`) alongside `docs/guide/`, `docs/architecture/`, and `docs/spec/`, while explicitly excluding `docs/guidelines/` and any `internals/` directories. It also supports optional `--api-dir name=path` flags to integrate pre-built API documentation directories into the `api/` section of the portal.

> [!NOTE]
> The toolchain runtime behavior that extracts this compiled portal to `~/.solix/docs/` and opens it in a browser is specified in [Wiki Generator Tool](../../toolchain/tools/wiki_generator.md) and [Toolchain Architecture](../../../architecture/toolchain.md).

## CLI Invocation & Flag Reference

```bash
# Default CI invocation staging into crates/solix-toolchain/assets/docs/
python3 scripts/docs/build_docs_site.py

# Local preview build into a temporary directory with version override
python3 scripts/docs/build_docs_site.py \
  --output /tmp/solix_docs_preview \
  --version 3.0.0-dev
```

| Flag | Default | Behavior |
| :--- | :--- | :--- |
| `--docs-dir <dir>` | `<repo>/docs` | Source Markdown root containing `README.md`, `guide/`, `architecture/`, and `spec/`. |
| `--output <dir>` | `<repo>/crates/solix-toolchain/assets/docs` | Destination static HTML directory (also emits `manifest.json`). |
| `--version <str>` | `[workspace.package].version` in `Cargo.toml` | Solix version string baked into HTML headers and external GitHub blob links. |
| `--api-dir <name=path>` | Repeatable (`None`) | Copies prebuilt API HTML into `<output>/api/<name>/` and indexes its `index.html` under `"api"`. |

## Source Collection, Exclusion Rules & Path Mapping

`collect_user_doc_sources` locates the repository root (containing `Cargo.toml` and `docs/`) and sweeps `docs/README.md` plus every `*.md` file under `USER_DOC_DIRS = ("guide", "architecture", "spec")`. Any file whose relative path contains `guidelines` or `internals` is skipped. `markdown_rel_to_html_rel` maps `README.md` files to `index.html` within their respective directory and converts all other `*.md` filenames to `*.html`. Non-Markdown static assets (such as images) inside `guide/`, `architecture/`, and `spec/` are copied verbatim to `--output`, excluding `internals/` paths.

When `--api-dir name=path` is passed (repeatable), `build_site` copies each prebuilt directory into `<output>/api/<name>/` and registers its `index.html` in the site search index under section `"api"` without re-rendering its HTML.

## Markdown Rendering, Link Rewriting & Offline Search Index

`render_markdown_to_html` parses each Markdown document into HTML with GitHub-compatible heading anchor slugs (`slugify_heading`), an extracted **On This Page** table of contents (`toc-panel`), fenced code blocks, aligned GFM tables, ordered and unordered lists, inline formatting (`code`, bold, italic, strikethrough, links), and styled GitHub alert callouts (`[!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]`, `[!CAUTION]`).

Relative links are resolved by `rewrite_link_target`. Links targeting another included user documentation page are rewritten to relative `.html` paths (preserving `#fragment` anchors) so navigation works seamlessly over `file://`. Links targeting files outside the user portal—such as `crates/`, `scripts/`, or `docs/guidelines/`—are rewritten to version-pinned GitHub blob URLs (`https://github.com/Jehudme/solix-language/blob/v<version>/...`), where `<version>` comes from `--version` or `[workspace.package].version` in `Cargo.toml`.

Finally, `build_site` writes `assets/style.css`, `assets/app.js`, and `assets/search_index.js`—which defines `window.SOLIX_DOCS_INDEX` containing each page's title, relative path, section, headings, and plain-text excerpt (`extract_plain_excerpt`, up to 1,200 characters) so client-side search works without CORS-blocked `fetch()` calls on `file://`. A `manifest.json` summary (`version`, `page_count`, `copied_static`, `api_files_copied`) is emitted at the output root.

---

## References

### Uses / Redirects To
- [Publishing Index](README.md) — Parent category overview organizing all release and documentation publishing tools.
- [Wiki Generator Tool](../../toolchain/tools/wiki_generator.md) — Specifies how `solix wiki` materializes and opens the HTML portal generated by `build_docs_site.py`.
- [Doc Verification Gate](../verification/doc_verification.md) — Validates the source Markdown invariants before `build_docs_site.py` compiles the portal.

### Used By / Referenced From
- [Publishing Index](README.md) — Indexes `build_docs_site.py` as the offline HTML portal builder.
- [Production Release Workflow](../workflows/production_release.md) — Runs `build_docs_site.py` prior to compiling release toolchain binaries.
- [Toolchain Architecture](../../../architecture/toolchain.md) — Documents how `crates/solix-toolchain/assets/docs/` is embedded into the `solix` binary.
- [Tools Index](../../toolchain/tools/README.md) — Cross-references CI portal generation from the `solix wiki` tool specification.
- [CICD Architecture](../../../architecture/cicd.md) — Connects `build_docs_site.py` to documentation verification and release staging.
