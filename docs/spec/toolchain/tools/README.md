# Developer Tools Specifications Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/src/formatter.rs`](../../../../crates/solix-lsp/src/formatter.rs), [`crates/solix-toolchain/src/commands/fmt.rs`](../../../../crates/solix-toolchain/src/commands/fmt.rs), [`crates/solix-toolchain/src/commands/doc.rs`](../../../../crates/solix-toolchain/src/commands/doc.rs), [`crates/solix-toolchain/src/commands/wiki.rs`](../../../../crates/solix-toolchain/src/commands/wiki.rs), [`scripts/docs/build_docs_site.py`](../../../../scripts/docs/build_docs_site.py) |
| **Last Verified** | `2026-12-03` |

## Summary

The Developer Tools subsystem specifies the three standalone engines that power source formatting, API documentation extraction, and offline HTML portal generation across the Solix toolchain. Unlike build and execution commands that must run full semantic binding, bytecode emission, and virtual machine initialization, these engines operate directly on raw `.slx` source text, resilient parser ASTs, or repository Markdown documents so they remain fast, deterministic, and usable even on incomplete workspaces.

Each tool engine is decoupled from its command-line wrapper so multiple surfaces share a single canonical implementation. The [Source Formatter Engine](formatter.md) (`solix_lsp::formatter`) enforces 4-space indentation, comment preservation, and operator spacing identically for both [`solix fmt`](../commands/fmt.md) and the [LSP Formatting Integration](../services/lsp/editing_and_highlighting.md). Similarly, the [API Documentation Extractor](doc_generator.md) backs [`solix doc`](../commands/doc.md) by invoking the compiler's lexer and resilient parser to extract `///` and `/* ... */` doc comments into standalone HTML or Markdown references without requiring downstream linking.

> [!NOTE]
> For how these standalone tools integrate into the broader `#![forbid(unsafe_code)]` toolchain workspace, consult the [Toolchain Architecture](../../../architecture/toolchain.md). For how the compiled offline documentation portal is packed into the `solix` binary and materialized on disk at runtime, see [Embedded Assets](../cli/embedded_assets.md).

Documentation distribution is completed by the [Offline HTML Portal Generator](wiki_generator.md) (`scripts/docs/build_docs_site.py`), which compiles user-facing Markdown from `docs/README.md`, `docs/guide/`, `docs/architecture/`, and `docs/spec/` (excluding repository-internal `docs/guidelines/`) into a zero-server static HTML portal with client-side search (`assets/search_index.js`) served by [`solix wiki`](../commands/wiki.md).

## Developer Tools Catalog

| Tool Engine | Primary Consumers | Source Implementation | Specification |
| :--- | :--- | :--- | :--- |
| **Source Formatter Engine** | [`solix fmt`](../commands/fmt.md), LSP `textDocument/formatting` & `textDocument/rangeFormatting` | [`crates/solix-lsp/src/formatter.rs`](../../../../crates/solix-lsp/src/formatter.rs), [`crates/solix-toolchain/src/commands/fmt.rs`](../../../../crates/solix-toolchain/src/commands/fmt.rs) | [formatter.md](formatter.md) |
| **API Documentation Extractor** | [`solix doc`](../commands/doc.md), `--api-dir` portal integration | [`crates/solix-toolchain/src/commands/doc.rs`](../../../../crates/solix-toolchain/src/commands/doc.rs) | [doc_generator.md](doc_generator.md) |
| **Offline HTML Portal Generator** | [`solix wiki`](../commands/wiki.md), `build.rs` asset staging | [`scripts/docs/build_docs_site.py`](../../../../scripts/docs/build_docs_site.py), [`crates/solix-toolchain/src/commands/wiki.rs`](../../../../crates/solix-toolchain/src/commands/wiki.rs) | [wiki_generator.md](wiki_generator.md) |
| **Package Docs Portal & Bundler** | [`solix build`](../commands/build.md), [`solix wiki --pkg`](../commands/wiki.md) | [`crates/solix-toolchain/src/commands/build.rs`](../../../../crates/solix-toolchain/src/commands/build.rs), [`crates/solix-toolchain/src/commands/wiki_pkg.rs`](../../../../crates/solix-toolchain/src/commands/wiki_pkg.rs) | [package_docs.md](package_docs.md) |

---

## References

### Uses / Redirects To
- [Source Formatter Engine](formatter.md): Specifies the comment-preserving lexical scanner, 4-space indentation rules, operator spacing, and LSP/CLI formatting contracts.
- [API Documentation Extractor](doc_generator.md): Specifies manifest source discovery, resilient AST extraction, `///` and `/* ... */` tag parsing, and HTML/Markdown output generation.
- [Offline HTML Portal Generator](wiki_generator.md): Specifies static HTML rendering for `guide/`, `architecture/`, and `spec/`, offline `search_index.js` generation, and `file://` launch behavior.
- [Package Docs Bundling & Portal](package_docs.md): Specifies per-profile `docs` bundling, safe staging rules, and merged `solix wiki --pkg` portals.
- [Toolchain Architecture](../../../architecture/toolchain.md): Provides the domain-level overview of how formatting, documentation, and IDE services fit into the `solix` toolchain.
- [Docs Site CI Builder](../../cicd/publishing/docs_site_builder.md): Documents how CI workflows invoke `build_docs_site.py` when staging release binaries.

### Used By / Referenced From
- [Toolchain Index](../README.md): Parent toolchain specification index that routes readers to the Developer Tools subsystem.
- [`solix fmt`](../commands/fmt.md): CLI command specification that delegates source formatting to the Source Formatter Engine.
- [`solix doc`](../commands/doc.md): CLI command specification that delegates API extraction and rendering to the API Documentation Extractor.
- [`solix wiki`](../commands/wiki.md): CLI command specification that serves and exports the portal built by the Offline HTML Portal Generator.
- [LSP Formatting Integration](../services/lsp/editing_and_highlighting.md): Editor service specification that exposes the Source Formatter Engine over LSP.
