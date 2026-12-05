# LSP Server Protocol & Lifecycle (`server.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/src/server.rs`](../../../../../crates/solix-lsp/src/server.rs), [`crates/solix-lsp/src/lib.rs`](../../../../../crates/solix-lsp/src/lib.rs) |
| **Last Verified** | `2026-12-05` |

## Summary

The `SolixLanguageServer` backend implements the Language Server Protocol 3.17 `LanguageServer` trait via `tower-lsp`, acting as the asynchronous JSON-RPC dispatcher between editor clients and the compiler-backed `WorkspaceManager`. Designed with `#![forbid(unsafe_code)]`, the server exposes two entrypoints in [`lib.rs`](../../../../../crates/solix-lsp/src/lib.rs): `run_stdio_server`, which binds `tokio::io::stdin()` and `tokio::io::stdout()` for production CLI execution under [`solix lsp`](../../commands/lsp.md), and `build_lsp_service`, which constructs an in-memory `(LspService<SolixLanguageServer>, ClientSocket)` pair for zero-process integration testing.

During session startup, `initialize` negotiates the full `ServerCapabilities` matrix—registering full-document text synchronization, completion and signature-help trigger characters, on-type formatting triggers, semantic token legends, and all navigation, hierarchy, and refactoring providers. Once initialized, document mutations (`didOpen`, `didChange`, `didSave`, `didClose`) manage an in-memory overlay and a per-URI debounce map (`debounce_tasks`) so rapid keystrokes update live text immediately without blocking the async runtime, while heavy compilation runs on Tokio's blocking thread pool and pushes results via `textDocument/publishDiagnostics`.

> [!NOTE]
> Although `initialize` negotiates `TextDocumentSyncKind::FULL`, `didChange` decouples buffer updates from compilation: `WorkspaceManager::update_document` records the latest text synchronously so `get_live_snapshot` serves fresh tokens to `completion`, `hover`, `signatureHelp`, `inlayHint`, and `semanticTokens` immediately, while full diagnostic recompilation is debounced by `250ms`. See [Workspace & Manifest Resolution](workspace.md) for how live overlays interact with cached semantic snapshots.

## Session Initialization & Negotiated Capabilities

When a client sends `initialize`, `SolixLanguageServer::initialize` inspects `params.root_uri` (falling back to the first entry in `params.workspace_folders` when `root_uri` is omitted). If present and convertible to a local filesystem path via `to_file_path()`, it stores the path in `WorkspaceManager::set_workspace_root`, establishing the fallback directory for `manifest.yaml` discovery and `res://` asset link resolution. The server then returns `InitializeResult` with `server_info` identifying `"solix-lsp"` and the crate's `CARGO_PKG_VERSION`, alongside a comprehensive `ServerCapabilities` structure.

Text synchronization is negotiated as `TextDocumentSyncCapability::Kind(TextDocumentSyncKind::FULL)`, meaning clients transmit the complete document text on change notifications. Interactive intelligence capabilities advertise explicit trigger characters so editors invoke requests automatically at syntactic boundaries: `completionProvider` sets `resolveProvider: true` with trigger characters `[".", ":", "@", "<"]`, `signatureHelpProvider` sets trigger characters `["(", ",", "<"]`, and `documentOnTypeFormattingProvider` sets `firstTriggerCharacter: "}"` with `moreTriggerCharacter: [";", "\n"]`.

Semantic highlighting is registered via `SemanticTokensRegistrationOptions` scoped to `DocumentFilter { language: Some("solix"), scheme: Some("file"), pattern: None }`, advertising both `full: true` and `range: true` along with the legend returned by `semantic_tokens_legend()` (documented in [Semantic Syntax Highlighting](semantic_tokens.md)). Rename support advertises `prepareProvider: true` so clients validate renameable spans via `textDocument/prepareRename` before prompting for a new identifier. Following `initialize`, the `initialized` notification logs `"Solix Language Server v<version> ready"` at `MessageType::INFO`, and `shutdown` completes cleanly with `Ok(())`.

## Document Lifecycle & Debounced Analysis

Document synchronization handlers balance immediate responsiveness against compiler CPU cost by separating overlay storage from `tokio::task::spawn_blocking` compilation passes:

1. **Opening (`textDocument/didOpen`)**: The server clones the `WorkspaceManager` handle and dispatches `workspace.did_open(uri, version, content)` on a blocking worker thread via `tokio::task::spawn_blocking`. Upon completion, it publishes the resulting `snapshot.diagnostics` with `Some(version)` via `client.publish_diagnostics`.
2. **Changing (`textDocument/didChange`)**: The handler extracts the final entry from `params.content_changes` and calls `workspace.update_document(&uri, version, change.text.clone())` immediately so concurrent completion or hover requests observe the newest buffer. It then acquires `debounce_tasks` (`Arc<tokio::sync::Mutex<HashMap<Url, JoinHandle<()>>>>`), aborts any existing pending task for that `uri`, and spawns a new Tokio task that sleeps for `250ms` before running `workspace.analyze_document_change` inside `spawn_blocking`, publishing diagnostics for `target_uri`, and re-analyzing/re-publishing diagnostics for dependent open documents.
3. **Saving (`textDocument/didSave`)**: Saving cancels and aborts any pending debounce task for `uri` immediately. If `params.text` is included, the server retrieves the current document version (defaulting to `1`) and runs `workspace.did_change` in `spawn_blocking`; otherwise, it runs `workspace.recompile_document` against the stored buffer, publishes diagnostics, and refreshes dependent open documents via `republish_open_dependents`.
4. **Closing & Watched Files (`textDocument/didClose`, `workspace/didChangeWatchedFiles`)**: Closing aborts any pending debounce task for `params.text_document.uri`, removes the live overlay via `workspace.did_close` (while preserving the compiled `AnalysisSnapshot` for cross-file navigation), and publishes an empty diagnostic list to clear editor squiggles. Watched file changes iterate over `params.changes`, invoke `workspace.recompile_document(&change.uri)`, and republish diagnostics for the changed URI and all dependent open documents.

> [!TIP]
> Because `didClose` removes only the in-memory `VersionedDocument` overlay while leaving the compiled `AnalysisSnapshot` in `WorkspaceManager`, cross-file Go-To Definition, Find References, and Workspace Symbol searches continue resolving symbols in closed project files that were previously analyzed.

## JSON-RPC Request Dispatch & Snapshot Selection

All read-only LSP request handlers in `server.rs` retrieve an `AnalysisSnapshot` from `WorkspaceManager` and delegate to pure, stateless capability functions. Crucially, `server.rs` partitions requests into two snapshot-retrieval strategies depending on whether the feature requires instantaneous keystroke-accurate text or stable compiled AST/semantic bindings.

Latency-sensitive typing features—specifically `textDocument/completion`, `textDocument/hover`, `textDocument/signatureHelp`, `textDocument/inlayHint`, `textDocument/semanticTokens/full`, `textDocument/semanticTokens/range`, `textDocument/codeAction`, and `textDocument/onTypeFormatting`—call `workspace.get_live_snapshot(uri)`. As detailed in [Workspace & Manifest Resolution](workspace.md), `get_live_snapshot` overlays the newest unsaved `VersionedDocument` text and re-lexes tokens synchronously if the user is mid-debounce, ensuring that triggers like `.` or `::` see the exact characters just typed. `completionItem/resolve` resolves the originating snapshot via the item's `data.uri` metadata (falling back to `workspace.all_snapshots().into_iter().next()`) to attach extracted doc comments safely.

Structural and cross-file queries—including `textDocument/definition`, `textDocument/typeDefinition`, `textDocument/implementation`, `textDocument/references`, `textDocument/documentHighlight`, `textDocument/prepareCallHierarchy`, `textDocument/prepareTypeHierarchy`, `textDocument/codeLens`, `textDocument/documentSymbol`, `textDocument/foldingRange`, `textDocument/selectionRange`, `textDocument/documentLink`, `textDocument/prepareRename`, `textDocument/rename`, `textDocument/formatting`, and `textDocument/rangeFormatting`—call `workspace.get_snapshot(uri)` to operate on the latest compiled `AnalysisSnapshot`.

Three handlers perform additional protocol adaptation in `server.rs` before returning results:
- **`workspace/symbol`**: Calls `workspace_symbols(&self.workspace, &params.query)` and flattens `WorkspaceSymbolResponse::Nested` entries into `Vec<SymbolInformation>` for broad client compatibility, converting `OneOf::Right(WorkspaceLocation)` into a default-range `Location` when needed.
- **`textDocument/rename`**: Calls `rename_symbol_checked` and maps any validation error string into `tower_lsp::jsonrpc::Error::invalid_params` so invalid identifier renames return a standard JSON-RPC `-32602` error instead of silently failing.
- **`textDocument/onTypeFormatting`**: When the trigger character `params.ch` is `"\n"` and `cursor_position.line > 0`, it targets `cursor_position.line - 1` (otherwise `cursor_position.line`) and delegates a single-line `Range` to `format_range(&snapshot, line_range)`.

---

## References

### Uses / Redirects To
- [LSP Index](README.md) — Parent category index listing all `solix-lsp` capability specifications.
- [Workspace & Manifest Resolution](workspace.md) — Defines `WorkspaceManager`, `get_live_snapshot`, `get_snapshot`, and the compilation pipeline invoked during document lifecycle events.
- [Diagnostic Mapping & Doc Anchors](diagnostics.md) — Defines the `Diagnostic` structures published by `did_open`, `did_change`, `did_save`, and `did_change_watched_files`.
- [Semantic Syntax Highlighting](semantic_tokens.md) — Provides `semantic_tokens_legend()` registered during `initialize` and handles `semanticTokens/full` and `semanticTokens/range`.

### Used By / Referenced From
- [LSP Index](README.md) — References this specification as the primary entry point for `solix-lsp` protocol and lifecycle behavior.
- [LSP Command](../../commands/lsp.md) — Invokes `run_stdio_server` from the `solix lsp` CLI subcommand.
- [VS Code Extension](../vscode/extension.md) — Connects to `SolixLanguageServer` over stdio using the negotiated `ServerCapabilities`.
