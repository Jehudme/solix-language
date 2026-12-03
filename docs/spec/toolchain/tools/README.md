# Developer Tools Specifications Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/`](../../../../../crates/solix-toolchain/src/commands/), [`scripts/docs/build_docs_site.py`](../../../../../scripts/docs/build_docs_site.py) |
| **Last Verified** | `2026-12-03` |

## Summary
Specifies formatting, API documentation extraction, and offline HTML documentation bundling tools.

## Tools

| Tool | Purpose |
| :--- | :--- |
| [Formatter](formatter.md) | Canonical `.slx` formatting rules (`solix fmt` & LSP) |
| [Doc Generator](doc_generator.md) | `///` API docs generator (`solix doc`) |
| [Wiki Generator](wiki_generator.md) | Offline HTML bundle (`solix wiki`) |

---

## References

### Uses / Redirects To
- [Source Formatter Engine](formatter.md) — Formats Solix `.slx` source files deterministically (4-space indentation, brace spacing, `
- [API Documentation Extractor (`solix doc`)](doc_generator.md) — Parses project `.slx` files and `///` doc comments into browsable HTML or Markdown API ref
- [Offline HTML Portal Generator (`build_docs_site.py`)](wiki_generator.md) — Compiles `docs/README.md`, `docs/guide/`, `docs/architecture/` (including Language and Too
- [Language Architecture](../../../architecture/language.md) — Language docs highlighted in portal.
- [Docs Site CI Builder](../../cicd/publishing/docs_site_builder.md) — CI staging integration.

### Used By / Referenced From
- [Toolchain Index](../README.md) — Parent toolchain domain.
- [Fmt Command](../commands/fmt.md) — CLI wrapper.
- [Doc Command](../commands/doc.md) — CLI wrapper.
- [Wiki Command](../commands/wiki.md) — CLI wrapper.
