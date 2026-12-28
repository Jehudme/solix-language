//! Multi-file safe symbol rename and prepare rename validation.

#![forbid(unsafe_code)]

use crate::diagnostics::{position_to_byte_offset, span_to_range};
use crate::navigation::find_references;
use crate::workspace::{AnalysisSnapshot, WorkspaceManager};
use solix_common::tokens::lookup_keyword;
use std::collections::HashMap;
use tower_lsp::lsp_types::{Position, PrepareRenameResponse, TextEdit, Url, WorkspaceEdit};

/// Validates whether the symbol at `position` can be safely renamed.
#[must_use]
pub fn prepare_rename(
    snapshot: &AnalysisSnapshot,
    position: Position,
) -> Option<PrepareRenameResponse> {
    let offset = position_to_byte_offset(&snapshot.source_text, position);
    let symbol = snapshot.symbol_at_offset(offset)?;

    // Prohibit renaming built-in main, internal synthetic symbols, or virtual/read-only dependency symbols
    let is_virtual = snapshot
        .source_map
        .get(&symbol.source_id)
        .is_some_and(|origin| origin.is_virtual);
    if symbol.name == "main"
        || crate::completion::is_internal_synthetic_symbol(&symbol.name)
        || is_virtual
        || symbol.span == solix_common::Span::default()
    {
        return None;
    }

    let target_offset = offset as u32;
    let range = snapshot
        .tokens
        .iter()
        .find(|tok| tok.span.start <= target_offset && target_offset <= tok.span.end)
        .map(|tok| span_to_range(&snapshot.source_text, tok.span))
        .unwrap_or_else(|| span_to_range(&snapshot.source_text, symbol.span));
    Some(PrepareRenameResponse::Range(range))
}

/// Executes safe multi-file rename, returning a descriptive error message when invalid.
pub fn rename_symbol_checked(
    workspace: &WorkspaceManager,
    snapshot: &AnalysisSnapshot,
    position: Position,
    new_name: String,
) -> Result<WorkspaceEdit, String> {
    // 1. Validate new name is a legal Solix identifier and not a reserved keyword
    if !is_valid_identifier(&new_name) {
        return Err(format!("'{new_name}' is not a valid Solix identifier"));
    }
    if lookup_keyword(&new_name).is_some() {
        return Err(format!(
            "Cannot rename symbol to reserved keyword '{new_name}'"
        ));
    }

    let offset = position_to_byte_offset(&snapshot.source_text, position);
    let target_symbol = snapshot
        .symbol_at_offset(offset)
        .ok_or_else(|| "No renameable symbol found at cursor position".to_string())?;

    if target_symbol.name == "main" {
        return Err("Cannot rename the 'main' entry point".to_string());
    }
    if crate::completion::is_internal_synthetic_symbol(&target_symbol.name) {
        return Err("Cannot rename internal compiler symbol".to_string());
    }
    let is_virtual = snapshot
        .source_map
        .get(&target_symbol.source_id)
        .is_some_and(|origin| origin.is_virtual);
    if is_virtual || target_symbol.span == solix_common::Span::default() {
        return Err("Cannot rename external or read-only library symbol".to_string());
    }

    // 2. Check for scope collision in the same enclosing scope (cross-file for same package/parent)
    // and in overlapping local variable/parameter scopes.
    if let Some(semantic) = &snapshot.last_good_semantic {
        let target_package = semantic
            .symbol_table
            .file_packages
            .get(target_symbol.source_id as usize)
            .map(String::as_str);
        let has_global_collision = semantic.symbol_table.symbols.iter().any(|candidate| {
            if candidate.id == target_symbol.id || candidate.name != new_name {
                return false;
            }
            if candidate.parent_symbol != target_symbol.parent_symbol {
                return false;
            }
            if target_symbol.parent_symbol.is_some() {
                return true;
            }
            if candidate.source_id == target_symbol.source_id {
                return true;
            }
            let cand_package = semantic
                .symbol_table
                .file_packages
                .get(candidate.source_id as usize)
                .map(String::as_str);
            target_package.is_some() && target_package == cand_package
        });
        let has_local_collision = semantic
            .symbol_table
            .local_symbols
            .iter()
            .find(|loc| loc.symbol_id == target_symbol.id)
            .is_some_and(|target_local| {
                semantic.symbol_table.local_symbols.iter().any(|other| {
                    other.symbol_id != target_local.symbol_id
                        && other.source_id == target_local.source_id
                        && other.name == new_name
                        && ((other.scope_span.start <= target_local.decl_span.end
                            && target_local.decl_span.start <= other.scope_span.end)
                            || (target_local.scope_span.start <= other.decl_span.end
                                && other.decl_span.start <= target_local.scope_span.end))
                })
            });
        if has_global_collision || has_local_collision {
            return Err(format!("Symbol '{new_name}' already exists in this scope"));
        }
    }

    // 3. Locate all references including the declaration across the workspace
    let references = find_references(workspace, snapshot, position, true)
        .ok_or_else(|| "Could not resolve references for symbol".to_string())?;

    let mut changes_map: HashMap<Url, Vec<TextEdit>> = HashMap::new();
    let mut seen_edits = std::collections::HashSet::new();

    for location in references {
        if seen_edits.insert((
            location.uri.clone(),
            location.range.start.line,
            location.range.start.character,
            location.range.end.line,
            location.range.end.character,
        )) {
            changes_map.entry(location.uri).or_default().push(TextEdit {
                range: location.range,
                new_text: new_name.clone(),
            });
        }
    }

    Ok(WorkspaceEdit {
        changes: Some(changes_map),
        ..Default::default()
    })
}

/// Executes safe multi-file rename, rejecting reserved keywords and invalid identifiers.
#[must_use]
pub fn rename_symbol(
    workspace: &WorkspaceManager,
    snapshot: &AnalysisSnapshot,
    position: Position,
    new_name: String,
) -> Option<WorkspaceEdit> {
    rename_symbol_checked(workspace, snapshot, position, new_name).ok()
}

fn is_valid_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_alphabetic() && first != '_' {
        return false;
    }
    chars.all(|ch| ch.is_alphanumeric() || ch == '_')
}
