# Workspace & Manifest Resolution (`workspace.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/src/workspace.rs`](../../../../../crates/solix-lsp/src/workspace.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`WorkspaceManager` is the central state store and incremental compilation coordinator for `solix-lsp`. It manages live in-memory `VersionedDocument` overlays, discovers enclosing `manifest.yaml` project configurations, resolves and caches package dependencies via `ModuleSolver`, and drives a four-stage resilient compilation pipeline that produces an `AnalysisSnapshot` per source URI.

Because interactive editing frequently introduces temporary syntax errors (such as an unclosed brace or a trailing `.` after an identifier), `WorkspaceManager` never discards semantic knowledge on the first parse failure. Instead, `AnalysisSnapshot` pairs the latest `tokens` and resilient `ast` with `last_good_semantic: Option<Arc<BoundSemanticSnapshot>>`, preserving symbol tables, class layouts, expression types, and resolved symbol references from the most recent valid—or sufficiently complete—semantic bind.

> [!IMPORTANT]
> `WorkspaceManager` constructs `CompilationOptions` with `profile: BuildProfile::Debug` and `implicit_link_dependency_binaries: false`. Disabling implicit dependency binary linking ensures that undeclared `import` statements produce the same semantic binding errors in the editor as during [`solix build`](../../commands/build.md). See [Compilation Pipeline](../../../compilation/pipeline/README.md) for full pipeline semantics.

## Document Overlays, Live Snapshots & Resilient Semantic Caching

`WorkspaceManager` maintains two concurrent `DashMap<Url, ...>` tables: `documents` storing `VersionedDocument { uri, version, content }` for open editor buffers, and `snapshots` storing `AnalysisSnapshot` for every analyzed file. When a user edits a file, `did_change` updates `documents` immediately while debouncing full recompilation by `250ms` (see [LSP Server Protocol & Lifecycle](protocol.md)).

To bridge the gap between immediate keystrokes and debounced compilation, `get_live_snapshot(uri)` inspects both maps. If an open `VersionedDocument` exists whose `content` differs from the cached `AnalysisSnapshot::source_text`, `get_live_snapshot` clones the snapshot, overwrites `version` and `source_text` with the live buffer, and calls `tokenize_source(snapshot.source_id, &document.content)` synchronously to refresh `tokens`—all while keeping `ast` and `last_good_semantic` intact. If a `VersionedDocument` exists with no prior snapshot, it triggers `analyze_document_change` synchronously.

During `analyze_document`, `WorkspaceManager` applies a symbol-count guard before replacing `last_good_semantic`. If `target_parse_errors` is non-empty and a `previous_semantic` snapshot exists, the manager counts symbols belonging to `target_source_id` in the new `SymbolTable` versus the previous one. When `user_symbols_count < prev_user_symbols_count`, indicating that a syntax error truncated declaration binding, the new partial bind is discarded (`None`) and `previous_semantic` is retained. This invariant keeps hover, completion, and signature help functional even when a file is mid-edit.

`AnalysisSnapshot` also provides three core query helpers used across `solix-lsp` capabilities:
- **`symbol_at_offset(offset)`**: Resolves a byte offset by checking (1) the smallest-length matching span in `resolved_symbols`, (2) local variable and parameter `decl_span` entries in `symbol_table.local_symbols` for `source_id`, and (3) the smallest-length declared symbol span in `symbol_table.symbols` for `source_id`.
- **`type_at_offset(offset)`**: Finds the smallest-length span in `node_types` covering `offset`, falling back to `symbol_at_offset(offset)` and returning `symbol.symbol_type`.
- **`extract_doc_comment_for_span(span)`**: Scans backward from `span.start` through preceding non-empty lines to collect contiguous `///` line comments or a `/* ... */` / `/** ... */` block comment, stripping comment delimiters and leading `*` prefixes.

## Project Discovery, Dependency Caching & Package Namespace Indexing

When analyzing a file, `find_project_manifest` walks upward from the target file's parent directory (or falls back to `workspace_root`) looking for `manifest.yaml` via `solix_common::project::find_manifest_path`. When a manifest is found, `discover_project_sources` recursively collects all `.slx` files under `<project_root>/src/` and `<project_root>/tests/`, normalizing Windows verbatim path prefixes. For each discovered file, `analyze_document` prefers the live in-memory `VersionedDocument` buffer if open, falling back to `std::fs::read_to_string` on disk. If no manifest is found, analysis runs in single-file mode with only the target document.

Manifest configuration (`configuration.name`, `target_kind`, and `resolved_dependencies()`) is loaded preferentially from the `"debug"` profile, falling back to `"release"` or top-level dependencies. To avoid repeated disk I/O and archive parsing on every keystroke, `WorkspaceManager` maintains `cached_dependencies: DashMap<(String, String, String, String), BinaryProgram>` keyed by `(package_name, profile, version, sha256)`. Before invoking `run_dependency_resolution`, `analyze_document` pre-populates `CompilationOptions::dependency_binaries` from any cached entry matching name, optional profile, optional SHA-256, and `PackageVersion::is_compatible_with`; newly resolved dependencies are inserted back into `cached_dependencies`.

For `import` path and `::` namespace completion, `resolve_package_index(target_package_name)` builds and caches a `PackageNamespaceIndex` (`namespaces: BTreeSet<String>` and `symbols_by_namespace: HashMap<String, Vec<(String, CompletionItemKind, String)>>`). Cache entries are keyed by `PackageExportCacheKey { package_name, profile, version, archive_mtime_secs }`, checking the modification timestamp of `<store_dir>/<pkg>-<profile>@<version>/<pkg>.slxarc` so updated local builds invalidate the index automatically. The index ingests public classes, interfaces, functions (excluding constructors, destructors, and operators), enums, `static`/`const` fields, and generic templates from `BinaryProgram::export_manifest` (with `api_header` fallback parsing for namespace paths), and merges public declarations from active workspace `AnalysisSnapshot` ASTs.

> [!NOTE]
> When `WorkspaceManager::new(workspace_root, None)` is called without an explicit `ModuleSolver`, it automatically initializes `ClientModuleSolver::with_store_dir(resolve_package_store_dir(None))` so standard library and installed store packages resolve out of the box. See [Package Store](../../store/package_store.md) for store directory conventions.

## Four-Stage Resilient Analysis Pipeline

Each call to `analyze_document` constructs a `CompilationContext` and executes four sequential stages, collecting `Diagnostic` entries only for `target_source_id` (plus unattributed dependency errors):

1. **Dependency Resolution & Lexing**: `run_dependency_resolution(&mut context)` ingests manifest dependencies into `context.options.dependency_binaries`. Every source in `context.sources` is then tokenized via `tokenize_source(source_id, source_text)`, translating `LexingError` items on `target_source_id` via `lexing_error_to_diagnostic`.
2. **Resilient Parsing & `extern import` Auto-Resolution**: Each source is parsed via `solix_compilation::phases::parser::parse_source_resilient`, which always produces a partial `ProgramAst` alongside `ParsingError`s. Parse errors within `target_source_text.len()` are translated via `parsing_error_to_diagnostic`. Next, the manager iterates over all parsed ASTs (including newly loaded headers) and calls `resolve_extern_import` for any `extern import` whose root package segment is not yet in `context.loaded_api_packages`.
3. **Semantic Binding**: `bind_context(&mut context)` runs the semantic binder across all sources and loaded API headers. Any `binding_errors` matching `target_source_id` are translated via `binding_error_to_diagnostic`, and `context.binding_artifacts` is evaluated against the symbol-count retention guard to produce `last_good_semantic`.
4. **Dead Code & Unused Symbol Passes**: Using `target_ast` and `last_good_semantic`, the manager runs `collect_dead_code_diagnostics` (`W0001`) and `collect_unused_symbols_diagnostics` (`W0002`), appending any warnings or hints before storing the final `AnalysisSnapshot` in `self.snapshots`.

---

## References

### Uses / Redirects To
- [LSP Index](README.md) — Parent category index for all `solix-lsp` specifications.
- [LSP Server Protocol & Lifecycle](protocol.md) — Calls `did_open`, `update_document`, `analyze_document_change`, `did_change`, `did_close`, `recompile_document`, `get_snapshot`, and `get_live_snapshot`.
- [Diagnostic Mapping & Doc Anchors](diagnostics.md) — Provides `lexing_error_to_diagnostic`, `parsing_error_to_diagnostic`, `binding_error_to_diagnostic`, `compilation_diagnostic_to_lsp`, `collect_dead_code_diagnostics`, and `collect_unused_symbols_diagnostics`.
- [Manifest Schema](../../../compilation/project_config/manifest_schema.md) — Defines the `manifest.yaml` structure parsed by `ProjectManifest::from_file`.
- [Compilation Pipeline](../../../compilation/pipeline/README.md) — Specifies the lexing, resilient parsing, dependency resolution, and binder phases orchestrated by `analyze_document`.
- [Package Store](../../store/package_store.md) — Defines `~/.solix/packages/` and `.slxarc` paths inspected by `resolve_package_index`.

### Used By / Referenced From
- [LSP Index](README.md) — Indexes `workspace.md` as the state and compilation backbone of `solix-lsp`.
- [LSP Server Protocol & Lifecycle](protocol.md) — Delegates all document state and snapshot queries to `WorkspaceManager`.
- [Context-Aware Auto-Completion](completion.md) — Consumes `get_live_snapshot`, `resolve_package_index`, `project_manifest_for_uri`, and `all_snapshots`.
- [Type & Documentation Hover](hover.md) — Consumes `symbol_at_offset`, `type_at_offset`, and `extract_doc_comment_for_span`.
- [Go-To Definition & References](navigation.md) — Searches `all_snapshots` and `workspace_root` for cross-file definitions, references, and asset links.
