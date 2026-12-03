# API Documentation Extractor (`solix doc`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/doc.rs`](../../../../crates/solix-toolchain/src/commands/doc.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The API Documentation Extractor (`crates/solix-toolchain/src/commands/doc.rs`, `#![forbid(unsafe_code)]`) parses Solix `.slx` source files and extracts `///` triple-slash and `/* ... */` block doc comments into browsable static HTML or Markdown API reference pages. By operating directly on the compiler's lexer and resilient parser rather than running a full semantic bind or bytecode emission, it can document incomplete projects or platform-specific libraries even when downstream native targets are unavailable.

When `execute_doc` runs, it inspects the target workspace for a project manifest to resolve metadata (`name`, `version`, `description`) and profile-configured source roots, falling back to `src/` or the workspace root when no manifest exists. It then feeds every discovered `.slx` file through `lex_context` and `parse_context_resilient`, walks the resulting `ProgramAst` declarations (`Class`, `Interface`, `Enum`, and top-level `Method`), parses structured `@param`, `@return`, `@throws`, and `@deprecated` tags, and renders the output into `--output`.

> [!NOTE]
> CLI flags (`[PATH]`, `-o`/`--output`, `-f`/`--format`, `--open`, `-p`/`--profile`) and usage examples are specified in [`solix doc`](../commands/doc.md). For how `manifest.yaml` defines profile `sources` directories, see [Build Profiles](../../compilation/project_config/profiles.md).

Generated HTML directories can also be embedded directly into the offline documentation portal by passing `--api-dir <name>=<path>` to the [Offline HTML Portal Generator](wiki_generator.md), integrating library API references alongside language and toolchain guides.

## Manifest Resolution & Resilient AST Extraction

Source discovery begins by canonicalizing `args.path` and probing for a manifest via `solix_common::project::find_manifest_path`. When a manifest is present, `ProjectManifest::from_file` loads the project's `name`, `version`, and `description` (defaulting description to `"Solix Application"`), returning error `[E0303]` if parsing fails. It then resolves the profile specified by `--profile`—defaulting to `"release"`, and falling back to `"default"` if `"release"` is absent—to obtain the profile's `sources` directory list. When no manifest is found, `execute_doc` checks `<workspace>/src` first and falls back to `<workspace>` directly.

During recursive traversal, `collect_solix_sources` gathers all `.slx` files while skipping hidden directories starting with `.` as well as `target` and `build`. If zero `.slx` files are found, `execute_doc` bails with `[E0303]`. Otherwise, each file is loaded into `CompilationOptions`, lexed via `lex_context` ([Lexer](../../compilation/pipeline/lexer.md)), and parsed via `parse_context_resilient` ([Parser](../../compilation/pipeline/parser.md)). Because resilient parsing recovers from local syntax errors, valid declarations in a file are still documented even if neighboring declarations fail to parse.

For each parsed `ProgramAst`, `extract_declaration_doc` resolves the `package` path segments joined by `.` (defaulting to `"global"` when omitted) and builds `DocumentedType` records for classes (including `super_class`, `interfaces`, and `ClassMember::{Method, Constructor, Field, Operator}`), interfaces (methods with `public` visibility), enums (variants with optional preceding doc comments), and top-level functions.

## Doc Comment Extraction & Tag Parsing

For any AST declaration or member `Span`, `extract_preceding_doc_comment` inspects the source slice immediately preceding `span.start`. After stepping past the declaration line itself if needed and skipping trailing blank lines, it collects either a contiguous block of `///` line comments (stripping the `///` prefix and trimming whitespace) or a single preceding `/* ... */` block comment (stripping `/*`, `*/`, and leading `*` characters on each line).

`parse_doc_comment_text` converts the extracted raw text into a `ParsedDocComment` containing a `summary` (the first non-tag description line), a multi-line `description`, and a vector of `DocTag` entries. Lines beginning with `@param <name> <description>`, `@return <description>`, `@throws <exception_type> <description>`, or `@deprecated <reason>` are parsed into `DocTag::{Param, Return, Throws, Deprecated}` variants, while all remaining lines form the narrative description body.

## HTML & Markdown Rendering Contracts

Before writing output, `execute_doc` creates the target directory (`--output`, defaulting to `docs/api`), failing with `[E0302]` if directory creation or any subsequent file write fails. Output branching is controlled by `--format` (case-insensitive `"markdown"` or `"md"` selects Markdown; any other value selects HTML).

In HTML mode, `generate_html_docs` writes `style.css`, `index.html`, and one `<package_with_underscores>_<sanitized_name>.html` file per `DocumentedType`. Types are grouped by package in a sticky left sidebar with single-letter kind badges (`c` for class, `i` for interface, `e` for enum, `f` for function), while `index.html` renders a project overview table and each type page renders `.member-card` blocks, enum variant tables, and tag lists. All dynamic strings—including generic signatures such as `Container<ItemType>` or `Map<string, int32>`—pass through `escape_html` (`<`, `>`, `&`, `"`, `'`), and filenames pass through `sanitize_filename` (replacing `< > : " / \ | ? *` with `_`) so generic type names never produce broken HTML tags or invalid paths.

In Markdown mode, `generate_markdown_docs` groups types in a `BTreeMap` by package name and writes `README.md` alongside `<package_with_underscores>_<TypeName>.md` pages. Each type page includes package, inheritance (`Extends` / `Implements`), `## Overview`, `## Variants` (for enums), and `## Members`, translating `@param` into bulleted parameter lists, `@return` into `**Returns:**`, `@throws` into `**Throws \`<type>\`:**`, and `@deprecated` into a GitHub `> [!WARNING]` callout.

> [!TIP]
> Passing `--open` with HTML output launches the generated `index.html` using `xdg-open` (Linux), `open` (macOS), or `cmd /C start` (Windows). When `--format markdown` is active, `--open` is ignored.

---

## References

### Uses / Redirects To
- [Tools Index](README.md) — Parent Developer Tools specification group indexing the API Documentation Extractor.
- [`solix doc`](../commands/doc.md) — Documents CLI invocation syntax, flags, and usage examples for `execute_doc`.
- [Lexer](../../compilation/pipeline/lexer.md) — Specifies `lex_context`, which tokenizes `.slx` source files prior to resilient parsing.
- [Parser](../../compilation/pipeline/parser.md) — Specifies `parse_context_resilient`, which constructs `ProgramAst` declarations even when syntax errors exist.
- [Build Profiles](../../compilation/project_config/profiles.md) — Explains how `manifest.yaml` profiles configure the `sources` directories scanned by `solix doc`.
- [Offline HTML Portal Generator](wiki_generator.md) — Documents how `--api-dir` integrates `solix doc` HTML output into the offline wiki portal.

### Used By / Referenced From
- [Tools Index](README.md) — Indexes the API Documentation Extractor as the `solix doc` engine specification.
- [`solix doc`](../commands/doc.md) — Delegates AST doc-comment extraction, tag parsing, and HTML/Markdown rendering details to this page.
