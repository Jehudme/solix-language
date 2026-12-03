# Offline HTML Portal Generator (`build_docs_site.py`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/docs/build_docs_site.py`](../../../../scripts/docs/build_docs_site.py), [`crates/solix-toolchain/src/commands/wiki.rs`](../../../../crates/solix-toolchain/src/commands/wiki.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The Offline HTML Portal Generator (`scripts/docs/build_docs_site.py`) compiles Solix's user-facing Markdown documentation into a self-contained, zero-server static HTML portal staged into `crates/solix-toolchain/assets/docs/`. Because the generated HTML pages, stylesheet (`assets/style.css`), navigation script (`assets/app.js`), and client-side search payload (`assets/search_index.js`) are embedded into the `solix` binary at build time, developers can browse version-matched documentation offline via [`solix wiki`](../commands/wiki.md) without a local HTTP server or internet connection.

To keep repository governance separate from end-user documentation, `collect_user_doc_sources` reads `docs/README.md` as the `"home"` landing page and recursively collects `.md` files exclusively from `USER_DOC_DIRS = ("guide", "architecture", "spec")`. Any path containing `guidelines` or `internals` is skipped, ensuring `docs/guidelines/` never leaks into the shipped portal (and there is no `docs/wiki/` source directory).

> [!NOTE]
> CLI flags for viewing or exporting the portal (`[TOPIC]`, `--search`, `--no-open`, `--output`, `--path`) are specified in [`solix wiki`](../commands/wiki.md). Compile-time packing into `EMBEDDED_WIKI_DOCS_PACK` and runtime extraction into `$SOLIX_HOME/cache/` are detailed in [Embedded Assets](../cli/embedded_assets.md).

Relative `.md` links between user-facing pages are rewritten into relative `.html` links (mapping `README.md` to `index.html`), while links pointing outside the portal—such as Rust source files or `docs/guidelines/`—are rewritten to versioned GitHub `blob/v<version>/...` URLs so every link remains valid when opened from a local `file://` URI.

## Source Collection, Exclusions & Staging Layout

When `build_site` executes, it cleans and recreates the target output directory (defaulting to `crates/solix-toolchain/assets/docs`, configurable via `--output`), creates `assets/`, and reads the workspace version from `[workspace.package].version` in `Cargo.toml` unless overridden by `--version`. Markdown discovery (`collect_user_doc_sources`) includes `docs/README.md` (`section = "home"`) plus every `.md` file under `docs/guide/`, `docs/architecture/`, and `docs/spec/` whose relative path segments do not intersect `{"internals", "guidelines"}`. Non-Markdown static assets (such as images) under those three `USER_DOC_DIRS` are copied verbatim to matching relative paths in the output directory.

Output paths are computed by `markdown_rel_to_html_rel`, which maps `README.md` (case-insensitively) to `index.html` and every other `*.md` file to `*.html`. Repeatable `--api-dir name=path` arguments allow `build_site` to copy prebuilt HTML API documentation (such as output from [API Documentation Extractor](doc_generator.md)) into `api/<name>/`, preserving those HTML files untouched while registering `api/<name>/index.html` in the portal search index. After rendering all Markdown pages, `build_site` writes `manifest.json` recording `version`, `page_count`, `copied_static`, and `api_files_copied`.

## Markdown Rendering & Link Rewriting Pipeline

The custom zero-dependency Markdown renderer (`render_markdown_to_html` and `render_inline_markdown`) converts each source file into semantic HTML without requiring third-party Python packages. It extracts the primary `#` heading as the page title and collects level-2 and level-3 headings (outside code fences) into a right-hand `On This Page` table of contents using GitHub-compatible `slugify_heading` anchors with duplicate-slug suffixing. Fenced code blocks render inside `.code-card` containers with a `Copy` button, while `mermaid` fences emit `<pre class="mermaid">` blocks. Pipe tables preserve column alignments (`left`, `center`, `right`), and blockquotes beginning with `[!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]`, or `[!CAUTION]` render as styled `.callout` banners.

Link resolution (`rewrite_link_target`) handles anchors (`#...`), external URLs, and relative paths uniformly. If a relative target resolves to a file present in `user_page_map`, it is converted to a relative `.html` path from the current page's directory (preserving any `#fragment`). If the resolved target lies outside `user_page_map` but inside the repository root (such as `crates/...` or `docs/guidelines/...`), it is rewritten to `https://github.com/Jehudme/solix-language/blob/v<version>/<repo_rel_path><anchor>` with `target="_blank" rel="noopener noreferrer"`.

## Offline Client-Side Search & `solix wiki` Runtime Integration

Because modern browsers block `fetch()` requests against local `file://` JSON files under CORS restrictions, `build_site` serializes the search index into `assets/search_index.js` as a global JavaScript assignment (`window.SOLIX_DOCS_INDEX = [...]`). Each entry contains `title`, `path`, `section`, `sectionLabel`, `headings`, and `excerpt` (a markup-stripped 1,200-character plain-text summary produced by `extract_plain_excerpt`).

At view time, `assets/app.js` renders the collapsible left navigation tree from `window.SOLIX_DOCS_INDEX` (organizing `guide`, `architecture`, `spec`, and `api` groups), binds the `/` shortcut to focus the search input, and reads `?q=` or `?topic=` URL query parameters on page load to display ranked search results immediately (weighting title matches +12, path +6, headings +5, and excerpt +2). On the Rust side, `execute_wiki` in `crates/solix-toolchain/src/commands/wiki.rs` resolves the materialized portal via `resolve_wiki_docs_dir` (or exports a copy via `export_wiki_docs_to_dir` when `--output` is passed), converts the canonical `index.html` path into a percent-encoded `file://` URI (`path_to_file_uri`), appends `?q=<encoded_query>` when a search topic is supplied, and opens the target in the system browser unless `--no-open` or `--path` is specified.

> [!IMPORTANT]
> Any time user documentation under `docs/README.md`, `docs/guide/`, `docs/architecture/`, or `docs/spec/` changes before a release build, `build_docs_site.py` must be re-run (see [Docs Site CI Builder](../../cicd/publishing/docs_site_builder.md)) so the embedded `solix wiki` bundle stays synchronized.

---

## References

### Uses / Redirects To
- [Tools Index](README.md) — Parent Developer Tools specification group indexing the Offline HTML Portal Generator.
- [`solix wiki`](../commands/wiki.md) — Documents CLI flags, export behavior, and browser launch options for `execute_wiki`.
- [Embedded Assets](../cli/embedded_assets.md) — Specifies how `crates/solix-toolchain/assets/docs/` is packed at compile time and materialized into `$SOLIX_HOME/cache/`.
- [API Documentation Extractor](doc_generator.md) — Produces HTML API references that can be integrated into the portal via `--api-dir`.
- [Docs Site CI Builder](../../cicd/publishing/docs_site_builder.md) — Documents CI automation that invokes `build_docs_site.py` during release staging.

### Used By / Referenced From
- [Tools Index](README.md) — Indexes the Offline HTML Portal Generator as the `build_docs_site.py` and `solix wiki` engine specification.
- [`solix wiki`](../commands/wiki.md) — Delegates static HTML generation, `docs/guidelines/` exclusion, and `search_index.js` format details to this page.
- [Embedded Assets](../cli/embedded_assets.md) — References this specification for how the embedded wiki HTML portal is constructed prior to packing.
