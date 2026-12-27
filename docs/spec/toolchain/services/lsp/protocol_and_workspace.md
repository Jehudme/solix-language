# LSP Protocol & Workspace Resolution

| Field | Value |
| :--- | :--- |
| **Tier** | Consolidated Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/src/server.rs`](../../../../../crates/solix-lsp/src/server.rs), [`crates/solix-lsp/src/lib.rs`](../../../../../crates/solix-lsp/src/lib.rs), [`crates/solix-lsp/src/workspace.rs`](../../../../../crates/solix-lsp/src/workspace.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

Consolidated behavioral specification covering: protocol, workspace.

## LSP Server Protocol & Lifecycle (`server.rs`)

The `SolixLanguageServer` backend implements the Language Server Protocol 3.17 `LanguageServer` trait via `tower-lsp`, acting as the asynchronous JSON-RPC dispatcher between editor clients and the compiler-backed `WorkspaceManager`. Designed with `#![forbid(unsafe_code)]`, the server exposes two entrypoints in [`lib.rs`](../../../../../crates/solix-lsp/src/lib.rs): `run_stdio_server`, which binds `tokio::io::stdin()` and `tokio::io::stdout()` for production CLI execution under [`solix lsp`](../../commands/lsp.md), and `build_lsp_service`, which constructs an in-memory `(LspService<SolixLanguageServer>, ClientSocket)` pair for zero-process integration testing.

During session startup, `initialize` negotiates the full `ServerCapabilities` matrix—registering full-document text synchronization, completion and signature-help trigger characters, on-type formatting triggers, semantic token legends, and all navigation, hierarchy, and refactoring providers. Once initialized, document mutations (`didOpen`, `didChange`, `didSave`, `didClose`) manage an in-memory overlay and a per-URI debounce map (`debounce_tasks`) so rapid keystrokes update live text immediately without blocking the async runtime, while heavy compilation runs on Tokio's blocking thread pool and pushes results via `textDocument/publishDiagnostics`.

> [!NOTE]
> Although `initialize` negotiates `TextDocumentSyncKind::FULL`, `didChange` decouples buffer updates from compilation: `WorkspaceManager::update_document` records the latest text synchronously so `get_live_snapshot` serves fresh tokens to `completion`, `hover`, `signatureHelp`, `inlayHint`, and `semanticTokens` immediately, while full diagnostic recompilation is debounced by `250ms`. See [Workspace & Manifest Resolution](protocol_and_workspace.md) for how live overlays interact with cached semantic snapshots.

#### Session Initialization & Negotiated Capabilities

When a client sends `initialize`, `SolixLanguageServer::initialize` inspects `params.root_uri` (falling back to the first entry in `params.workspace_folders` when `root_uri` is omitted). If present and convertible to a local filesystem path via `to_file_path()`, it stores the path in `WorkspaceManager::set_workspace_root`, establishing the fallback directory for `manifest.yaml` discovery and `res://` asset link resolution. The server then returns `InitializeResult` with `server_info` identifying `"solix-lsp"` and the crate's `CARGO_PKG_VERSION`, alongside a comprehensive `ServerCapabilities` structure.

Text synchronization is negotiated as `TextDocumentSyncCapability::Kind(TextDocumentSyncKind::FULL)`, meaning clients transmit the complete document text on change notifications. Interactive intelligence capabilities advertise explicit trigger characters so editors invoke requests automatically at syntactic boundaries: `completionProvider` sets `resolveProvider: true` with trigger characters `[".", ":", "@", "<"]`, `signatureHelpProvider` sets trigger characters `["(", ",", "<"]`, and `documentOnTypeFormattingProvider` sets `firstTriggerCharacter: "}"` with `moreTriggerCharacter: [";", "\n"]`.

Semantic highlighting is registered via `SemanticTokensRegistrationOptions` scoped to `DocumentFilter { language: Some("solix"), scheme: Some("file"), pattern: None }`, advertising both `full: true` and `range: true` along with the legend returned by `semantic_tokens_legend()` (documented in [Semantic Syntax Highlighting](editing_and_highlighting.md)). Rename support advertises `prepareProvider: true` so clients validate renameable spans via `textDocument/prepareRename` before prompting for a new identifier. Following `initialize`, the `initialized` notification logs `"Solix Language Server v<version> ready"` at `MessageType::INFO`, and `shutdown` completes cleanly with `Ok(())`.

#### Document Lifecycle & Debounced Analysis

Document synchronization handlers balance immediate responsiveness against compiler CPU cost by separating overlay storage from `tokio::task::spawn_blocking` compilation passes:

1. **Opening (`textDocument/didOpen`)**: The server clones the `WorkspaceManager` handle and dispatches `workspace.did_open(uri, version, content)` on a blocking worker thread via `tokio::task::spawn_blocking`. Upon completion, it publishes the resulting `snapshot.diagnostics` with `Some(version)` via `client.publish_diagnostics`.
2. **Changing (`textDocument/didChange`)**: The handler extracts the final entry from `params.content_changes` and calls `workspace.update_document(&uri, version, change.text.clone())` immediately so concurrent completion or hover requests observe the newest buffer. It then acquires `debounce_tasks` (`Arc<tokio::sync::Mutex<HashMap<Url, JoinHandle<()>>>>`), aborts any existing pending task for that `uri`, and spawns a new Tokio task that sleeps for `250ms` before running `workspace.analyze_document_change` inside `spawn_blocking`, publishing diagnostics for `target_uri`, and re-analyzing/re-publishing diagnostics for dependent open documents.
3. **Saving (`textDocument/didSave`)**: Saving cancels and aborts any pending debounce task for `uri` immediately. If `params.text` is included, the server retrieves the current document version (defaulting to `1`) and runs `workspace.did_change` in `spawn_blocking`; otherwise, it runs `workspace.recompile_document` against the stored buffer, publishes diagnostics, and refreshes dependent open documents via `republish_open_dependents`.
4. **Closing & Watched Files (`textDocument/didClose`, `workspace/didChangeWatchedFiles`)**: Closing aborts any pending debounce task for `params.text_document.uri`, removes the live overlay via `workspace.did_close` (while preserving the compiled `AnalysisSnapshot` for cross-file navigation), and publishes an empty diagnostic list to clear editor squiggles. Watched file changes iterate over `params.changes`, invoke `workspace.recompile_document(&change.uri)`, and republish diagnostics for the changed URI and all dependent open documents.

> [!TIP]
> Because `didClose` removes only the in-memory `VersionedDocument` overlay while leaving the compiled `AnalysisSnapshot` in `WorkspaceManager`, cross-file Go-To Definition, Find References, and Workspace Symbol searches continue resolving symbols in closed project files that were previously analyzed.

#### JSON-RPC Request Dispatch & Snapshot Selection

All read-only LSP request handlers in `server.rs` retrieve an `AnalysisSnapshot` from `WorkspaceManager` and delegate to pure, stateless capability functions. Crucially, `server.rs` partitions requests into two snapshot-retrieval strategies depending on whether the feature requires instantaneous keystroke-accurate text or stable compiled AST/semantic bindings.

Latency-sensitive typing features—specifically `textDocument/completion`, `textDocument/hover`, `textDocument/signatureHelp`, `textDocument/inlayHint`, `textDocument/semanticTokens/full`, `textDocument/semanticTokens/range`, `textDocument/codeAction`, and `textDocument/onTypeFormatting`—call `workspace.get_live_snapshot(uri)`. As detailed in [Workspace & Manifest Resolution](protocol_and_workspace.md), `get_live_snapshot` overlays the newest unsaved `VersionedDocument` text and re-lexes tokens synchronously if the user is mid-debounce, ensuring that triggers like `.` or `::` see the exact characters just typed. `completionItem/resolve` resolves the originating snapshot via the item's `data.uri` metadata (falling back to `workspace.all_snapshots().into_iter().next()`) to attach extracted doc comments safely.

Structural and cross-file queries—including `textDocument/definition`, `textDocument/typeDefinition`, `textDocument/implementation`, `textDocument/references`, `textDocument/documentHighlight`, `textDocument/prepareCallHierarchy`, `textDocument/prepareTypeHierarchy`, `textDocument/codeLens`, `textDocument/documentSymbol`, `textDocument/foldingRange`, `textDocument/selectionRange`, `textDocument/documentLink`, `textDocument/prepareRename`, `textDocument/rename`, `textDocument/formatting`, and `textDocument/rangeFormatting`—call `workspace.get_snapshot(uri)` to operate on the latest compiled `AnalysisSnapshot`.

Three handlers perform additional protocol adaptation in `server.rs` before returning results:
- **`workspace/symbol`**: Calls `workspace_symbols(&self.workspace, &params.query)` and flattens `WorkspaceSymbolResponse::Nested` entries into `Vec<SymbolInformation>` for broad client compatibility, converting `OneOf::Right(WorkspaceLocation)` into a default-range `Location` when needed.
- **`textDocument/rename`**: Calls `rename_symbol_checked` and maps any validation error string into `tower_lsp::jsonrpc::Error::invalid_params` so invalid identifier renames return a standard JSON-RPC `-32602` error instead of silently failing.
- **`textDocument/onTypeFormatting`**: When the trigger character `params.ch` is `"\n"` and `cursor_position.line > 0`, it targets `cursor_position.line - 1` (otherwise `cursor_position.line`) and delegates a single-line `Range` to `format_range(&snapshot, line_range)`.

---

---

## Workspace & Manifest Resolution (`workspace.rs`)

`WorkspaceManager` is the central state store and incremental compilation coordinator for `solix-lsp`. It manages live in-memory `VersionedDocument` overlays, discovers enclosing `manifest.yaml` project configurations, resolves and caches package dependencies via `ModuleSolver`, and drives a four-stage resilient compilation pipeline that produces an `AnalysisSnapshot` per source URI.

Because interactive editing frequently introduces temporary syntax errors (such as an unclosed brace or a trailing `.` after an identifier), `WorkspaceManager` never discards semantic knowledge on the first parse failure. Instead, `AnalysisSnapshot` pairs the latest `tokens` and resilient `ast` with `last_good_semantic: Option<Arc<BoundSemanticSnapshot>>`, preserving symbol tables, class layouts, expression types, and resolved symbol references from the most recent valid—or sufficiently complete—semantic bind.

> [!IMPORTANT]
> `WorkspaceManager` constructs `CompilationOptions` with `profile: BuildProfile::Debug` and `implicit_link_dependency_binaries: false`. Disabling implicit dependency binary linking ensures that undeclared `import` statements produce the same semantic binding errors in the editor as during [`solix build`](../../commands/build.md). See [Compilation Pipeline](../../../compilation/pipeline/README.md) for full pipeline semantics.

#### Document Overlays, Live Snapshots & Resilient Semantic Caching

`WorkspaceManager` maintains two concurrent `DashMap<Url, ...>` tables: `documents` storing `VersionedDocument { uri, version, content }` for open editor buffers, and `snapshots` storing `AnalysisSnapshot` for every analyzed file. When a user edits a file, `did_change` updates `documents` immediately while debouncing full recompilation by `250ms` (see [LSP Server Protocol & Lifecycle](protocol_and_workspace.md)).

To bridge the gap between immediate keystrokes and debounced compilation, `get_live_snapshot(uri)` inspects both maps. If an open `VersionedDocument` exists whose `content` differs from the cached `AnalysisSnapshot::source_text`, `get_live_snapshot` clones the snapshot, overwrites `version` and `source_text` with the live buffer, and calls `tokenize_source(snapshot.source_id, &document.content)` synchronously to refresh `tokens`—all while keeping `ast` and `last_good_semantic` intact. If a `VersionedDocument` exists with no prior snapshot, it triggers `analyze_document_change` synchronously.

During `analyze_document`, `WorkspaceManager` applies a symbol-count guard before replacing `last_good_semantic`. If `target_parse_errors` is non-empty and a `previous_semantic` snapshot exists, the manager counts symbols belonging to `target_source_id` in the new `SymbolTable` versus the previous one. When `user_symbols_count < prev_user_symbols_count`, indicating that a syntax error truncated declaration binding, the new partial bind is discarded (`None`) and `previous_semantic` is retained. This invariant keeps hover, completion, and signature help functional even when a file is mid-edit.

`AnalysisSnapshot` also provides three core query helpers used across `solix-lsp` capabilities:
- **`symbol_at_offset(offset)`**: Resolves a byte offset by checking (1) the smallest-length matching span in `resolved_symbols`, (2) local variable and parameter `decl_span` entries in `symbol_table.local_symbols` for `source_id`, and (3) the smallest-length declared symbol span in `symbol_table.symbols` for `source_id`.
- **`type_at_offset(offset)`**: Finds the smallest-length span in `node_types` covering `offset`, falling back to `symbol_at_offset(offset)` and returning `symbol.symbol_type`.
- **`extract_doc_comment_for_span(span)`**: Scans backward from `span.start` through preceding non-empty lines to collect contiguous `///` line comments or a `/* ... */` / `/** ... */` block comment, stripping comment delimiters and leading `*` prefixes.

#### Project Discovery, Dependency Caching & Package Namespace Indexing

When analyzing a file, `find_project_manifest` walks upward from the target file's parent directory (or falls back to `workspace_root`) looking for `manifest.yaml` via `solix_common::project::find_manifest_path`. When a manifest is found, `discover_project_sources` recursively collects all `.slx` files under `<project_root>/src/` and `<project_root>/tests/`, normalizing Windows verbatim path prefixes. For each discovered file, `analyze_document` prefers the live in-memory `VersionedDocument` buffer if open, falling back to `std::fs::read_to_string` on disk. If no manifest is found, analysis runs in single-file mode with only the target document.

Manifest configuration (`configuration.name`, `target_kind`, and `resolved_dependencies()`) is loaded preferentially from the `"debug"` profile, falling back to `"release"` or top-level dependencies. To avoid repeated disk I/O and archive parsing on every keystroke, `WorkspaceManager` maintains `cached_dependencies: DashMap<(String, String, String, String), BinaryProgram>` keyed by `(package_name, profile, version, sha256)`. Before invoking `run_dependency_resolution`, `analyze_document` pre-populates `CompilationOptions::dependency_binaries` from any cached entry matching name, optional profile, optional SHA-256, and `PackageVersion::is_compatible_with`; newly resolved dependencies are inserted back into `cached_dependencies`.

For `import` path and `::` namespace completion, `resolve_package_index(target_package_name)` builds and caches a `PackageNamespaceIndex` (`namespaces: BTreeSet<String>` and `symbols_by_namespace: HashMap<String, Vec<(String, CompletionItemKind, String)>>`). Cache entries are keyed by `PackageExportCacheKey { package_name, profile, version, archive_mtime_secs }`, checking the modification timestamp of `<store_dir>/<pkg>-<profile>@<version>/<pkg>.slxarc` so updated local builds invalidate the index automatically. The index ingests public classes, interfaces, functions (excluding constructors, destructors, and operators), enums, `static`/`const` fields, and generic templates from `BinaryProgram::export_manifest` (with `api_header` fallback parsing for namespace paths), and merges public declarations from active workspace `AnalysisSnapshot` ASTs.

> [!NOTE]
> When `WorkspaceManager::new(workspace_root, None)` is called without an explicit `ModuleSolver`, it automatically initializes `ClientModuleSolver::with_store_dir(resolve_package_store_dir(None))` so standard library and installed store packages resolve out of the box. See [Package Store](../../store/package_store.md) for store directory conventions.

#### Four-Stage Resilient Analysis Pipeline

Each call to `analyze_document` constructs a `CompilationContext` and executes four sequential stages, collecting `Diagnostic` entries only for `target_source_id` (plus unattributed dependency errors):

1. **Dependency Resolution & Lexing**: `run_dependency_resolution(&mut context)` ingests manifest dependencies into `context.options.dependency_binaries`. Every source in `context.sources` is then tokenized via `tokenize_source(source_id, source_text)`, translating `LexingError` items on `target_source_id` via `lexing_error_to_diagnostic`.
2. **Resilient Parsing & `extern import` Auto-Resolution**: Each source is parsed via `solix_compilation::phases::parser::parse_source_resilient`, which always produces a partial `ProgramAst` alongside `ParsingError`s. Parse errors within `target_source_text.len()` are translated via `parsing_error_to_diagnostic`. Next, the manager iterates over all parsed ASTs (including newly loaded headers) and calls `resolve_extern_import` for any `extern import` whose root package segment is not yet in `context.loaded_api_packages`.
3. **Semantic Binding**: `bind_context(&mut context)` runs the semantic binder across all sources and loaded API headers. Any `binding_errors` matching `target_source_id` are translated via `binding_error_to_diagnostic`, and `context.binding_artifacts` is evaluated against the symbol-count retention guard to produce `last_good_semantic`.
4. **Dead Code & Unused Symbol Passes**: Using `target_ast` and `last_good_semantic`, the manager runs `collect_dead_code_diagnostics` (`W0001`) and `collect_unused_symbols_diagnostics` (`W0002`), appending any warnings or hints before storing the final `AnalysisSnapshot` in `self.snapshots`.

---

---

## References

### Uses / Redirects To
- [LSP Index](README.md) — Parent category index listing all `solix-lsp` capability specifications.
- [Workspace & Manifest Resolution](protocol_and_workspace.md) — Defines `WorkspaceManager`, `get_live_snapshot`, `get_snapshot`, and the compilation pipeline invoked during document lifecycle events.
- [Diagnostic Mapping & Doc Anchors](diagnostics_and_actions.md) — Defines the `Diagnostic` structures (including `compilation_warning_to_lsp` for `W01xx`–`W04xx`) published by `did_open`, `did_change`, `did_save`, and `did_change_watched_files`.
- [Semantic Syntax Highlighting](editing_and_highlighting.md) — Provides `semantic_tokens_legend()` registered during `initialize` and handles `semanticTokens/full` and `semanticTokens/range`.
- [LSP Index](README.md) — Parent category index for all `solix-lsp` specifications.
- [LSP Server Protocol & Lifecycle](protocol_and_workspace.md) — Calls `did_open`, `update_document`, `analyze_document_change`, `did_change`, `did_close`, `recompile_document`, `get_snapshot`, and `get_live_snapshot`.
- [Diagnostic Mapping & Doc Anchors](diagnostics_and_actions.md) — Provides `lexing_error_to_diagnostic`, `parsing_error_to_diagnostic`, `binding_error_to_diagnostic`, `compilation_diagnostic_to_lsp`, `collect_dead_code_diagnostics`, and `collect_unused_symbols_diagnostics`.
- [Manifest Schema](../../../compilation/project_config/manifest_schema.md) — Defines the `manifest.yaml` structure parsed by `ProjectManifest::from_file`.
- [Compilation Pipeline](../../../compilation/pipeline/README.md) — Specifies the lexing, resilient parsing, dependency resolution, and binder phases orchestrated by `analyze_document`.
- [Package Store](../../store/package_store.md) — Defines `~/.solix/packages/` and `.slxarc` paths inspected by `resolve_package_index`.

### Used By / Referenced From
- [Toolchain Services Index](../README.md) — Navigates consolidated LSP and DAP specifications.
