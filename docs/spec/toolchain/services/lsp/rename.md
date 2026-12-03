# Workspace Symbol Rename (`rename.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/src/rename.rs`](../../../../../crates/solix-lsp/src/rename.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `rename` module implements `textDocument/prepareRename` and `textDocument/rename` for `solix-lsp`, enabling safe, workspace-wide renaming of local variables, methods, classes, and fields. Rather than performing blind textual find-and-replace, `rename.rs` enforces lexical, semantic, and ownership invariants before delegating reference collection to [Go-To Definition & References](navigation.md) (`find_references`).

The server advertises `rename_provider` with `prepare_provider: Some(true)` in [LSP Protocol & Lifecycle](protocol.md). During `textDocument/rename`, `server.rs` calls `rename_symbol_checked` and maps any `Err(message)` validation failure directly into a JSON-RPC `invalid_params` error so the editor surfaces a clear explanation to the user instead of applying a broken edit.

> [!IMPORTANT]
> Renaming external dependency symbols, synthetic built-in symbols, or the `main` program entry point is strictly blocked at both the `prepare_rename` and `rename_symbol_checked` stages.

## Prepare Rename Validation (`prepare_rename`)

When an editor triggers `textDocument/prepareRename`, `prepare_rename` converts the cursor `Position` into a byte offset and looks up the symbol via `snapshot.symbol_at_offset(offset)`. If no symbol exists at the cursor, it returns `None`.

Before returning `PrepareRenameResponse::Range`, `prepare_rename` enforces three safety guards:
- **Entry-point protection:** Symbols named `"main"` are rejected (`symbol.name == "main"`).
- **Workspace ownership:** Symbols belonging to another source unit or external package (`symbol.source_id != snapshot.source_id`) are rejected so read-only library headers and dependencies cannot be mutated.
- **Valid source span:** Synthetic or compiler-generated symbols with a default span (`symbol.span == Span::default()`) are rejected.

If all checks pass, `prepare_rename` returns `PrepareRenameResponse::Range(span_to_range(&snapshot.source_text, symbol.span))` so the client can highlight the exact identifier range for inline editing.

## Safe Multi-File Rename Checks (`rename_symbol_checked`)

When the user commits a new identifier, `rename_symbol_checked` runs four sequential validation and edit-generation stages (with `rename_symbol` providing an `Option<WorkspaceEdit>` wrapper around `.ok()`):

1. **Identifier & Keyword Validation:** `is_valid_identifier(&new_name)` verifies that `new_name` is non-empty, begins with an alphabetic character or `_`, and consists solely of alphanumeric characters or `_`. Immediately afterward, `solix_common::tokens::lookup_keyword(&new_name)` ensures the proposed name is not a reserved Solix keyword, returning `Err("Cannot rename symbol to reserved keyword '<new_name>'")` if it matches.
2. **Target Symbol Mutability Re-Check:** Re-validates `snapshot.symbol_at_offset(offset)` against the same `"main"`, `source_id != snapshot.source_id`, and `Span::default()` guards, returning descriptive error strings (`"Cannot rename the 'main' entry point"` or `"Cannot rename external or read-only library symbol"`).
3. **Same-Scope Collision Detection:** Inspects `snapshot.last_good_semantic` (`symbol_table.symbols`) for any other symbol (`candidate.id != target_symbol.id`) in the same file (`candidate.source_id == snapshot.source_id`) and same enclosing parent (`candidate.parent_symbol == target_symbol.parent_symbol`) whose `name == new_name`. If a collision is detected, the rename aborts with `Err("Symbol '<new_name>' already exists in this scope")`.
4. **Workspace-Wide `WorkspaceEdit` Assembly:** Invokes `find_references(workspace, snapshot, position, true)` (including the declaration itself) and groups every resulting `Location` into `HashMap<Url, Vec<TextEdit>>` with `new_text: new_name.clone()`, returning `WorkspaceEdit { changes: Some(changes_map), ..Default::default() }`.

## References

### Uses / Redirects To
- [LSP Index](README.md) — Lists `rename.rs` among the JSON-RPC capabilities provided by `solix-lsp`.
- [LSP Server Protocol & Lifecycle](protocol.md) — Registers `prepare_provider: Some(true)` and maps `rename_symbol_checked` errors to JSON-RPC `invalid_params`.
- [Go-To Definition & References](navigation.md) — Provides `find_references(..., true)` for multi-file declaration and reference span collection.
- [Workspace & Manifest Resolution](workspace.md) — Supplies `AnalysisSnapshot` and `WorkspaceManager` state.

### Used By / Referenced From
- [LSP Index](README.md) — Parent LSP capability index referencing this leaf specification.
