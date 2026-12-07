//! Intelligent context-aware code completions for Solix.
//!
//! Enforces strict Solix v2.0 semantics:
//! - `.` proposes only instance fields, instance methods (with generic substitutions), and postfix completions.
//!   If invoked on a type name, provides static completions with an auto-rewrite edit from `.` to `::`.
//! - `::` proposes only static methods, static `const` fields, `enum` variants, and package sub-namespaces.

#![forbid(unsafe_code)]

use crate::diagnostics::position_to_byte_offset;
use crate::workspace::{AnalysisSnapshot, WorkspaceManager};
use solix_common::types::Type;
use solix_common::{PrimitiveKind, Span};
use solix_compilation::phases::binder::symbols::{SymbolEntry, SymbolId, SymbolTable};
use solix_compilation::phases::parser::statements::Modifier;
use solix_compilation::phases::parser::statements::declarations::Declaration;
use std::collections::{HashMap, HashSet};
use tower_lsp::lsp_types::{
    CompletionItem, CompletionItemKind, CompletionItemLabelDetails, CompletionList,
    CompletionParams, Documentation, InsertTextFormat, MarkupContent, MarkupKind, Position, Range,
    TextEdit,
};

/// Returns `true` if `name` is an internal compiler-generated symbol that must never surface in IDE UX.
pub(crate) fn is_internal_synthetic_symbol(name: &str) -> bool {
    name.starts_with('@')
        || name == "constructor"
        || name.starts_with('~')
        || name.starts_with("operator")
}

/// Postfix completion templates supported in Solix.
const POSTFIX_TEMPLATES: &[(&str, &str, &str)] = &[
    ("var", "var name = $EXPR;", "Introduce variable"),
    (
        "null",
        "if ($EXPR == null) {\n    $0\n}",
        "Check if ($EXPR == null)",
    ),
    (
        "nn",
        "if ($EXPR != null) {\n    $0\n}",
        "Check if ($EXPR != null)",
    ),
    (
        "notnull",
        "if ($EXPR != null) {\n    $0\n}",
        "Check if ($EXPR != null)",
    ),
    ("if", "if ($EXPR) {\n    $0\n}", "Wrap in if ($EXPR)"),
    ("return", "return $EXPR;", "Return $EXPR"),
    ("ret", "return $EXPR;", "Return $EXPR"),
    (
        "println",
        "Console::println($EXPR);",
        "Wrap in Console::println($EXPR)",
    ),
];

/// Solix declaration keywords.
const DECLARATION_KEYWORDS: &[&str] = &[
    "class",
    "interface",
    "enum",
    "operator",
    "package",
    "import",
    "extern import",
    "alias",
];

/// Solix control flow and expression keywords.
const CONTROL_FLOW_KEYWORDS: &[&str] = &[
    "if",
    "else",
    "while",
    "do",
    "for",
    "switch",
    "case",
    "default",
    "break",
    "continue",
    "return",
    "try",
    "catch",
    "finally",
    "throw",
    "assert",
    "exit",
    "new",
    "this",
    "super",
    "instanceof",
    "sizeof",
    "extends",
    "implements",
    "true",
    "false",
    "null",
    "tuple",
];

/// Solix modifiers.
const MODIFIER_KEYWORDS: &[&str] = &[
    "public",
    "private",
    "protected",
    "internal",
    "static",
    "inline",
    "native",
    "const",
    "final",
    "virtual",
    "override",
    "weak",
    "abstract",
    "extern",
];

/// Solix primitive types.
const PRIMITIVE_TYPES: &[&str] = &[
    "int8", "int16", "int32", "int64", "uint8", "uint16", "uint32", "uint64", "float32", "float64",
    "bool", "char", "string", "void",
];

/// Delimiter identifying the context of a member or scope access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessDelimiter {
    /// Dot (`.`) instance member or type auto-rewrite delimiter.
    Dot,
    /// Double colon (`::`) static, enum variant, or namespace scope delimiter.
    DoubleColon,
}

/// Parses the line prefix to determine if the cursor is in a member or scope access context.
///
/// Returns `Some((receiver_expr, delimiter, partial_member_prefix))` if an access delimiter
/// is present before the cursor, preserving any trailing partial member name.
#[must_use]
pub fn parse_member_access_context(line_prefix: &str) -> Option<(String, AccessDelimiter, String)> {
    let trimmed_line = line_prefix.trim_start();
    if trimmed_line.starts_with("//")
        || trimmed_line.starts_with("import ")
        || trimmed_line.starts_with("extern import ")
        || trimmed_line.starts_with("package ")
    {
        return None;
    }

    let characters: Vec<(usize, char)> = line_prefix.char_indices().collect();
    if characters.is_empty() {
        return None;
    }

    let end_index = line_prefix.len();
    let mut partial_start = end_index;
    for (char_byte_offset, character) in characters.iter().rev() {
        if character.is_alphanumeric() || *character == '_' {
            partial_start = *char_byte_offset;
        } else {
            break;
        }
    }
    let partial_member_prefix = line_prefix[partial_start..end_index].to_string();

    let prefix_before_partial = &line_prefix[..partial_start];
    let (delimiter, delimiter_byte_len) = if prefix_before_partial.ends_with("::") {
        (AccessDelimiter::DoubleColon, 2)
    } else {
        let before_dot = prefix_before_partial.strip_suffix('.')?;
        if before_dot.ends_with('.') {
            return None;
        }
        (AccessDelimiter::Dot, 1)
    };

    let prefix_before_delimiter =
        &prefix_before_partial[..prefix_before_partial.len() - delimiter_byte_len];
    let trimmed_before_delimiter = prefix_before_delimiter.trim_end();
    if trimmed_before_delimiter.is_empty() {
        return None;
    }

    let receiver_chars: Vec<(usize, char)> = trimmed_before_delimiter.char_indices().collect();
    let mut paren_depth: usize = 0;
    let mut bracket_depth: usize = 0;
    let mut brace_depth: usize = 0;
    let mut angle_depth: usize = 0;
    let mut receiver_start = 0;

    for (char_byte_offset, character) in receiver_chars.iter().rev() {
        match *character {
            ')' => paren_depth += 1,
            '(' => {
                if paren_depth > 0 {
                    paren_depth -= 1;
                } else {
                    receiver_start = char_byte_offset + character.len_utf8();
                    break;
                }
            }
            ']' => bracket_depth += 1,
            '[' => {
                if bracket_depth > 0 {
                    bracket_depth -= 1;
                } else {
                    receiver_start = char_byte_offset + character.len_utf8();
                    break;
                }
            }
            '}' => brace_depth += 1,
            '{' => {
                if brace_depth > 0 {
                    brace_depth -= 1;
                } else {
                    receiver_start = char_byte_offset + character.len_utf8();
                    break;
                }
            }
            '>' => angle_depth += 1,
            '<' => {
                if angle_depth > 0 {
                    angle_depth -= 1;
                } else {
                    receiver_start = char_byte_offset + character.len_utf8();
                    break;
                }
            }
            _ => {
                if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 && angle_depth == 0 {
                    if character.is_alphanumeric()
                        || *character == '_'
                        || *character == '.'
                        || *character == ':'
                    {
                        receiver_start = *char_byte_offset;
                    } else if *character == ' '
                        && trimmed_before_delimiter[..*char_byte_offset + 1].ends_with("new ")
                    {
                        receiver_start = char_byte_offset.saturating_sub(3);
                        break;
                    } else {
                        receiver_start = char_byte_offset + character.len_utf8();
                        break;
                    }
                }
            }
        }
    }

    let receiver_expr = trimmed_before_delimiter[receiver_start..]
        .trim()
        .to_string();
    if receiver_expr.is_empty() {
        return None;
    }

    if receiver_expr
        .chars()
        .all(|character| character.is_ascii_digit())
    {
        return None;
    }

    Some((receiver_expr, delimiter, partial_member_prefix))
}

/// Resolves code completions at the cursor position.
#[must_use]
pub fn completions(
    workspace: &WorkspaceManager,
    snapshot: &AnalysisSnapshot,
    params: &CompletionParams,
) -> CompletionList {
    let position = params.text_document_position.position;
    let offset = position_to_byte_offset(&snapshot.source_text, position);
    let line_prefix = get_line_prefix(&snapshot.source_text, offset);
    let line_suffix = get_line_suffix(&snapshot.source_text, offset);
    let has_trailing_semicolon = line_suffix.trim_start().starts_with(';');

    // If typing a single colon (e.g. `solix::collections:`), suppress completion until the second colon `::`
    if line_prefix.ends_with(':') && !line_prefix.ends_with("::") {
        return CompletionList {
            is_incomplete: false,
            items: Vec::new(),
        };
    }

    let mut items = Vec::new();

    let trimmed_prefix = line_prefix.trim_start();
    let import_keyword = if let Some(stripped) = trimmed_prefix.strip_prefix("extern import ") {
        Some(("extern import ", stripped))
    } else {
        trimmed_prefix
            .strip_prefix("import ")
            .map(|stripped| ("import ", stripped))
    };

    if let Some((_, import_path_prefix)) = import_keyword {
        handle_import_completion(
            workspace,
            snapshot,
            import_path_prefix,
            has_trailing_semicolon,
            &mut items,
        );
    } else if let Some((receiver_expr, access_delimiter, partial_member_prefix)) =
        parse_member_access_context(line_prefix)
    {
        match access_delimiter {
            AccessDelimiter::Dot => {
                handle_dot_completion(
                    workspace,
                    snapshot,
                    &receiver_expr,
                    &partial_member_prefix,
                    position,
                    &mut items,
                );
            }
            AccessDelimiter::DoubleColon => {
                handle_scope_resolution_completion(
                    workspace,
                    snapshot,
                    &receiver_expr,
                    &partial_member_prefix,
                    &mut items,
                );
            }
        }
    } else {
        let cursor_offset = position_to_byte_offset(&snapshot.source_text, position);
        handle_general_completion(workspace, snapshot, line_prefix, cursor_offset, &mut items);
    }

    CompletionList {
        is_incomplete: false,
        items,
    }
}

/// Resolves additional documentation and text edits for a selected completion item.
#[must_use]
pub fn resolve_completion_item(
    workspace: &WorkspaceManager,
    snapshot: &AnalysisSnapshot,
    mut item: CompletionItem,
) -> CompletionItem {
    if item.documentation.is_none()
        && !is_internal_synthetic_symbol(&item.label)
        && let Some(semantic) = &snapshot.last_good_semantic
    {
        for symbol in &semantic.symbol_table.symbols {
            if symbol.name == item.label
                && !is_internal_synthetic_symbol(&symbol.name)
                && let Some(doc) = snapshot.extract_doc_comment_for_symbol(
                    workspace,
                    symbol.source_id,
                    symbol.span,
                )
            {
                item.documentation = Some(Documentation::MarkupContent(MarkupContent {
                    kind: MarkupKind::Markdown,
                    value: doc,
                }));
                break;
            }
        }
    }

    item
}

fn substitute_type_params(ty: &Type, substitutions: &HashMap<String, Type>) -> Type {
    if substitutions.is_empty() {
        return ty.clone();
    }
    match ty {
        Type::GenericParameter { name, .. } | Type::Unresolved(name) => substitutions
            .get(name)
            .cloned()
            .unwrap_or_else(|| ty.clone()),
        Type::Class {
            symbol_name,
            type_arguments,
        } => Type::Class {
            symbol_name: symbol_name.clone(),
            type_arguments: type_arguments
                .iter()
                .map(|arg| substitute_type_params(arg, substitutions))
                .collect(),
        },
        Type::Interface {
            symbol_name,
            type_arguments,
        } => Type::Interface {
            symbol_name: symbol_name.clone(),
            type_arguments: type_arguments
                .iter()
                .map(|arg| substitute_type_params(arg, substitutions))
                .collect(),
        },
        Type::Array {
            element_type,
            depth,
        } => Type::Array {
            element_type: Box::new(substitute_type_params(element_type, substitutions)),
            depth: *depth,
        },
        Type::Tuple(elements) => Type::Tuple(
            elements
                .iter()
                .map(|elem| substitute_type_params(elem, substitutions))
                .collect(),
        ),
        Type::FunctionPointer {
            return_type,
            parameter_types,
        } => Type::FunctionPointer {
            return_type: Box::new(substitute_type_params(return_type, substitutions)),
            parameter_types: parameter_types
                .iter()
                .map(|param| substitute_type_params(param, substitutions))
                .collect(),
        },
        Type::Alias {
            alias_name,
            target_type,
        } => Type::Alias {
            alias_name: alias_name.clone(),
            target_type: Box::new(substitute_type_params(target_type, substitutions)),
        },
        _ => ty.clone(),
    }
}

fn find_type_symbol<'a>(
    symbol_table: &'a SymbolTable,
    symbol_name: &str,
) -> Option<&'a SymbolEntry> {
    let base_name = symbol_name.split('<').next().unwrap_or(symbol_name).trim();
    symbol_table.symbols.iter().find(|symbol| {
        matches!(
            symbol.symbol_type,
            Type::Class { .. } | Type::Interface { .. } | Type::Enum { .. }
        ) && (symbol.fully_qualified_name == symbol_name
            || symbol.name == symbol_name
            || symbol.fully_qualified_name == base_name
            || symbol.name == base_name)
    })
}

fn collect_generic_param_names(ty: &Type, out: &mut Vec<String>) {
    match ty {
        Type::GenericParameter { name, .. } | Type::Unresolved(name) => {
            if !out.contains(name) {
                out.push(name.clone());
            }
        }
        Type::Class { type_arguments, .. } | Type::Interface { type_arguments, .. } => {
            for arg in type_arguments {
                collect_generic_param_names(arg, out);
            }
        }
        Type::Array { element_type, .. } => collect_generic_param_names(element_type, out),
        Type::Tuple(elems) => {
            for elem in elems {
                collect_generic_param_names(elem, out);
            }
        }
        Type::FunctionPointer {
            return_type,
            parameter_types,
        } => {
            collect_generic_param_names(return_type, out);
            for param in parameter_types {
                collect_generic_param_names(param, out);
            }
        }
        Type::Alias { target_type, .. } => collect_generic_param_names(target_type, out),
        _ => {}
    }
}

fn build_generic_substitutions(
    symbol_table: &SymbolTable,
    symbol_name: &str,
    type_arguments: &[Type],
) -> HashMap<String, Type> {
    let mut substitutions = HashMap::new();
    if type_arguments.is_empty() {
        return substitutions;
    }
    let base_name = symbol_name.split('<').next().unwrap_or(symbol_name).trim();
    if let Some(type_sym) = find_type_symbol(symbol_table, base_name) {
        let mut param_names = Vec::new();
        collect_generic_param_names(&type_sym.symbol_type, &mut param_names);
        if param_names.is_empty() {
            for member_id in &type_sym.members {
                if let Some(member) = symbol_table.get_symbol(*member_id) {
                    collect_generic_param_names(&member.symbol_type, &mut param_names);
                }
            }
        }
        for (param_name, concrete_arg) in param_names.iter().zip(type_arguments.iter()) {
            substitutions.insert(param_name.clone(), concrete_arg.clone());
        }
    }
    substitutions
}

fn split_top_level_dots(expr: &str) -> Vec<&str> {
    let mut segments = Vec::new();
    let mut paren_depth: usize = 0;
    let mut bracket_depth: usize = 0;
    let mut angle_depth: usize = 0;
    let mut start_idx = 0;

    for (byte_idx, ch) in expr.char_indices() {
        match ch {
            '(' => paren_depth += 1,
            ')' => paren_depth = paren_depth.saturating_sub(1),
            '[' => bracket_depth += 1,
            ']' => bracket_depth = bracket_depth.saturating_sub(1),
            '<' => angle_depth += 1,
            '>' => angle_depth = angle_depth.saturating_sub(1),
            '.' if paren_depth == 0 && bracket_depth == 0 && angle_depth == 0 => {
                segments.push(&expr[start_idx..byte_idx]);
                start_idx = byte_idx + 1;
            }
            _ => {}
        }
    }
    segments.push(&expr[start_idx..]);
    segments
}

fn split_top_level_commas(raw: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut paren_depth: usize = 0;
    let mut bracket_depth: usize = 0;
    let mut angle_depth: usize = 0;
    let mut start_idx = 0;
    for (byte_idx, ch) in raw.char_indices() {
        match ch {
            '(' => paren_depth += 1,
            ')' => paren_depth = paren_depth.saturating_sub(1),
            '[' => bracket_depth += 1,
            ']' => bracket_depth = bracket_depth.saturating_sub(1),
            '<' => angle_depth += 1,
            '>' => angle_depth = angle_depth.saturating_sub(1),
            ',' if paren_depth == 0 && bracket_depth == 0 && angle_depth == 0 => {
                parts.push(raw[start_idx..byte_idx].trim());
                start_idx = byte_idx + 1;
            }
            _ => {}
        }
    }
    let tail = raw[start_idx..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

fn resolve_type_name_text(symbol_table: &SymbolTable, raw_text: &str) -> Option<Type> {
    let trimmed = raw_text.trim();
    if let Some(inner) = trimmed.strip_suffix("[]") {
        let elem = resolve_type_name_text(symbol_table, inner)?;
        return Some(Type::Array {
            element_type: Box::new(elem),
            depth: 1,
        });
    }
    match trimmed {
        "int8" => return Some(Type::Primitive(PrimitiveKind::Int8)),
        "int16" => return Some(Type::Primitive(PrimitiveKind::Int16)),
        "int32" => return Some(Type::Primitive(PrimitiveKind::Int32)),
        "int64" => return Some(Type::Primitive(PrimitiveKind::Int64)),
        "uint8" => return Some(Type::Primitive(PrimitiveKind::UInt8)),
        "uint16" => return Some(Type::Primitive(PrimitiveKind::UInt16)),
        "uint32" => return Some(Type::Primitive(PrimitiveKind::UInt32)),
        "uint64" => return Some(Type::Primitive(PrimitiveKind::UInt64)),
        "float32" => return Some(Type::Primitive(PrimitiveKind::Float32)),
        "float64" => return Some(Type::Primitive(PrimitiveKind::Float64)),
        "bool" => return Some(Type::Primitive(PrimitiveKind::Bool)),
        "char" => return Some(Type::Primitive(PrimitiveKind::Char)),
        "string" => {
            return Some(Type::Class {
                symbol_name: "solix.core.String".to_string(),
                type_arguments: Vec::new(),
            });
        }
        "void" => return Some(Type::Primitive(PrimitiveKind::Void)),
        _ => {}
    }

    let (base_name, type_arguments) = if let Some(lt_idx) = trimmed.find('<')
        && trimmed.ends_with('>')
    {
        let args_str = &trimmed[lt_idx + 1..trimmed.len() - 1];
        let parsed_args: Vec<Type> = split_top_level_commas(args_str)
            .into_iter()
            .filter_map(|arg| resolve_type_name_text(symbol_table, arg))
            .collect();
        (trimmed[..lt_idx].trim(), parsed_args)
    } else {
        (trimmed, Vec::new())
    };

    let sym = find_type_symbol(symbol_table, base_name)?;
    match &sym.symbol_type {
        Type::Class { symbol_name, .. } => Some(Type::Class {
            symbol_name: symbol_name.clone(),
            type_arguments,
        }),
        Type::Interface { symbol_name, .. } => Some(Type::Interface {
            symbol_name: symbol_name.clone(),
            type_arguments,
        }),
        Type::Enum { symbol_name } => Some(Type::Enum {
            symbol_name: symbol_name.clone(),
        }),
        _ => None,
    }
}

fn parse_new_expression_type(symbol_table: &SymbolTable, expr: &str) -> Option<Type> {
    let trimmed = expr.trim().strip_prefix("new ")?.trim();
    let type_part = trimmed.split('(').next()?.trim();
    resolve_type_name_text(symbol_table, type_part)
}

fn is_subclass_of(
    symbol_table: &SymbolTable,
    mut candidate_class_id: SymbolId,
    target_class_id: SymbolId,
) -> bool {
    let mut visited = HashSet::new();
    while visited.insert(candidate_class_id) {
        if candidate_class_id == target_class_id {
            return true;
        }
        let Some(entry) = symbol_table.get_symbol(candidate_class_id) else {
            break;
        };
        if let Some(parent_id) = entry.parent_symbol {
            candidate_class_id = parent_id;
        } else {
            break;
        }
    }
    false
}

fn is_member_visible_from(
    symbol_table: &SymbolTable,
    snapshot: &AnalysisSnapshot,
    member: &SymbolEntry,
    owner_class: &SymbolEntry,
    cursor_offset: usize,
) -> bool {
    if member.is_public()
        || (!member.modifiers.contains(&Modifier::Private)
            && !member.modifiers.contains(&Modifier::Protected)
            && !member.modifiers.contains(&Modifier::Internal))
    {
        return true;
    }

    let offset_u32 = cursor_offset as u32;
    let enclosing_class = symbol_table.symbols.iter().find(|symbol| {
        symbol.source_id == snapshot.source_id
            && matches!(symbol.symbol_type, Type::Class { .. })
            && symbol.span.start <= offset_u32
            && offset_u32 <= symbol.span.end
    });

    if member.modifiers.contains(&Modifier::Private) {
        return enclosing_class.is_some_and(|cls| cls.id == owner_class.id);
    }
    if member.modifiers.contains(&Modifier::Protected) {
        return enclosing_class
            .is_some_and(|cls| is_subclass_of(symbol_table, cls.id, owner_class.id));
    }
    if member.modifiers.contains(&Modifier::Internal) {
        return member.source_id == snapshot.source_id;
    }
    true
}

fn resolve_receiver_type(
    _workspace: &WorkspaceManager,
    snapshot: &AnalysisSnapshot,
    receiver_expr: &str,
    position: Position,
) -> Option<Type> {
    let semantic = snapshot.last_good_semantic.as_ref()?;
    let target_offset = position_to_byte_offset(&snapshot.source_text, position) as u32;

    let resolve_simple_ident = |ident: &str| -> Option<Type> {
        if ident.starts_with("new ") {
            return parse_new_expression_type(&semantic.symbol_table, ident);
        }

        if ident == "this" {
            for symbol in &semantic.symbol_table.symbols {
                if symbol.source_id == snapshot.source_id
                    && matches!(symbol.symbol_type, Type::Class { .. })
                    && symbol.span.start <= target_offset
                    && target_offset <= symbol.span.end
                {
                    return Some(symbol.symbol_type.clone());
                }
            }
            return None;
        }

        for local_symbol in &semantic.symbol_table.local_symbols {
            if local_symbol.source_id == snapshot.source_id
                && local_symbol.name == ident
                && local_symbol.scope_span.start <= target_offset
                && target_offset <= local_symbol.scope_span.end
            {
                return Some(local_symbol.symbol_type.clone());
            }
        }

        // Enclosing-method-bounded fallback when cursor is slightly outside decl span during edits
        let enclosing_callable_span = semantic.symbol_table.symbols.iter().find_map(|symbol| {
            if symbol.source_id == snapshot.source_id
                && matches!(symbol.symbol_type, Type::FunctionPointer { .. })
                && symbol.span.start <= target_offset
                && target_offset <= symbol.span.end
            {
                Some(symbol.span)
            } else {
                None
            }
        });
        if let Some(callable_span) = enclosing_callable_span {
            for local_symbol in &semantic.symbol_table.local_symbols {
                if local_symbol.source_id == snapshot.source_id
                    && local_symbol.name == ident
                    && local_symbol.decl_span.start >= callable_span.start
                    && local_symbol.decl_span.end <= callable_span.end
                {
                    return Some(local_symbol.symbol_type.clone());
                }
            }
        }

        for symbol in &semantic.symbol_table.symbols {
            if symbol.source_id == snapshot.source_id
                && matches!(symbol.symbol_type, Type::Class { .. })
                && symbol.span.start <= target_offset
                && target_offset <= symbol.span.end
            {
                let mut current_id = Some(symbol.id);
                let mut visited = HashSet::new();
                while let Some(class_id) = current_id {
                    if !visited.insert(class_id) {
                        break;
                    }
                    let Some(class_entry) = semantic.symbol_table.get_symbol(class_id) else {
                        break;
                    };
                    for member_id in &class_entry.members {
                        if let Some(member) = semantic.symbol_table.get_symbol(*member_id)
                            && member.name == ident
                            && !member.is_static
                        {
                            return Some(member.symbol_type.clone());
                        }
                    }
                    current_id = class_entry.parent_symbol;
                }
            }
        }

        for symbol in &semantic.symbol_table.symbols {
            if symbol.name == ident && !symbol.is_static && symbol.parent_symbol.is_none() {
                return Some(symbol.symbol_type.clone());
            }
        }

        if let Some(ref program_ast) = snapshot.ast {
            for declaration in &program_ast.declarations {
                if let Declaration::Method(method_declaration) = declaration
                    && method_declaration.span.start <= target_offset
                    && target_offset <= method_declaration.span.end
                    && let Some(ref method_body) = method_declaration.body
                {
                    for statement in &method_body.statements {
                        if let solix_compilation::phases::parser::statements::Statement::VariableDeclaration(var_decl) = statement {
                            let declared_var_name = get_span_text(&snapshot.source_text, var_decl.name_span);
                            if declared_var_name == ident {
                                return Some(solix_compilation::phases::binder::type_resolver::resolve_type_annotation(
                                    snapshot.source_id,
                                    &snapshot.source_text,
                                    &var_decl.var_type,
                                    &semantic.symbol_table,
                                ));
                            }
                        }
                    }
                }
            }
        }

        None
    };

    fn parse_segment_name_call_index(segment_text: &str) -> (&str, bool, bool) {
        let mut angle_depth: usize = 0;
        let mut paren_idx = None;
        let mut bracket_idx = None;
        for (byte_idx, ch) in segment_text.char_indices() {
            match ch {
                '<' => angle_depth += 1,
                '>' => angle_depth = angle_depth.saturating_sub(1),
                '(' if angle_depth == 0 && paren_idx.is_none() => paren_idx = Some(byte_idx),
                '[' if angle_depth == 0 && bracket_idx.is_none() => bracket_idx = Some(byte_idx),
                _ => {}
            }
        }
        match (paren_idx, bracket_idx) {
            (Some(p_idx), Some(b_idx)) => {
                if p_idx < b_idx {
                    (&segment_text[..p_idx], true, true)
                } else {
                    (&segment_text[..b_idx], true, true)
                }
            }
            (Some(p_idx), None) => (&segment_text[..p_idx], true, false),
            (None, Some(b_idx)) => (&segment_text[..b_idx], false, true),
            (None, None) => (segment_text, false, false),
        }
    }

    let resolve_member_on_type = |parent_type: &Type, member_segment: &str| -> Option<Type> {
        let (member_name, is_call, is_index) = parse_segment_name_call_index(member_segment);
        let unwrapped_parent = parent_type.unwrap_alias();

        let member_type = match unwrapped_parent {
            Type::Class {
                symbol_name,
                type_arguments,
            }
            | Type::Interface {
                symbol_name,
                type_arguments,
            } => {
                let is_string_type = symbol_name == "solix.core.String" || symbol_name == "String";
                if is_string_type && member_name == "length" && !is_call {
                    return Some(Type::Primitive(PrimitiveKind::Int32));
                }
                let substitutions = build_generic_substitutions(
                    &semantic.symbol_table,
                    symbol_name,
                    type_arguments,
                );
                let mut found_member_type = None;
                if let Some(start_symbol) = find_type_symbol(&semantic.symbol_table, symbol_name) {
                    let mut current_id = Some(start_symbol.id);
                    let mut visited = HashSet::new();
                    while let Some(class_id) = current_id {
                        if !visited.insert(class_id) {
                            break;
                        }
                        let Some(class_entry) = semantic.symbol_table.get_symbol(class_id) else {
                            break;
                        };
                        for member_id in &class_entry.members {
                            if let Some(member) = semantic.symbol_table.get_symbol(*member_id)
                                && member.name == member_name
                                && !member.is_static
                            {
                                found_member_type = Some(substitute_type_params(
                                    &member.symbol_type,
                                    &substitutions,
                                ));
                                break;
                            }
                        }
                        if found_member_type.is_some() {
                            break;
                        }
                        current_id = class_entry.parent_symbol;
                    }
                }
                found_member_type?
            }
            Type::Array { element_type, .. } => {
                if is_index {
                    return Some((**element_type).clone());
                }
                if member_name == "length" && !is_call {
                    return Some(Type::Primitive(PrimitiveKind::Int32));
                }
                return None;
            }
            Type::Tuple(_) | Type::Primitive(PrimitiveKind::TuplePrimitive) => {
                if member_name == "length" && !is_call {
                    return Some(Type::Primitive(PrimitiveKind::Int32));
                }
                return None;
            }
            _ => return None,
        };

        if is_call {
            if let Type::FunctionPointer { return_type, .. } = member_type {
                let return_boxed = *return_type;
                if is_index {
                    if let Type::Array { element_type, .. } = return_boxed {
                        Some(*element_type)
                    } else {
                        None
                    }
                } else {
                    Some(return_boxed)
                }
            } else {
                None
            }
        } else if is_index {
            if let Type::Array { element_type, .. } = member_type {
                Some(*element_type)
            } else {
                None
            }
        } else {
            Some(member_type)
        }
    };

    let segments = split_top_level_dots(receiver_expr);
    if segments.is_empty() {
        return None;
    }

    let first_segment = segments[0];
    let mut current_type = if first_segment.trim_start().starts_with("new ") {
        parse_new_expression_type(&semantic.symbol_table, first_segment)?
    } else {
        let (first_name, first_is_call, first_is_index) =
            parse_segment_name_call_index(first_segment);
        let mut resolved = resolve_simple_ident(first_name)?;
        if first_is_call {
            if let Type::FunctionPointer { return_type, .. } = resolved {
                resolved = *return_type;
            } else {
                return None;
            }
        }
        if first_is_index {
            if let Type::Array { element_type, .. } = resolved {
                resolved = *element_type;
            } else {
                return None;
            }
        }
        resolved
    };

    for segment in &segments[1..] {
        current_type = resolve_member_on_type(&current_type, segment)?;
    }

    Some(current_type)
}

fn make_substituted_symbol_completion_item(
    workspace: &WorkspaceManager,
    snapshot: &AnalysisSnapshot,
    symbol: &SymbolEntry,
    substitutions: &HashMap<String, Type>,
) -> CompletionItem {
    if substitutions.is_empty() {
        return make_symbol_completion_item(workspace, snapshot, symbol);
    }
    let mut cloned = symbol.clone();
    cloned.symbol_type = substitute_type_params(&symbol.symbol_type, substitutions);
    make_symbol_completion_item(workspace, snapshot, &cloned)
}

fn handle_dot_completion(
    workspace: &WorkspaceManager,
    snapshot: &AnalysisSnapshot,
    receiver_expr: &str,
    partial_member_prefix: &str,
    position: Position,
    items: &mut Vec<CompletionItem>,
) {
    let semantic = snapshot.last_good_semantic.as_ref();
    let cursor_offset = position_to_byte_offset(&snapshot.source_text, position);
    let partial_utf16_len = partial_member_prefix.encode_utf16().count() as u32;

    // 1. Check if receiver is a known Class, Interface, or Enum Name
    let mut is_type_name = false;
    if let Some(semantic_snapshot) = semantic {
        for symbol in &semantic_snapshot.symbol_table.symbols {
            let matches_type_decl = match &symbol.symbol_type {
                Type::Class { symbol_name, .. }
                | Type::Interface { symbol_name, .. }
                | Type::Enum { symbol_name } => {
                    symbol.name == *symbol_name
                        || symbol.fully_qualified_name == *symbol_name
                        || symbol.name == symbol_name.split("::").last().unwrap_or(symbol_name)
                }
                _ => false,
            };
            if (symbol.name == receiver_expr || symbol.fully_qualified_name == receiver_expr)
                && matches_type_decl
            {
                is_type_name = true;
                let dot_char = position.character.saturating_sub(1 + partial_utf16_len);
                let replace_range = Range {
                    start: Position {
                        line: position.line,
                        character: dot_char,
                    },
                    end: Position {
                        line: position.line,
                        character: dot_char + 1,
                    },
                };

                let mut seen_names = HashSet::new();
                let mut current_id = Some(symbol.id);
                let mut visited_classes = HashSet::new();
                while let Some(class_id) = current_id {
                    if !visited_classes.insert(class_id) {
                        break;
                    }
                    let Some(owner_class) = semantic_snapshot.symbol_table.get_symbol(class_id)
                    else {
                        break;
                    };
                    for member_id in &owner_class.members {
                        if let Some(member) = semantic_snapshot.symbol_table.get_symbol(*member_id)
                            && (member.is_static
                                || member.is_const
                                || matches!(symbol.symbol_type, Type::Enum { .. }))
                            && !is_internal_synthetic_symbol(&member.name)
                            && is_member_visible_from(
                                &semantic_snapshot.symbol_table,
                                snapshot,
                                member,
                                owner_class,
                                cursor_offset,
                            )
                            && seen_names.insert(member.name.clone())
                        {
                            let mut item = if matches!(symbol.symbol_type, Type::Enum { .. }) {
                                CompletionItem {
                                    label: member.name.clone(),
                                    kind: Some(CompletionItemKind::ENUM_MEMBER),
                                    detail: Some(format!(
                                        "enum variant {}::{}",
                                        symbol.name, member.name
                                    )),
                                    ..Default::default()
                                }
                            } else {
                                let mut built =
                                    make_symbol_completion_item(workspace, snapshot, member);
                                built.detail =
                                    Some(format!("(Static) {}", member.to_signature_string()));
                                built
                            };
                            item.additional_text_edits = Some(vec![TextEdit {
                                range: replace_range,
                                new_text: "::".to_string(),
                            }]);
                            item.sort_text = Some(format!("0_{}", member.name));
                            items.push(item);
                        }
                    }
                    current_id = owner_class.parent_symbol;
                }
                break;
            }
        }
    }

    if is_type_name {
        let lower_partial = partial_member_prefix.to_ascii_lowercase();
        if !lower_partial.is_empty() {
            items.retain(|item| item.label.to_ascii_lowercase().starts_with(&lower_partial));
        }
        return;
    }

    // 2. Receiver is an instance expression
    if let Some(semantic_snapshot) = semantic
        && let Some(receiver_type) =
            resolve_receiver_type(workspace, snapshot, receiver_expr, position)
    {
        let unwrapped_receiver = receiver_type.unwrap_alias().clone();
        match &unwrapped_receiver {
            Type::Class {
                symbol_name,
                type_arguments,
            }
            | Type::Interface {
                symbol_name,
                type_arguments,
            } => {
                let is_string_type = symbol_name == "solix.core.String" || symbol_name == "String";
                let substitutions = build_generic_substitutions(
                    &semantic_snapshot.symbol_table,
                    symbol_name,
                    type_arguments,
                );
                let mut seen_member_names = HashSet::new();

                if let Some(start_symbol) =
                    find_type_symbol(&semantic_snapshot.symbol_table, symbol_name)
                {
                    let mut current_id = Some(start_symbol.id);
                    let mut visited_classes = HashSet::new();
                    let mut depth = 0usize;

                    while let Some(class_id) = current_id {
                        if !visited_classes.insert(class_id) {
                            break;
                        }
                        let Some(class_entry) = semantic_snapshot.symbol_table.get_symbol(class_id)
                        else {
                            break;
                        };
                        let sort_prefix = if depth == 0 { "0" } else { "1" };
                        for member_id in &class_entry.members {
                            if let Some(member) =
                                semantic_snapshot.symbol_table.get_symbol(*member_id)
                                && !member.is_static
                                && !is_internal_synthetic_symbol(&member.name)
                                && is_member_visible_from(
                                    &semantic_snapshot.symbol_table,
                                    snapshot,
                                    member,
                                    class_entry,
                                    cursor_offset,
                                )
                                && seen_member_names.insert(member.name.clone())
                            {
                                let mut item = make_substituted_symbol_completion_item(
                                    workspace,
                                    snapshot,
                                    member,
                                    &substitutions,
                                );
                                item.sort_text = Some(format!("{sort_prefix}_{}", member.name));
                                items.push(item);
                            }
                        }
                        current_id = class_entry.parent_symbol;
                        depth += 1;
                    }
                }

                if is_string_type && seen_member_names.insert("length".to_string()) {
                    items.push(CompletionItem {
                        label: "length".to_string(),
                        kind: Some(CompletionItemKind::PROPERTY),
                        detail: Some("int32 length".to_string()),
                        sort_text: Some("0_length".to_string()),
                        ..Default::default()
                    });
                }
            }
            Type::Array { .. }
            | Type::Tuple(_)
            | Type::Primitive(PrimitiveKind::TuplePrimitive) => {
                items.push(CompletionItem {
                    label: "length".to_string(),
                    kind: Some(CompletionItemKind::PROPERTY),
                    detail: Some("int32 length".to_string()),
                    sort_text: Some("0_length".to_string()),
                    ..Default::default()
                });
            }
            _ => {}
        }
    }

    // 3. Postfix completions
    if !receiver_expr.is_empty() {
        let receiver_utf16_len = receiver_expr.encode_utf16().count() as u32;
        for (template_name, template_body, description) in POSTFIX_TEMPLATES {
            let replaced_template = template_body.replace("$EXPR", receiver_expr);
            let start_col = position
                .character
                .saturating_sub(receiver_utf16_len + 1 + partial_utf16_len);
            let replace_range = Range {
                start: Position {
                    line: position.line,
                    character: start_col,
                },
                end: position,
            };

            items.push(CompletionItem {
                label: format!(".{template_name}"),
                kind: Some(CompletionItemKind::SNIPPET),
                detail: Some((*description).to_string()),
                sort_text: Some(format!("2_{template_name}")),
                documentation: Some(Documentation::MarkupContent(MarkupContent {
                    kind: MarkupKind::Markdown,
                    value: format!("```solix\n{replaced_template}\n```"),
                })),
                insert_text: Some(replaced_template.clone()),
                insert_text_format: Some(InsertTextFormat::SNIPPET),
                text_edit: Some(tower_lsp::lsp_types::CompletionTextEdit::Edit(TextEdit {
                    range: replace_range,
                    new_text: replaced_template,
                })),
                ..Default::default()
            });
        }
    }

    // Filter by partial_member_prefix (preserve `.template` postfix matches)
    let lower_partial = partial_member_prefix.to_ascii_lowercase();
    if !lower_partial.is_empty() {
        items.retain(|item| {
            item.label
                .strip_prefix('.')
                .unwrap_or(&item.label)
                .to_ascii_lowercase()
                .starts_with(&lower_partial)
        });
    }
}

fn handle_scope_resolution_completion(
    workspace: &WorkspaceManager,
    snapshot: &AnalysisSnapshot,
    receiver_expr: &str,
    partial_member_prefix: &str,
    items: &mut Vec<CompletionItem>,
) {
    let semantic = match snapshot.last_good_semantic.as_ref() {
        Some(semantic_snapshot) => semantic_snapshot,
        None => return,
    };

    // Case 1: Class or Interface receiver
    for symbol in &semantic.symbol_table.symbols {
        if (symbol.name == receiver_expr || symbol.fully_qualified_name == receiver_expr)
            && matches!(
                symbol.symbol_type,
                Type::Class { .. } | Type::Interface { .. }
            )
        {
            let mut seen_names = HashSet::new();
            let mut current_id = Some(symbol.id);
            let mut visited = HashSet::new();
            while let Some(class_id) = current_id {
                if !visited.insert(class_id) {
                    break;
                }
                let Some(owner) = semantic.symbol_table.get_symbol(class_id) else {
                    break;
                };
                for member_id in &owner.members {
                    if let Some(member) = semantic.symbol_table.get_symbol(*member_id)
                        && (member.is_static || member.is_const)
                        && !is_internal_synthetic_symbol(&member.name)
                        && is_member_visible_from(
                            &semantic.symbol_table,
                            snapshot,
                            member,
                            owner,
                            owner.span.start as usize,
                        )
                        && seen_names.insert(member.name.clone())
                    {
                        let mut item = make_symbol_completion_item(workspace, snapshot, member);
                        item.sort_text = Some(format!("0_{}", member.name));
                        items.push(item);
                    }
                }
                current_id = owner.parent_symbol;
            }
            let lower_partial = partial_member_prefix.to_ascii_lowercase();
            if !lower_partial.is_empty() {
                items.retain(|item| item.label.to_ascii_lowercase().starts_with(&lower_partial));
            }
            return;
        }
    }

    // Case 2: Enum receiver
    for symbol in &semantic.symbol_table.symbols {
        if (symbol.name == receiver_expr || symbol.fully_qualified_name == receiver_expr)
            && let Type::Enum { symbol_name, .. } = &symbol.symbol_type
            && (symbol.name == *symbol_name || symbol.fully_qualified_name == *symbol_name)
        {
            for member_id in &symbol.members {
                if let Some(member) = semantic.symbol_table.get_symbol(*member_id) {
                    items.push(CompletionItem {
                        label: member.name.clone(),
                        kind: Some(CompletionItemKind::ENUM_MEMBER),
                        detail: Some(format!("enum variant {}::{}", symbol.name, member.name)),
                        sort_text: Some(format!("0_{}", member.name)),
                        ..Default::default()
                    });
                }
            }
            let lower_partial = partial_member_prefix.to_ascii_lowercase();
            if !lower_partial.is_empty() {
                items.retain(|item| item.label.to_ascii_lowercase().starts_with(&lower_partial));
            }
            return;
        }
    }

    // Case 3: Package namespace receiver
    let normalized_namespace = receiver_expr.replace("::", ".");
    let root_package = normalized_namespace
        .split('.')
        .next()
        .unwrap_or(&normalized_namespace);
    let package_index = workspace.resolve_package_index(root_package);

    let child_prefix = format!("{normalized_namespace}.");
    let mut suggested_subpackages = std::collections::HashSet::new();
    for namespace_path in &package_index.namespaces {
        if let Some(sub_path) = namespace_path.strip_prefix(&child_prefix) {
            let immediate_child = sub_path.split('.').next().unwrap_or(sub_path);
            if suggested_subpackages.insert(immediate_child.to_string()) {
                items.push(CompletionItem {
                    label: immediate_child.to_string(),
                    kind: Some(CompletionItemKind::MODULE),
                    detail: Some(format!("namespace {receiver_expr}::{immediate_child}")),
                    sort_text: Some(format!("0_{immediate_child}")),
                    ..Default::default()
                });
            }
        }
    }

    if let Some(symbol_list) = package_index
        .symbols_by_namespace
        .get(&normalized_namespace)
    {
        for (symbol_name, symbol_kind, detail_signature) in symbol_list {
            items.push(CompletionItem {
                label: symbol_name.clone(),
                kind: Some(*symbol_kind),
                detail: Some(detail_signature.clone()),
                sort_text: Some(format!("1_{symbol_name}")),
                ..Default::default()
            });
        }
    }

    let qualified_prefix = format!("{receiver_expr}::");
    for symbol in &semantic.symbol_table.symbols {
        if symbol.source_id != snapshot.source_id && !symbol.is_public() {
            continue;
        }
        if symbol.fully_qualified_name.starts_with(&qualified_prefix) {
            let remaining = &symbol.fully_qualified_name[qualified_prefix.len()..];
            if !remaining.contains("::")
                && !remaining.is_empty()
                && !is_internal_synthetic_symbol(remaining)
                && !is_internal_synthetic_symbol(&symbol.name)
            {
                let mut item = make_symbol_completion_item(workspace, snapshot, symbol);
                item.sort_text = Some(format!("1_{remaining}"));
                items.push(item);
            }
        }
    }

    let lower_partial = partial_member_prefix.to_ascii_lowercase();
    if !lower_partial.is_empty() {
        items.retain(|item| item.label.to_ascii_lowercase().starts_with(&lower_partial));
    }
}

fn is_symbol_valid_in_bare_completion(
    symbol: &SymbolEntry,
    snapshot: &AnalysisSnapshot,
    symbol_table: &solix_compilation::phases::binder::symbols::SymbolTable,
    cursor_offset: usize,
) -> bool {
    if is_internal_synthetic_symbol(&symbol.name) {
        return false;
    }

    // Enum variants (e.g. Color::WHITE) must never appear in bare identifier completion.
    if let Some(parent_id) = symbol.parent_symbol
        && let Some(parent_symbol) = symbol_table.get_symbol(parent_id)
        && matches!(parent_symbol.symbol_type, Type::Enum { .. })
    {
        return false;
    }

    // Classes, interfaces, and enums use `parent_symbol` for inheritance, NOT lexical scope.
    if matches!(
        symbol.symbol_type,
        Type::Class { .. } | Type::Interface { .. } | Type::Enum { .. }
    ) {
        return symbol.source_id == snapshot.source_id || symbol.is_public();
    }

    let offset_u32 = cursor_offset as u32;
    if let Some(local_entry) = symbol_table
        .local_symbols
        .iter()
        .find(|local| local.symbol_id == symbol.id)
    {
        return local_entry.source_id == snapshot.source_id
            && local_entry.scope_span.start <= offset_u32
            && offset_u32 <= local_entry.scope_span.end;
    }

    if let Some(parent_id) = symbol.parent_symbol {
        let Some(parent_symbol) = symbol_table.get_symbol(parent_id) else {
            return false;
        };

        // Enum variants (e.g. Color::WHITE) must never appear in bare identifier completion.
        if matches!(parent_symbol.symbol_type, Type::Enum { .. }) {
            return false;
        }

        // Class/interface members and local variables must only appear when inside their enclosing scope.
        if symbol.source_id != snapshot.source_id {
            return false;
        }

        if parent_symbol.span.end > parent_symbol.span.start
            && (offset_u32 < parent_symbol.span.start || offset_u32 > parent_symbol.span.end)
        {
            return false;
        }
    } else if symbol.source_id != snapshot.source_id && !symbol.is_public() {
        return false;
    }

    true
}

fn handle_general_completion(
    workspace: &WorkspaceManager,
    snapshot: &AnalysisSnapshot,
    line_prefix: &str,
    cursor_offset: usize,
    items: &mut Vec<CompletionItem>,
) {
    let trimmed = line_prefix.trim_start();
    let is_new_context = trimmed.ends_with("new ")
        || trimmed
            .rsplit_once("new ")
            .is_some_and(|(_, after)| after.chars().all(|ch| ch.is_alphanumeric() || ch == '_'));

    // Contextual keywords
    if trimmed.starts_with("package ") {
        items.push(CompletionItem {
            label: "main;".to_string(),
            kind: Some(CompletionItemKind::MODULE),
            detail: Some("Main package declaration".to_string()),
            ..Default::default()
        });
        return;
    }

    if trimmed.starts_with("import ") || trimmed.starts_with("extern import ") {
        items.push(CompletionItem {
            label: "solix.io.Console;".to_string(),
            kind: Some(CompletionItemKind::MODULE),
            detail: Some("Standard console I/O".to_string()),
            ..Default::default()
        });
        for other_snap in workspace.all_snapshots() {
            if let Some(ast) = &other_snap.ast {
                for decl in &ast.declarations {
                    if let Declaration::Class(class_decl) = decl {
                        let name = get_span_text(&other_snap.source_text, class_decl.name_span);
                        items.push(CompletionItem {
                            label: format!("{name};"),
                            kind: Some(CompletionItemKind::CLASS),
                            detail: Some(format!("Import {name}")),
                            ..Default::default()
                        });
                    }
                }
            }
        }
        return;
    }

    // Add local variables, parameters, and declared symbols in scope
    if let Some(semantic) = &snapshot.last_good_semantic {
        for symbol in &semantic.symbol_table.symbols {
            if is_symbol_valid_in_bare_completion(
                symbol,
                snapshot,
                &semantic.symbol_table,
                cursor_offset,
            ) {
                if is_new_context && matches!(symbol.symbol_type, Type::Class { .. }) {
                    let mut ctor_item = make_symbol_completion_item(workspace, snapshot, symbol);
                    ctor_item.kind = Some(CompletionItemKind::CONSTRUCTOR);
                    ctor_item.insert_text = Some(format!("{}($0)", symbol.name));
                    ctor_item.insert_text_format = Some(InsertTextFormat::SNIPPET);
                    ctor_item.sort_text = Some(format!("0_{}", symbol.name));
                    items.push(ctor_item);
                } else {
                    items.push(make_symbol_completion_item(workspace, snapshot, symbol));
                }
            }
        }
    }

    // Add Solix keywords
    for keyword in DECLARATION_KEYWORDS {
        items.push(CompletionItem {
            label: (*keyword).to_string(),
            kind: Some(CompletionItemKind::KEYWORD),
            ..Default::default()
        });
    }

    for keyword in CONTROL_FLOW_KEYWORDS {
        items.push(CompletionItem {
            label: (*keyword).to_string(),
            kind: Some(CompletionItemKind::KEYWORD),
            ..Default::default()
        });
    }

    for modifier in MODIFIER_KEYWORDS {
        items.push(CompletionItem {
            label: (*modifier).to_string(),
            kind: Some(CompletionItemKind::KEYWORD),
            ..Default::default()
        });
    }

    for primitive in PRIMITIVE_TYPES {
        items.push(CompletionItem {
            label: (*primitive).to_string(),
            kind: Some(CompletionItemKind::TYPE_PARAMETER),
            ..Default::default()
        });
    }
}

fn make_symbol_completion_item(
    workspace: &WorkspaceManager,
    snapshot: &AnalysisSnapshot,
    symbol: &SymbolEntry,
) -> CompletionItem {
    let (item_kind, detail, label_details) = match &symbol.symbol_type {
        Type::FunctionPointer {
            return_type,
            parameter_types,
        } => {
            let parameter_strings = parameter_types
                .iter()
                .enumerate()
                .map(|(param_index, param_type)| {
                    if let Some(param_name) = symbol.parameter_names.get(param_index)
                        && !param_name.is_empty()
                    {
                        format!("{param_type} {param_name}")
                    } else {
                        param_type.to_string()
                    }
                })
                .collect::<Vec<String>>()
                .join(", ");
            (
                CompletionItemKind::METHOD,
                Some(symbol.to_signature_string()),
                Some(CompletionItemLabelDetails {
                    detail: Some(format!("({parameter_strings})")),
                    description: Some(return_type.to_string()),
                }),
            )
        }
        Type::Class { .. } => (
            CompletionItemKind::CLASS,
            Some(format!("class {}", symbol.name)),
            None,
        ),
        Type::Interface { .. } => (
            CompletionItemKind::INTERFACE,
            Some(format!("interface {}", symbol.name)),
            None,
        ),
        Type::Enum { .. } => (
            CompletionItemKind::ENUM,
            Some(format!("enum {}", symbol.name)),
            None,
        ),
        _ => (
            CompletionItemKind::FIELD,
            Some(format!("{} {}", symbol.symbol_type, symbol.name)),
            Some(CompletionItemLabelDetails {
                detail: None,
                description: Some(symbol.symbol_type.to_string()),
            }),
        ),
    };

    let documentation = snapshot
        .extract_doc_comment_for_symbol(workspace, symbol.source_id, symbol.span)
        .map(|doc_text| {
            Documentation::MarkupContent(MarkupContent {
                kind: MarkupKind::Markdown,
                value: doc_text,
            })
        });

    CompletionItem {
        label: symbol.name.clone(),
        kind: Some(item_kind),
        detail,
        label_details,
        documentation,
        data: Some(serde_json::json!({ "uri": snapshot.uri.as_str() })),
        ..Default::default()
    }
}

fn clamp_to_char_boundary(source_text: &str, mut byte_offset: usize) -> usize {
    if byte_offset >= source_text.len() {
        return source_text.len();
    }
    while byte_offset > 0 && !source_text.is_char_boundary(byte_offset) {
        byte_offset -= 1;
    }
    byte_offset
}

fn get_line_prefix(source_text: &str, offset: usize) -> &str {
    let clamped_offset = clamp_to_char_boundary(source_text, offset.min(source_text.len()));
    let prefix_str = &source_text[..clamped_offset];
    let last_newline = prefix_str.rfind('\n').map_or(0, |idx| idx + 1);
    let safe_start = clamp_to_char_boundary(prefix_str, last_newline);
    &prefix_str[safe_start..]
}

fn get_line_suffix(source_text: &str, offset: usize) -> &str {
    let clamped_offset = clamp_to_char_boundary(source_text, offset.min(source_text.len()));
    let suffix_str = &source_text[clamped_offset..];
    let next_newline = suffix_str.find('\n').unwrap_or(suffix_str.len());
    let safe_end = clamp_to_char_boundary(suffix_str, next_newline);
    &suffix_str[..safe_end]
}

fn handle_import_completion(
    workspace: &WorkspaceManager,
    snapshot: &AnalysisSnapshot,
    import_path_prefix: &str,
    has_trailing_semicolon: bool,
    items: &mut Vec<CompletionItem>,
) {
    let clean_path_prefix = import_path_prefix.trim_start();

    if let Some(last_dot_index) = clean_path_prefix.rfind('.') {
        // Inner segment or subpackage completion (e.g. "solix." or "solix.io." or "solix.io.C")
        let parent_namespace = clean_path_prefix[..last_dot_index].trim();
        let current_query = clean_path_prefix[last_dot_index + 1..].trim();

        let root_package_name = parent_namespace
            .split('.')
            .next()
            .unwrap_or(parent_namespace);
        let package_index = workspace.resolve_package_index(root_package_name);

        // 1. Suggest immediate child namespaces
        let mut suggested_subpackages = std::collections::HashSet::new();
        let child_prefix = format!("{parent_namespace}.");
        for namespace_path in &package_index.namespaces {
            if let Some(sub_path) = namespace_path.strip_prefix(&child_prefix) {
                let immediate_child = sub_path.split('.').next().unwrap_or(sub_path);
                if (current_query.is_empty() || immediate_child.starts_with(current_query))
                    && suggested_subpackages.insert(immediate_child.to_string())
                {
                    items.push(CompletionItem {
                        label: immediate_child.to_string(),
                        kind: Some(CompletionItemKind::MODULE),
                        detail: Some(format!("namespace {parent_namespace}.{immediate_child}")),
                        insert_text: Some(immediate_child.to_string()),
                        ..Default::default()
                    });
                }
            }
        }

        // 2. Suggest public symbols in parent_namespace
        if let Some(symbol_list) = package_index.symbols_by_namespace.get(parent_namespace) {
            for (symbol_name, symbol_kind, detail_signature) in symbol_list {
                if current_query.is_empty() || symbol_name.starts_with(current_query) {
                    let insertion_text = if has_trailing_semicolon {
                        symbol_name.clone()
                    } else {
                        format!("{symbol_name};")
                    };
                    items.push(CompletionItem {
                        label: symbol_name.clone(),
                        kind: Some(*symbol_kind),
                        detail: Some(detail_signature.clone()),
                        insert_text: Some(insertion_text),
                        ..Default::default()
                    });
                }
            }
        }

        // 3. Suggest wildcard '*'
        if current_query.is_empty() || "*".starts_with(current_query) {
            let wildcard_insertion = if has_trailing_semicolon {
                "*".to_string()
            } else {
                "*;".to_string()
            };
            items.push(CompletionItem {
                label: "*".to_string(),
                kind: Some(CompletionItemKind::KEYWORD),
                detail: Some(format!("Import all symbols from {parent_namespace}")),
                insert_text: Some(wildcard_insertion),
                ..Default::default()
            });
        }
    } else {
        // Root segment completion (e.g. "import " or "import sol")
        let current_query = clean_path_prefix.trim();
        let mut package_candidates = Vec::new();

        if let Some(solver) = workspace.solver() {
            package_candidates.extend(solver.list_packages());
        }

        for workspace_snapshot in workspace.all_snapshots() {
            if let Some(ast) = &workspace_snapshot.ast
                && let Some(package_statement) = &ast.package
                && let Some(first_span) = package_statement.path.first()
            {
                let text = get_span_text(&workspace_snapshot.source_text, *first_span);
                if !text.is_empty() {
                    package_candidates.push(text.to_string());
                }
            }
        }

        if let Some(manifest) = workspace.project_manifest_for_uri(&snapshot.uri) {
            if !manifest.configuration.name.is_empty() {
                package_candidates.push(manifest.configuration.name.clone());
            }
            for dep in manifest.resolved_dependencies() {
                if !dep.package_name.is_empty() {
                    package_candidates.push(dep.package_name);
                }
            }
        }

        let mut seen_packages = std::collections::HashSet::new();
        package_candidates.retain(|candidate| seen_packages.insert(candidate.clone()));
        package_candidates.sort();

        for candidate_name in package_candidates {
            if current_query.is_empty() || candidate_name.starts_with(current_query) {
                items.push(CompletionItem {
                    label: candidate_name.clone(),
                    kind: Some(CompletionItemKind::MODULE),
                    detail: Some(format!("Package {candidate_name}")),
                    insert_text: Some(candidate_name),
                    ..Default::default()
                });
            }
        }
    }
}

fn get_span_text(source: &str, span: Span) -> &str {
    let start_offset = span.start as usize;
    let end_offset = span.end as usize;
    if start_offset <= end_offset
        && end_offset <= source.len()
        && source.is_char_boundary(start_offset)
        && source.is_char_boundary(end_offset)
    {
        &source[start_offset..end_offset]
    } else {
        ""
    }
}
