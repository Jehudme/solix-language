//! Non-fatal static analysis pass emitting `W01xx`–`W04xx` compiler warnings.
//!
//! Intentionally excludes `shadowed_variable` and all attribute-related checks.

#![forbid(unsafe_code)]

use crate::diagnostics::{CompilationWarning, LocatedWarning};
use crate::phases::binder::layout::ClassLayout;
use crate::phases::binder::symbols::{SymbolId, SymbolTable};
use crate::phases::lexing::{Span, TokenKind};
use crate::phases::parser::statements::control_flow::{
    BlockStatement, CatchClause, ForStatement, IfStatement, SwitchStatement, TryStatement,
    VariableDeclarationStatement,
};
use crate::phases::parser::statements::declarations::{
    ClassDeclaration, ClassMember, Declaration, DestructorDeclaration, FieldDeclaration,
    MethodDeclaration, Modifier, Parameter,
};
use crate::phases::parser::statements::expressions::{Expression, LambdaBody, LiteralValue};
use crate::phases::parser::statements::types::TypeAnnotation;
use crate::phases::parser::statements::{ProgramAst, Statement};
use solix_common::{PrimitiveKind, Type};
use std::collections::{HashMap, HashSet};

/// Instance size threshold above which `W0309` (`large_class_layout`) fires.
pub const LARGE_CLASS_LAYOUT_THRESHOLD_BYTES: usize = 256;
/// Inheritance depth threshold above which `W0312` (`deep_inheritance`) fires.
pub const DEEP_INHERITANCE_THRESHOLD: usize = 6;
/// Parameter count threshold above which `W0313` (`excessive_parameters`) fires.
pub const EXCESSIVE_PARAMETERS_THRESHOLD: usize = 8;

fn span_text(source: &str, span: Span) -> &str {
    let start = span.start as usize;
    let end = span.end as usize;
    if start <= end && end <= source.len() {
        &source[start..end]
    } else {
        ""
    }
}

fn is_ignored_name(name: &str) -> bool {
    name.is_empty() || name.starts_with('_')
}

fn is_string_type(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Class { symbol_name, .. }
            if symbol_name == "string"
                || symbol_name == "std.string"
                || symbol_name == "std::string"
    )
}

fn is_float_type(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Primitive(PrimitiveKind::Float32 | PrimitiveKind::Float64)
    )
}

fn is_integer_type(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Primitive(
            PrimitiveKind::Int8
                | PrimitiveKind::Int16
                | PrimitiveKind::Int32
                | PrimitiveKind::Int64
                | PrimitiveKind::UInt8
                | PrimitiveKind::UInt16
                | PrimitiveKind::UInt32
                | PrimitiveKind::UInt64
        )
    )
}

fn primitive_bit_width(kind: PrimitiveKind) -> Option<u8> {
    match kind {
        PrimitiveKind::Int8 | PrimitiveKind::UInt8 => Some(8),
        PrimitiveKind::Int16 | PrimitiveKind::UInt16 => Some(16),
        PrimitiveKind::Int32 | PrimitiveKind::UInt32 | PrimitiveKind::Float32 => Some(32),
        PrimitiveKind::Int64 | PrimitiveKind::UInt64 | PrimitiveKind::Float64 => Some(64),
        _ => None,
    }
}

fn is_narrowing_cast(source_ty: &Type, target_ty: &Type) -> bool {
    match (source_ty, target_ty) {
        (Type::Primitive(src_kind), Type::Primitive(dst_kind)) => {
            if matches!(src_kind, PrimitiveKind::Float32 | PrimitiveKind::Float64)
                && is_integer_type(target_ty)
            {
                return true;
            }
            match (
                primitive_bit_width(*src_kind),
                primitive_bit_width(*dst_kind),
            ) {
                (Some(src_bits), Some(dst_bits)) => dst_bits < src_bits,
                _ => false,
            }
        }
        _ => false,
    }
}

fn is_reference_type_annotation(ty: &TypeAnnotation, source: &str) -> bool {
    let raw = span_text(source, ty.span()).trim();
    if raw.contains('[') {
        return true;
    }
    !matches!(
        raw,
        "bool"
            | "char"
            | "int8"
            | "int16"
            | "int32"
            | "int64"
            | "uint8"
            | "uint16"
            | "uint32"
            | "uint64"
            | "float32"
            | "float64"
            | "void"
    )
}

fn type_annotation_base_name(ty: &TypeAnnotation, source: &str) -> Option<String> {
    let raw = span_text(source, ty.span()).trim();
    if raw.is_empty() || raw.contains('[') {
        return None;
    }
    let base = raw.split('<').next().unwrap_or(raw).trim();
    if is_reference_type_annotation(ty, source) && base != "string" {
        Some(base.replace('.', "::"))
    } else {
        None
    }
}

fn package_prefix(program_ast: &ProgramAst, source_text: &str) -> String {
    program_ast
        .package
        .as_ref()
        .map(|pkg| {
            pkg.path
                .iter()
                .map(|seg| span_text(source_text, *seg))
                .filter(|seg| !seg.is_empty())
                .collect::<Vec<_>>()
                .join("::")
        })
        .unwrap_or_default()
}

fn qualify_name(pkg: &str, name: &str) -> String {
    if pkg.is_empty() {
        name.to_string()
    } else {
        format!("{pkg}::{name}")
    }
}

/// Runs all non-fatal static warning checks across non-external ASTs.
pub fn analyze_warnings(
    asts: &[Option<ProgramAst>],
    sources: &[String],
    external_source_ids: &HashSet<u16>,
    symbol_table: &SymbolTable,
    layouts: &HashMap<SymbolId, ClassLayout>,
    node_types: &HashMap<Span, Type>,
) -> Vec<LocatedWarning> {
    let mut warnings = Vec::new();
    let class_graph =
        build_class_metadata(asts, sources, external_source_ids, symbol_table, layouts);
    let cyclic_classes = detect_cyclic_classes(&class_graph.strong_refs);

    for (source_idx, ast_opt) in asts.iter().enumerate() {
        let Ok(source_id) = u16::try_from(source_idx) else {
            break;
        };
        if external_source_ids.contains(&source_id) {
            continue;
        }
        let Some(program_ast) = ast_opt else {
            continue;
        };
        let source_text = sources.get(source_idx).map_or("", String::as_str);
        let file_pkg = package_prefix(program_ast, source_text);
        if file_pkg == "solix::core" && source_text.contains("public abstract class Attribute") {
            continue;
        }

        check_imports(program_ast, source_id, source_text, &mut warnings);

        for decl in &program_ast.declarations {
            match decl {
                Declaration::Class(class_decl) => {
                    check_class(
                        class_decl,
                        source_id,
                        source_text,
                        &file_pkg,
                        symbol_table,
                        layouts,
                        node_types,
                        &class_graph,
                        &cyclic_classes,
                        &mut warnings,
                    );
                }
                Declaration::Method(method_decl) => {
                    check_callable(
                        method_decl,
                        None,
                        &class_graph,
                        source_id,
                        source_text,
                        node_types,
                        &mut warnings,
                    );
                }
                Declaration::Field(field_decl) => {
                    check_static_field(field_decl, source_id, source_text, &mut warnings);
                }
                Declaration::Interface(_)
                | Declaration::Enum(_)
                | Declaration::Constructor(_)
                | Declaration::Destructor(_)
                | Declaration::Operator(_) => {}
            }
        }
    }

    warnings
}

#[derive(Default)]
struct ClassMetaIndex {
    /// `class_fqn -> base_class_name (raw or qualified)`
    base_class: HashMap<String, String>,
    /// `class_fqn -> set of virtual method names`
    virtual_methods: HashMap<String, HashSet<String>>,
    /// `class_fqn -> list of strong reference target class names`
    strong_refs: HashMap<String, Vec<String>>,
    /// `class_short -> class_fqn`
    short_to_fqn: HashMap<String, String>,
}

fn build_class_metadata(
    asts: &[Option<ProgramAst>],
    sources: &[String],
    external_source_ids: &HashSet<u16>,
    _symbol_table: &SymbolTable,
    _layouts: &HashMap<SymbolId, ClassLayout>,
) -> ClassMetaIndex {
    let mut index = ClassMetaIndex::default();
    for (source_idx, ast_opt) in asts.iter().enumerate() {
        let Ok(source_id) = u16::try_from(source_idx) else {
            break;
        };
        let Some(program_ast) = ast_opt else {
            continue;
        };
        let source_text = sources.get(source_idx).map_or("", String::as_str);
        let file_pkg = package_prefix(program_ast, source_text);
        for decl in &program_ast.declarations {
            if let Declaration::Class(cls) = decl {
                let name = span_text(source_text, cls.name_span).to_string();
                let fqn = qualify_name(&file_pkg, &name);
                index
                    .short_to_fqn
                    .entry(name)
                    .or_insert_with(|| fqn.clone());
                if let Some(base_ty) = &cls.super_class
                    && let Some(base_name) = type_annotation_base_name(base_ty, source_text)
                {
                    index.base_class.insert(fqn.clone(), base_name);
                }
                let vmethods = index.virtual_methods.entry(fqn.clone()).or_default();
                let mut refs = Vec::new();
                for member in &cls.members {
                    match member {
                        ClassMember::Method(method_decl)
                            if method_decl.modifiers.contains(&Modifier::Virtual)
                                || method_decl.modifiers.contains(&Modifier::Abstract) =>
                        {
                            vmethods
                                .insert(span_text(source_text, method_decl.name_span).to_string());
                        }
                        ClassMember::Field(field_decl)
                            if !external_source_ids.contains(&source_id)
                                && !field_decl.modifiers.contains(&Modifier::Static)
                                && !field_decl.modifiers.contains(&Modifier::Weak) =>
                        {
                            if let Some(target) =
                                type_annotation_base_name(&field_decl.field_type, source_text)
                            {
                                refs.push(target);
                            }
                        }
                        _ => {}
                    }
                }
                if !refs.is_empty() {
                    index.strong_refs.insert(fqn, refs);
                }
            }
        }
    }
    index
}

fn resolve_class_key(index: &ClassMetaIndex, raw_name: &str) -> Option<String> {
    if index.base_class.contains_key(raw_name)
        || index.virtual_methods.contains_key(raw_name)
        || index.strong_refs.contains_key(raw_name)
    {
        return Some(raw_name.to_string());
    }
    index.short_to_fqn.get(raw_name).cloned()
}

fn detect_cyclic_classes(strong_refs: &HashMap<String, Vec<String>>) -> HashSet<String> {
    let mut cyclic = HashSet::new();
    let mut short_map: HashMap<&str, &str> = HashMap::new();
    for fqn in strong_refs.keys() {
        let short = fqn.rsplit("::").next().unwrap_or(fqn.as_str());
        short_map.insert(short, fqn.as_str());
    }
    for start in strong_refs.keys() {
        let mut stack = Vec::new();
        let mut seen = HashSet::new();
        if let Some(targets) = strong_refs.get(start) {
            for target in targets {
                let resolved = if strong_refs.contains_key(target) {
                    Some(target.as_str())
                } else {
                    short_map.get(target.as_str()).copied()
                };
                if let Some(node) = resolved {
                    stack.push(node);
                }
            }
        }
        while let Some(curr) = stack.pop() {
            if curr == start.as_str() {
                cyclic.insert(start.clone());
                break;
            }
            if !seen.insert(curr) {
                continue;
            }
            if let Some(next_targets) = strong_refs.get(curr) {
                for next in next_targets {
                    let resolved = if strong_refs.contains_key(next) {
                        Some(next.as_str())
                    } else {
                        short_map.get(next.as_str()).copied()
                    };
                    if let Some(node) = resolved {
                        stack.push(node);
                    }
                }
            }
        }
    }
    cyclic
}

fn check_imports(
    program_ast: &ProgramAst,
    source_id: u16,
    source_text: &str,
    warnings: &mut Vec<LocatedWarning>,
) {
    let mut seen_paths: HashSet<String> = HashSet::new();
    let mut used_idents: HashSet<String> = HashSet::new();
    for decl in &program_ast.declarations {
        collect_used_identifiers_in_decl(decl, source_text, &mut used_idents);
    }
    for alias_stmt in &program_ast.aliases {
        collect_used_identifiers_in_type(&alias_stmt.target_type, source_text, &mut used_idents);
    }

    for import_stmt in &program_ast.imports {
        let path = import_stmt
            .path
            .iter()
            .map(|seg| span_text(source_text, *seg))
            .collect::<Vec<_>>()
            .join("::");
        let full_key = if import_stmt.is_wildcard {
            format!("{path}::*")
        } else {
            path.clone()
        };
        if !seen_paths.insert(full_key) {
            warnings.push(LocatedWarning::new(
                source_id,
                CompilationWarning::DuplicateImport {
                    import_path: path.clone(),
                    span: import_stmt.span.to_source_span(),
                },
            ));
            continue;
        }
        if import_stmt.is_wildcard {
            continue;
        }
        let local_name = import_stmt
            .alias
            .map(|span| span_text(source_text, span))
            .or_else(|| {
                import_stmt
                    .path
                    .last()
                    .map(|span| span_text(source_text, *span))
            })
            .unwrap_or("");
        if !local_name.is_empty() && !used_idents.contains(local_name) {
            warnings.push(LocatedWarning::new(
                source_id,
                CompilationWarning::UnusedImport {
                    import_path: path,
                    span: import_stmt.span.to_source_span(),
                },
            ));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn check_class(
    class_decl: &ClassDeclaration,
    source_id: u16,
    source_text: &str,
    file_pkg: &str,
    symbol_table: &SymbolTable,
    layouts: &HashMap<SymbolId, ClassLayout>,
    node_types: &HashMap<Span, Type>,
    class_graph: &ClassMetaIndex,
    cyclic_classes: &HashSet<String>,
    warnings: &mut Vec<LocatedWarning>,
) {
    let class_name = span_text(source_text, class_decl.name_span).to_string();
    let class_fqn = qualify_name(file_pkg, &class_name);

    // W0309: Large class layout
    let layout_opt = class_decl
        .resolved_symbol_id
        .map(SymbolId)
        .or_else(|| symbol_table.global_names.get(&class_fqn).copied())
        .and_then(|sym_id| layouts.get(&sym_id));
    if let Some(layout) = layout_opt
        && layout.instance_size_bytes > LARGE_CLASS_LAYOUT_THRESHOLD_BYTES
    {
        warnings.push(LocatedWarning::new(
            source_id,
            CompilationWarning::LargeClassLayout {
                class_name: class_name.clone(),
                instance_size: layout.instance_size_bytes,
                threshold: LARGE_CLASS_LAYOUT_THRESHOLD_BYTES,
                span: class_decl.name_span.to_source_span(),
            },
        ));
    }

    // W0312: Deep inheritance
    let mut depth = 0usize;
    let mut visited = HashSet::new();
    let mut curr_key = class_fqn.clone();
    while let Some(base_raw) = class_graph.base_class.get(&curr_key) {
        if !visited.insert(curr_key.clone()) {
            break;
        }
        depth += 1;
        if let Some(next_key) = resolve_class_key(class_graph, base_raw) {
            curr_key = next_key;
        } else {
            break;
        }
    }
    if depth > DEEP_INHERITANCE_THRESHOLD {
        warnings.push(LocatedWarning::new(
            source_id,
            CompilationWarning::DeepInheritance {
                class_name: class_name.clone(),
                depth,
                threshold: DEEP_INHERITANCE_THRESHOLD,
                span: class_decl.name_span.to_source_span(),
            },
        ));
    }

    // Gather all identifiers read inside this class for unused private field/method checks.
    let mut class_read_idents: HashSet<String> = HashSet::new();
    let mut class_called_names: HashSet<String> = HashSet::new();
    for member in &class_decl.members {
        match member {
            ClassMember::Method(method_decl) => {
                if let Some(body) = &method_decl.body {
                    collect_member_usage_in_block(
                        body,
                        source_text,
                        &mut class_read_idents,
                        &mut class_called_names,
                    );
                }
            }
            ClassMember::Constructor(ctor_decl) => {
                collect_member_usage_in_block(
                    &ctor_decl.body,
                    source_text,
                    &mut class_read_idents,
                    &mut class_called_names,
                );
            }
            ClassMember::Destructor(dtor_decl) => {
                collect_member_usage_in_block(
                    &dtor_decl.body,
                    source_text,
                    &mut class_read_idents,
                    &mut class_called_names,
                );
            }
            ClassMember::Operator(op_decl) => {
                collect_member_usage_in_block(
                    &op_decl.body,
                    source_text,
                    &mut class_read_idents,
                    &mut class_called_names,
                );
            }
            ClassMember::Field(field_decl) => {
                if let Some(init) = &field_decl.initializer {
                    collect_member_usage_in_expr(
                        init,
                        source_text,
                        &mut class_read_idents,
                        &mut class_called_names,
                    );
                }
            }
            ClassMember::Class(_) | ClassMember::Interface(_) | ClassMember::Enum(_) => {}
        }
    }

    // Collect base virtual methods for W0203.
    let mut base_virtual_methods = HashSet::new();
    let mut walk_key = class_fqn.clone();
    let mut walk_visited = HashSet::new();
    while let Some(base_raw) = class_graph.base_class.get(&walk_key) {
        if !walk_visited.insert(walk_key.clone()) {
            break;
        }
        if let Some(next_key) = resolve_class_key(class_graph, base_raw) {
            if let Some(vmethods) = class_graph.virtual_methods.get(&next_key) {
                for vname in vmethods {
                    base_virtual_methods.insert(vname.clone());
                }
            }
            walk_key = next_key;
        } else {
            break;
        }
    }

    let mut reported_cycle = false;
    for member in &class_decl.members {
        match member {
            ClassMember::Field(field_decl) => {
                let field_name = span_text(source_text, field_decl.name_span).to_string();
                if field_decl.modifiers.contains(&Modifier::Static) {
                    check_static_field(field_decl, source_id, source_text, warnings);
                }
                if field_decl.modifiers.contains(&Modifier::Private)
                    && !is_ignored_name(&field_name)
                    && !class_read_idents.contains(&field_name)
                {
                    warnings.push(LocatedWarning::new(
                        source_id,
                        CompilationWarning::UnusedPrivateField {
                            class_name: class_name.clone(),
                            field_name: field_name.clone(),
                            span: field_decl.name_span.to_source_span(),
                        },
                    ));
                }
                // W0307: Potential ARC cycle
                if !reported_cycle
                    && !field_decl.modifiers.contains(&Modifier::Static)
                    && !field_decl.modifiers.contains(&Modifier::Weak)
                    && cyclic_classes.contains(&class_fqn)
                    && let Some(target) =
                        type_annotation_base_name(&field_decl.field_type, source_text)
                {
                    let target_resolved = resolve_class_key(class_graph, &target).unwrap_or(target);
                    if cyclic_classes.contains(&target_resolved) {
                        reported_cycle = true;
                        warnings.push(LocatedWarning::new(
                            source_id,
                            CompilationWarning::PotentialArcCycle {
                                class_name: class_name.clone(),
                                target_class: target_resolved,
                                span: field_decl.span.to_source_span(),
                            },
                        ));
                    }
                }
                // W0401: Weak field on acyclic class
                if field_decl.modifiers.contains(&Modifier::Weak)
                    && !cyclic_classes.contains(&class_fqn)
                {
                    warnings.push(LocatedWarning::new(
                        source_id,
                        CompilationWarning::WeakFieldUnusedOrRedundant {
                            class_name: class_name.clone(),
                            field_name,
                            span: field_decl.span.to_source_span(),
                        },
                    ));
                }
            }
            ClassMember::Method(method_decl) => {
                let method_name = span_text(source_text, method_decl.name_span).to_string();
                if method_decl.modifiers.contains(&Modifier::Private)
                    && !is_ignored_name(&method_name)
                    && !class_called_names.contains(&method_name)
                    && !class_read_idents.contains(&method_name)
                {
                    warnings.push(LocatedWarning::new(
                        source_id,
                        CompilationWarning::UnusedPrivateMethod {
                            class_name: class_name.clone(),
                            method_name: method_name.clone(),
                            span: method_decl.name_span.to_source_span(),
                        },
                    ));
                }
                if !method_decl.modifiers.contains(&Modifier::Static)
                    && !method_decl.modifiers.contains(&Modifier::Override)
                    && base_virtual_methods.contains(&method_name)
                {
                    warnings.push(LocatedWarning::new(
                        source_id,
                        CompilationWarning::MissingOverride {
                            method_name,
                            span: method_decl.name_span.to_source_span(),
                        },
                    ));
                }
                check_callable(
                    method_decl,
                    Some(&class_fqn),
                    class_graph,
                    source_id,
                    source_text,
                    node_types,
                    warnings,
                );
            }
            ClassMember::Constructor(ctor_decl) => {
                if ctor_decl.parameters.len() > EXCESSIVE_PARAMETERS_THRESHOLD {
                    warnings.push(LocatedWarning::new(
                        source_id,
                        CompilationWarning::ExcessiveParameters {
                            name: format!("{class_name}::constructor"),
                            param_count: ctor_decl.parameters.len(),
                            threshold: EXCESSIVE_PARAMETERS_THRESHOLD,
                            span: ctor_decl.span.to_source_span(),
                        },
                    ));
                }
                check_body_and_params(
                    &ctor_decl.parameters,
                    &ctor_decl.body,
                    None,
                    false,
                    class_graph,
                    source_id,
                    source_text,
                    node_types,
                    warnings,
                );
            }
            ClassMember::Destructor(dtor_decl) => {
                check_destructor(dtor_decl, &class_name, source_id, warnings);
            }
            ClassMember::Operator(op_decl) => {
                check_body_and_params(
                    &op_decl.parameters,
                    &op_decl.body,
                    None,
                    false,
                    class_graph,
                    source_id,
                    source_text,
                    node_types,
                    warnings,
                );
            }
            ClassMember::Class(_) | ClassMember::Interface(_) | ClassMember::Enum(_) => {}
        }
    }
}

fn check_static_field(
    field_decl: &FieldDeclaration,
    source_id: u16,
    source_text: &str,
    warnings: &mut Vec<LocatedWarning>,
) {
    let field_name = span_text(source_text, field_decl.name_span).to_string();
    let is_const = field_decl.modifiers.contains(&Modifier::Const);
    if !is_const && is_reference_type_annotation(&field_decl.field_type, source_text) {
        let raw_ty = span_text(source_text, field_decl.field_type.span()).trim();
        if raw_ty != "string" {
            warnings.push(LocatedWarning::new(
                source_id,
                CompilationWarning::StaticRefLifetime {
                    field_name: field_name.clone(),
                    span: field_decl.span.to_source_span(),
                },
            ));
        }
    }
    if let Some(init_expr) = &field_decl.initializer {
        if expr_is_heavy_init(init_expr) {
            warnings.push(LocatedWarning::new(
                source_id,
                CompilationWarning::HeavyModuleInit {
                    field_name: field_name.clone(),
                    span: init_expr.span().to_source_span(),
                },
            ));
        }
        if let Some(referenced) = find_scope_resolution_ref(init_expr, source_text) {
            warnings.push(LocatedWarning::new(
                source_id,
                CompilationWarning::CyclicStaticOrderRisk {
                    field_name,
                    referenced_target: referenced,
                    span: init_expr.span().to_source_span(),
                },
            ));
        }
    }
}

fn expr_is_heavy_init(expr: &Expression) -> bool {
    match expr {
        Expression::MethodCall { .. } | Expression::ArrayCreation { .. } => true,
        Expression::NewInstance { arguments, .. } => !arguments.is_empty(),
        Expression::Binary { left, right, .. } => {
            expr_is_heavy_init(left) || expr_is_heavy_init(right)
        }
        _ => false,
    }
}

fn find_scope_resolution_ref(expr: &Expression, source_text: &str) -> Option<String> {
    match expr {
        Expression::MemberAccess {
            object,
            member_span,
            is_scope_resolution: true,
            ..
        } => {
            let lhs = span_text(source_text, object.span());
            let rhs = span_text(source_text, *member_span);
            if !lhs.is_empty() && !rhs.is_empty() {
                Some(format!("{lhs}::{rhs}"))
            } else {
                None
            }
        }
        Expression::Binary { left, right, .. } => find_scope_resolution_ref(left, source_text)
            .or_else(|| find_scope_resolution_ref(right, source_text)),
        Expression::MethodCall {
            callee, arguments, ..
        } => find_scope_resolution_ref(callee, source_text).or_else(|| {
            arguments
                .iter()
                .find_map(|arg| find_scope_resolution_ref(arg, source_text))
        }),
        Expression::Unary { operand, .. } => find_scope_resolution_ref(operand, source_text),
        _ => None,
    }
}

fn check_destructor(
    dtor_decl: &DestructorDeclaration,
    class_name: &str,
    source_id: u16,
    warnings: &mut Vec<LocatedWarning>,
) {
    if dtor_decl.body.statements.is_empty() {
        warnings.push(LocatedWarning::new(
            source_id,
            CompilationWarning::NonTrivialDestructorOverhead {
                class_name: class_name.to_string(),
                span: dtor_decl.span.to_source_span(),
            },
        ));
        return;
    }
    if let Some(throw_span) = find_throw_in_block(&dtor_decl.body) {
        warnings.push(LocatedWarning::new(
            source_id,
            CompilationWarning::ThrowingInDestructor {
                class_name: class_name.to_string(),
                span: throw_span.to_source_span(),
            },
        ));
    }
}

fn find_throw_in_block(block: &BlockStatement) -> Option<Span> {
    for stmt in &block.statements {
        match stmt {
            Statement::Throw(throw_stmt) => return Some(throw_stmt.span),
            Statement::Block(inner) => {
                if let Some(found) = find_throw_in_block(inner) {
                    return Some(found);
                }
            }
            Statement::If(if_stmt) => {
                if let Some(found) = find_throw_in_stmt(&if_stmt.then_branch) {
                    return Some(found);
                }
                if let Some(else_br) = &if_stmt.else_branch
                    && let Some(found) = find_throw_in_stmt(else_br)
                {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}

fn find_throw_in_stmt(stmt: &Statement) -> Option<Span> {
    match stmt {
        Statement::Throw(throw_stmt) => Some(throw_stmt.span),
        Statement::Block(inner) => find_throw_in_block(inner),
        _ => None,
    }
}

fn check_callable(
    method_decl: &MethodDeclaration,
    _owner_fqn: Option<&str>,
    class_graph: &ClassMetaIndex,
    source_id: u16,
    source_text: &str,
    node_types: &HashMap<Span, Type>,
    warnings: &mut Vec<LocatedWarning>,
) {
    let method_name = span_text(source_text, method_decl.name_span).to_string();
    if method_decl.parameters.len() > EXCESSIVE_PARAMETERS_THRESHOLD {
        warnings.push(LocatedWarning::new(
            source_id,
            CompilationWarning::ExcessiveParameters {
                name: method_name.clone(),
                param_count: method_decl.parameters.len(),
                threshold: EXCESSIVE_PARAMETERS_THRESHOLD,
                span: method_decl.name_span.to_source_span(),
            },
        ));
    }
    let Some(body) = &method_decl.body else {
        return;
    };
    let skip_unused_params = method_decl.modifiers.contains(&Modifier::Override)
        || method_decl.modifiers.contains(&Modifier::Virtual)
        || method_decl.modifiers.contains(&Modifier::Abstract)
        || method_decl.modifiers.contains(&Modifier::Native)
        || method_decl.modifiers.contains(&Modifier::Extern)
        || method_name == "main";
    check_body_and_params(
        &method_decl.parameters,
        body,
        Some(&method_name),
        skip_unused_params,
        class_graph,
        source_id,
        source_text,
        node_types,
        warnings,
    );
}

#[allow(clippy::too_many_arguments)]
fn check_body_and_params(
    params: &[Parameter],
    body: &BlockStatement,
    self_name: Option<&str>,
    skip_unused_params: bool,
    class_graph: &ClassMetaIndex,
    source_id: u16,
    source_text: &str,
    node_types: &HashMap<Span, Type>,
    warnings: &mut Vec<LocatedWarning>,
) {
    let mut read_idents = HashSet::new();
    let mut thread_vars = HashMap::new();
    let mut joined_threads = HashSet::new();
    let mut started_threads = HashSet::new();
    let mut local_decls: Vec<(String, Span)> = Vec::new();
    let mut param_names: HashSet<String> = HashSet::new();
    for param in params {
        param_names.insert(span_text(source_text, param.name_span).to_string());
    }

    let mut walker = BodyWarningWalker {
        source_id,
        source_text,
        node_types,
        class_graph,
        self_name,
        loop_depth: 0,
        read_idents: &mut read_idents,
        local_decls: &mut local_decls,
        param_names: &param_names,
        thread_vars: &mut thread_vars,
        started_threads: &mut started_threads,
        joined_threads: &mut joined_threads,
        warnings,
    };
    walker.visit_block(body);

    // W0100: Unused local variables
    for (var_name, var_span) in &local_decls {
        if !is_ignored_name(var_name) && !read_idents.contains(var_name) {
            warnings.push(LocatedWarning::new(
                source_id,
                CompilationWarning::UnusedVariable {
                    name: var_name.clone(),
                    span: var_span.to_source_span(),
                },
            ));
        }
    }

    // W0101: Unused parameters
    if !skip_unused_params {
        for param in params {
            let pname = span_text(source_text, param.name_span);
            if !is_ignored_name(pname) && !read_idents.contains(pname) {
                warnings.push(LocatedWarning::new(
                    source_id,
                    CompilationWarning::UnusedParameter {
                        name: pname.to_string(),
                        span: param.name_span.to_source_span(),
                    },
                ));
            }
        }
    }

    // W0403: Local Thread started without join() or detach()
    for (thread_name, decl_span) in &thread_vars {
        if started_threads.contains(thread_name) && !joined_threads.contains(thread_name) {
            warnings.push(LocatedWarning::new(
                source_id,
                CompilationWarning::ThreadHandleNotJoined {
                    name: thread_name.clone(),
                    span: decl_span.to_source_span(),
                },
            ));
        }
    }
}

struct BodyWarningWalker<'ctx> {
    source_id: u16,
    source_text: &'ctx str,
    node_types: &'ctx HashMap<Span, Type>,
    class_graph: &'ctx ClassMetaIndex,
    self_name: Option<&'ctx str>,
    loop_depth: usize,
    read_idents: &'ctx mut HashSet<String>,
    local_decls: &'ctx mut Vec<(String, Span)>,
    param_names: &'ctx HashSet<String>,
    thread_vars: &'ctx mut HashMap<String, Span>,
    started_threads: &'ctx mut HashSet<String>,
    joined_threads: &'ctx mut HashSet<String>,
    warnings: &'ctx mut Vec<LocatedWarning>,
}

impl BodyWarningWalker<'_> {
    fn emit(&mut self, warning: CompilationWarning) {
        self.warnings
            .push(LocatedWarning::new(self.source_id, warning));
    }

    fn visit_block(&mut self, block: &BlockStatement) {
        let mut terminated = false;
        let mut reported_dead = false;
        for stmt in &block.statements {
            if terminated {
                if !reported_dead {
                    reported_dead = true;
                    self.emit(CompilationWarning::DeadCode {
                        span: stmt.span().to_source_span(),
                    });
                }
                continue;
            }
            self.visit_stmt(stmt);
            if matches!(
                stmt,
                Statement::Return(_)
                    | Statement::Throw(_)
                    | Statement::Break(_)
                    | Statement::Continue(_)
            ) {
                terminated = true;
            }
        }
    }

    fn visit_stmt(&mut self, stmt: &Statement) {
        match stmt {
            Statement::Block(block) => self.visit_block(block),
            Statement::If(if_stmt) => self.visit_if(if_stmt),
            Statement::While(while_stmt) => {
                if let Some(val) = const_bool_literal(&while_stmt.condition)
                    && !val
                {
                    self.emit(CompilationWarning::ConstantCondition {
                        value: false,
                        span: while_stmt.condition.span().to_source_span(),
                    });
                }
                self.visit_expr(&while_stmt.condition);
                self.loop_depth += 1;
                self.visit_stmt(&while_stmt.body);
                self.loop_depth -= 1;
            }
            Statement::DoWhile(do_stmt) => {
                self.loop_depth += 1;
                self.visit_stmt(&do_stmt.body);
                self.loop_depth -= 1;
                self.visit_expr(&do_stmt.condition);
            }
            Statement::For(for_stmt) => self.visit_for(for_stmt),
            Statement::Switch(switch_stmt) => self.visit_switch(switch_stmt),
            Statement::Try(try_stmt) => self.visit_try(try_stmt),
            Statement::Throw(throw_stmt) => self.visit_expr(&throw_stmt.expression),
            Statement::Return(ret_stmt) => {
                if let Some(val_expr) = &ret_stmt.value {
                    if let Some(fn_name) = self.self_name
                        && has_non_tail_recursive_call(val_expr, fn_name, self.source_text)
                    {
                        self.emit(CompilationWarning::NonTailRecursion {
                            function_name: fn_name.to_string(),
                            span: val_expr.span().to_source_span(),
                        });
                    }
                    self.visit_expr(val_expr);
                }
            }
            Statement::Break(_) | Statement::Continue(_) => {}
            Statement::VariableDeclaration(var_decl) => self.visit_var_decl(var_decl),
            Statement::Expression(expr_stmt) => {
                let raw = span_text(self.source_text, expr_stmt.span).trim();
                if raw == ";" {
                    self.emit(CompilationWarning::EmptyStatement {
                        span: expr_stmt.span.to_source_span(),
                    });
                    return;
                }
                if let Expression::MethodCall { callee, .. } = &expr_stmt.expression
                    && let Some(ret_ty) = self.node_types.get(&expr_stmt.expression.span())
                    && !matches!(ret_ty, Type::Primitive(PrimitiveKind::Void) | Type::Error)
                {
                    let callee_name = span_text(self.source_text, callee.span()).trim();
                    if !matches!(
                        callee_name,
                        "print" | "println" | "assert" | "Console::print" | "Console::println"
                    ) && !callee_name.ends_with(".push")
                        && !callee_name.ends_with(".pop")
                        && !callee_name.ends_with(".remove")
                        && !callee_name.ends_with(".clear")
                        && !callee_name.ends_with(".start")
                        && !callee_name.ends_with(".join")
                    {
                        self.emit(CompilationWarning::UnusedReturnValue {
                            callee: callee_name.to_string(),
                            span: expr_stmt.span.to_source_span(),
                        });
                    }
                }
                self.visit_expr(&expr_stmt.expression);
            }
            Statement::Assert(assert_stmt) => {
                self.visit_expr(&assert_stmt.condition);
                if let Some(msg) = &assert_stmt.message {
                    self.visit_expr(msg);
                }
            }
            Statement::Exit(exit_stmt) => self.visit_expr(&exit_stmt.code),
            Statement::Declaration(_) => {}
        }
    }

    fn visit_if(&mut self, if_stmt: &IfStatement) {
        if let Some(val) = const_bool_literal(&if_stmt.condition) {
            self.emit(CompilationWarning::ConstantCondition {
                value: val,
                span: if_stmt.condition.span().to_source_span(),
            });
        }
        self.visit_expr(&if_stmt.condition);
        self.visit_stmt(&if_stmt.then_branch);
        if let Some(else_br) = &if_stmt.else_branch {
            self.visit_stmt(else_br);
        }
    }

    fn visit_for(&mut self, for_stmt: &ForStatement) {
        if let Some(init) = &for_stmt.initializer {
            self.visit_stmt(init);
        }
        if let Some(cond) = &for_stmt.condition {
            self.visit_expr(cond);
        }
        if let Some(update) = &for_stmt.update {
            self.visit_expr(update);
        }
        self.loop_depth += 1;
        self.visit_stmt(&for_stmt.body);
        self.loop_depth -= 1;
    }

    fn visit_switch(&mut self, switch_stmt: &SwitchStatement) {
        self.visit_expr(&switch_stmt.discriminant);
        for case_clause in &switch_stmt.cases {
            self.visit_expr(&case_clause.case_value);
            for stmt in &case_clause.statements {
                self.visit_stmt(stmt);
            }
        }
        if let Some(default_stmts) = &switch_stmt.default_case {
            for stmt in default_stmts {
                self.visit_stmt(stmt);
            }
        }
    }

    fn visit_try(&mut self, try_stmt: &TryStatement) {
        if block_contains_loop(&try_stmt.try_block) {
            self.emit(CompilationWarning::ExceptionAsControlFlow {
                span: try_stmt.span.to_source_span(),
            });
        }
        self.visit_block(&try_stmt.try_block);

        let mut seen_catch_types: Vec<String> = Vec::new();
        for catch in &try_stmt.catch_clauses {
            self.check_catch_clause(catch, &mut seen_catch_types);
        }
        if let Some(finally_block) = &try_stmt.finally_block {
            self.visit_block(finally_block);
        }
    }

    fn check_catch_clause(&mut self, catch: &CatchClause, seen_catch_types: &mut Vec<String>) {
        if catch.block.statements.is_empty() {
            self.emit(CompilationWarning::EmptyCatch {
                span: catch.span.to_source_span(),
            });
        }
        let catch_name = span_text(self.source_text, catch.exception_type.span())
            .trim()
            .replace('.', "::");
        let shadowed_by_prior = seen_catch_types.iter().any(|prior| {
            prior == &catch_name
                || prior == "Exception"
                || prior == "solix::core::Exception"
                || self.is_subtype_name(&catch_name, prior)
        });
        if shadowed_by_prior {
            self.emit(CompilationWarning::UnreachableCatch {
                catch_type: catch_name.clone(),
                span: catch.span.to_source_span(),
            });
        }
        seen_catch_types.push(catch_name);
        self.visit_block(&catch.block);
    }

    fn is_subtype_name(&self, sub: &str, base: &str) -> bool {
        let mut curr = match resolve_class_key(self.class_graph, sub) {
            Some(key) => key,
            None => return false,
        };
        let mut visited = HashSet::new();
        while let Some(parent_raw) = self.class_graph.base_class.get(&curr) {
            if !visited.insert(curr.clone()) {
                break;
            }
            if parent_raw == base
                || parent_raw.ends_with(&format!("::{base}"))
                || base.ends_with(&format!("::{parent_raw}"))
            {
                return true;
            }
            curr = match resolve_class_key(self.class_graph, parent_raw) {
                Some(key) => key,
                None => break,
            };
        }
        false
    }

    fn visit_var_decl(&mut self, var_decl: &VariableDeclarationStatement) {
        let var_name = span_text(self.source_text, var_decl.name_span).to_string();
        if !self.param_names.contains(&var_name) {
            self.local_decls
                .push((var_name.clone(), var_decl.name_span));
        }
        let raw_ty = span_text(self.source_text, var_decl.var_type.span()).trim();
        if raw_ty == "Thread" || raw_ty == "solix.core.Thread" || raw_ty == "solix::core::Thread" {
            self.thread_vars.insert(var_name, var_decl.name_span);
        }
        if let Some(init) = &var_decl.initializer {
            if matches!(raw_ty, "float32" | "float64") && is_integer_division(init, self.node_types)
            {
                self.emit(CompilationWarning::IntegerDivisionToFloat {
                    target_type: raw_ty.to_string(),
                    span: init.span().to_source_span(),
                });
            }
            self.visit_expr(init);
        }
    }

    fn visit_expr(&mut self, expr: &Expression) {
        match expr {
            Expression::Identifier { span } => {
                let ident = span_text(self.source_text, *span);
                if !ident.is_empty() {
                    self.read_idents.insert(ident.to_string());
                }
            }
            Expression::Assignment {
                span,
                target,
                operator: TokenKind::OperatorAssign,
                value,
            } => {
                let lhs = span_text(self.source_text, target.span()).trim();
                let rhs = span_text(self.source_text, value.span()).trim();
                if !lhs.is_empty() && lhs == rhs {
                    self.emit(CompilationWarning::SelfAssignment {
                        target: lhs.to_string(),
                        span: span.to_source_span(),
                    });
                }
                if let Some(target_ty) = self.node_types.get(&target.span())
                    && is_float_type(target_ty)
                    && is_integer_division(value, self.node_types)
                {
                    self.emit(CompilationWarning::IntegerDivisionToFloat {
                        target_type: target_ty.to_string(),
                        span: value.span().to_source_span(),
                    });
                }
                self.visit_expr(target);
                self.visit_expr(value);
            }
            Expression::Assignment { target, value, .. } => {
                self.visit_expr(target);
                self.visit_expr(value);
            }
            Expression::Binary {
                span,
                left,
                operator,
                right,
            } => {
                if self.loop_depth > 0
                    && *operator == TokenKind::OperatorPlus
                    && (self
                        .node_types
                        .get(&left.span())
                        .is_some_and(is_string_type)
                        || self
                            .node_types
                            .get(&right.span())
                            .is_some_and(is_string_type))
                {
                    self.emit(CompilationWarning::StringConcatInLoop {
                        span: span.to_source_span(),
                    });
                }
                self.visit_expr(left);
                self.visit_expr(right);
            }
            Expression::Unary { operand, .. } => self.visit_expr(operand),
            Expression::MemberAccess { object, .. } => self.visit_expr(object),
            Expression::MethodCall {
                span,
                callee,
                arguments,
                ..
            } => {
                if let Expression::MemberAccess {
                    object,
                    member_span,
                    is_scope_resolution: false,
                    ..
                } = callee.as_ref()
                {
                    let member_name = span_text(self.source_text, *member_span);
                    if let Expression::Identifier { span: obj_span } = object.as_ref() {
                        let obj_name = span_text(self.source_text, *obj_span);
                        if self.thread_vars.contains_key(obj_name) {
                            match member_name {
                                "start" => {
                                    self.started_threads.insert(obj_name.to_string());
                                }
                                "join" | "join_timeout" | "detach" => {
                                    self.joined_threads.insert(obj_name.to_string());
                                }
                                _ => {}
                            }
                        }
                    }
                    if self.loop_depth > 0
                        && let Some(Type::Class { symbol_name, .. }) =
                            self.node_types.get(&object.span())
                    {
                        let norm = symbol_name.replace('.', "::");
                        let is_virt =
                            resolve_class_key(self.class_graph, &norm).is_some_and(|key| {
                                self.class_graph
                                    .virtual_methods
                                    .get(&key)
                                    .is_some_and(|set| set.contains(member_name))
                            });
                        if is_virt {
                            self.emit(CompilationWarning::VirtualCallInLoop {
                                method_name: member_name.to_string(),
                                span: span.to_source_span(),
                            });
                        }
                    }
                }
                self.visit_expr(callee);
                for arg in arguments {
                    self.visit_expr(arg);
                }
            }
            Expression::ArrayAccess { array, index, .. } => {
                self.visit_expr(array);
                self.visit_expr(index);
            }
            Expression::ArrayCreation { span, size, .. } => {
                if self.loop_depth > 0 {
                    self.emit(CompilationWarning::AllocInLoop {
                        span: span.to_source_span(),
                    });
                }
                self.visit_expr(size);
            }
            Expression::ArrayLiteral { elements, .. } => {
                for elem in elements {
                    self.visit_expr(elem);
                }
            }
            Expression::NewInstance {
                span, arguments, ..
            } => {
                if self.loop_depth > 0 {
                    self.emit(CompilationWarning::AllocInLoop {
                        span: span.to_source_span(),
                    });
                }
                for arg in arguments {
                    self.visit_expr(arg);
                }
            }
            Expression::Cast {
                span,
                expression,
                target_type,
            } => {
                if let Some(target_ty) = self.node_types.get(span)
                    && let Some(src_ty) = self.node_types.get(&expression.span())
                {
                    if src_ty == target_ty && !matches!(src_ty, Type::Error) {
                        self.emit(CompilationWarning::RedundantCast {
                            target_type: target_ty.to_string(),
                            span: span.to_source_span(),
                        });
                    } else if is_narrowing_cast(src_ty, target_ty) {
                        self.emit(CompilationWarning::NarrowingConversion {
                            source_type: src_ty.to_string(),
                            target_type: target_ty.to_string(),
                            span: span.to_source_span(),
                        });
                    }
                    if is_float_type(target_ty) && is_integer_division(expression, self.node_types)
                    {
                        let _ = target_type;
                        self.emit(CompilationWarning::IntegerDivisionToFloat {
                            target_type: target_ty.to_string(),
                            span: expression.span().to_source_span(),
                        });
                    }
                }
                self.visit_expr(expression);
            }
            Expression::Instanceof { expression, .. } => self.visit_expr(expression),
            Expression::Ternary {
                condition,
                then_branch,
                else_branch,
                ..
            } => {
                self.visit_expr(condition);
                self.visit_expr(then_branch);
                self.visit_expr(else_branch);
            }
            Expression::TupleCreation { elements, .. } => {
                for elem in elements {
                    self.visit_expr(elem);
                }
            }
            Expression::Block {
                statements, result, ..
            } => {
                for inner in statements {
                    self.visit_stmt(inner);
                }
                if let Some(res) = result {
                    self.visit_expr(res);
                }
            }
            Expression::Lambda { span, body, .. } => {
                if self.loop_depth > 0 {
                    self.emit(CompilationWarning::ClosureInLoop {
                        span: span.to_source_span(),
                    });
                }
                match body {
                    LambdaBody::Expression(expr_body) => self.visit_expr(expr_body),
                    LambdaBody::Block(block_body) => self.visit_block(block_body),
                }
            }
            Expression::Literal { .. } | Expression::Sizeof { .. } | Expression::Default { .. } => {
            }
        }
    }
}

fn const_bool_literal(expr: &Expression) -> Option<bool> {
    match expr {
        Expression::Literal {
            value: LiteralValue::Bool(flag),
            ..
        } => Some(*flag),
        _ => None,
    }
}

fn is_integer_division(expr: &Expression, node_types: &HashMap<Span, Type>) -> bool {
    match expr {
        Expression::Binary {
            left,
            operator: TokenKind::OperatorDivide,
            right,
            ..
        } => {
            node_types.get(&left.span()).is_some_and(is_integer_type)
                && node_types.get(&right.span()).is_some_and(is_integer_type)
        }
        _ => false,
    }
}

fn block_contains_loop(block: &BlockStatement) -> bool {
    block.statements.iter().any(|stmt| match stmt {
        Statement::While(_) | Statement::DoWhile(_) | Statement::For(_) => true,
        Statement::Block(inner) => block_contains_loop(inner),
        Statement::If(if_stmt) => {
            stmt_contains_loop(&if_stmt.then_branch)
                || if_stmt
                    .else_branch
                    .as_deref()
                    .is_some_and(stmt_contains_loop)
        }
        _ => false,
    })
}

fn stmt_contains_loop(stmt: &Statement) -> bool {
    match stmt {
        Statement::While(_) | Statement::DoWhile(_) | Statement::For(_) => true,
        Statement::Block(inner) => block_contains_loop(inner),
        _ => false,
    }
}

fn has_non_tail_recursive_call(expr: &Expression, fn_name: &str, source_text: &str) -> bool {
    match expr {
        // Direct call at top-level of `return fn(...)` IS tail-recursive unless args contain self-call.
        Expression::MethodCall {
            callee, arguments, ..
        } => {
            let name = span_text(source_text, callee.span()).trim();
            if name == fn_name {
                arguments
                    .iter()
                    .any(|arg| expr_contains_call_to(arg, fn_name, source_text))
            } else {
                arguments
                    .iter()
                    .any(|arg| expr_contains_call_to(arg, fn_name, source_text))
            }
        }
        Expression::Binary { left, right, .. } => {
            expr_contains_call_to(left, fn_name, source_text)
                || expr_contains_call_to(right, fn_name, source_text)
        }
        Expression::Unary { operand, .. } => expr_contains_call_to(operand, fn_name, source_text),
        _ => false,
    }
}

fn expr_contains_call_to(expr: &Expression, fn_name: &str, source_text: &str) -> bool {
    match expr {
        Expression::MethodCall {
            callee, arguments, ..
        } => {
            let name = span_text(source_text, callee.span()).trim();
            name == fn_name
                || name.ends_with(&format!("::{fn_name}"))
                || arguments
                    .iter()
                    .any(|arg| expr_contains_call_to(arg, fn_name, source_text))
        }
        Expression::Binary { left, right, .. } => {
            expr_contains_call_to(left, fn_name, source_text)
                || expr_contains_call_to(right, fn_name, source_text)
        }
        Expression::Unary { operand, .. } => expr_contains_call_to(operand, fn_name, source_text),
        Expression::Ternary {
            condition,
            then_branch,
            else_branch,
            ..
        } => {
            expr_contains_call_to(condition, fn_name, source_text)
                || expr_contains_call_to(then_branch, fn_name, source_text)
                || expr_contains_call_to(else_branch, fn_name, source_text)
        }
        _ => false,
    }
}

fn collect_used_identifiers_in_decl(
    decl: &Declaration,
    source_text: &str,
    out: &mut HashSet<String>,
) {
    match decl {
        Declaration::Class(cls) => {
            if let Some(base) = &cls.super_class {
                collect_used_identifiers_in_type(base, source_text, out);
            }
            for iface in &cls.interfaces {
                collect_used_identifiers_in_type(iface, source_text, out);
            }
            for member in &cls.members {
                match member {
                    ClassMember::Field(fld) => {
                        collect_used_identifiers_in_type(&fld.field_type, source_text, out);
                        if let Some(init) = &fld.initializer {
                            collect_used_identifiers_in_expr(init, source_text, out);
                        }
                    }
                    ClassMember::Method(method) => {
                        collect_used_identifiers_in_type(&method.return_type, source_text, out);
                        for param in &method.parameters {
                            collect_used_identifiers_in_type(&param.param_type, source_text, out);
                            if let Some(def) = &param.default_value {
                                collect_used_identifiers_in_expr(def, source_text, out);
                            }
                        }
                        if let Some(body) = &method.body {
                            collect_used_identifiers_in_block(body, source_text, out);
                        }
                    }
                    ClassMember::Constructor(ctor) => {
                        for param in &ctor.parameters {
                            collect_used_identifiers_in_type(&param.param_type, source_text, out);
                        }
                        collect_used_identifiers_in_block(&ctor.body, source_text, out);
                    }
                    ClassMember::Destructor(dtor) => {
                        collect_used_identifiers_in_block(&dtor.body, source_text, out);
                    }
                    ClassMember::Operator(op) => {
                        collect_used_identifiers_in_type(&op.return_type, source_text, out);
                        for param in &op.parameters {
                            collect_used_identifiers_in_type(&param.param_type, source_text, out);
                        }
                        collect_used_identifiers_in_block(&op.body, source_text, out);
                    }
                    ClassMember::Class(_) | ClassMember::Interface(_) | ClassMember::Enum(_) => {}
                }
            }
        }
        Declaration::Interface(iface) => {
            for method in &iface.methods {
                collect_used_identifiers_in_type(&method.return_type, source_text, out);
                for param in &method.parameters {
                    collect_used_identifiers_in_type(&param.param_type, source_text, out);
                }
            }
        }
        Declaration::Method(method) => {
            collect_used_identifiers_in_type(&method.return_type, source_text, out);
            for param in &method.parameters {
                collect_used_identifiers_in_type(&param.param_type, source_text, out);
            }
            if let Some(body) = &method.body {
                collect_used_identifiers_in_block(body, source_text, out);
            }
        }
        Declaration::Field(fld) => {
            collect_used_identifiers_in_type(&fld.field_type, source_text, out);
            if let Some(init) = &fld.initializer {
                collect_used_identifiers_in_expr(init, source_text, out);
            }
        }
        Declaration::Enum(_)
        | Declaration::Constructor(_)
        | Declaration::Destructor(_)
        | Declaration::Operator(_) => {}
    }
}

fn collect_used_identifiers_in_type(
    ty: &TypeAnnotation,
    source_text: &str,
    out: &mut HashSet<String>,
) {
    let raw = span_text(source_text, ty.span());
    for part in raw.split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_')) {
        if !part.is_empty() {
            out.insert(part.to_string());
        }
    }
}

fn collect_used_identifiers_in_block(
    block: &BlockStatement,
    source_text: &str,
    out: &mut HashSet<String>,
) {
    for stmt in &block.statements {
        collect_used_identifiers_in_stmt(stmt, source_text, out);
    }
}

fn collect_used_identifiers_in_stmt(
    stmt: &Statement,
    source_text: &str,
    out: &mut HashSet<String>,
) {
    match stmt {
        Statement::Block(block) => collect_used_identifiers_in_block(block, source_text, out),
        Statement::If(if_stmt) => {
            collect_used_identifiers_in_expr(&if_stmt.condition, source_text, out);
            collect_used_identifiers_in_stmt(&if_stmt.then_branch, source_text, out);
            if let Some(else_br) = &if_stmt.else_branch {
                collect_used_identifiers_in_stmt(else_br, source_text, out);
            }
        }
        Statement::While(while_stmt) => {
            collect_used_identifiers_in_expr(&while_stmt.condition, source_text, out);
            collect_used_identifiers_in_stmt(&while_stmt.body, source_text, out);
        }
        Statement::DoWhile(do_stmt) => {
            collect_used_identifiers_in_stmt(&do_stmt.body, source_text, out);
            collect_used_identifiers_in_expr(&do_stmt.condition, source_text, out);
        }
        Statement::For(for_stmt) => {
            if let Some(init) = &for_stmt.initializer {
                collect_used_identifiers_in_stmt(init, source_text, out);
            }
            if let Some(cond) = &for_stmt.condition {
                collect_used_identifiers_in_expr(cond, source_text, out);
            }
            if let Some(upd) = &for_stmt.update {
                collect_used_identifiers_in_expr(upd, source_text, out);
            }
            collect_used_identifiers_in_stmt(&for_stmt.body, source_text, out);
        }
        Statement::Switch(switch_stmt) => {
            collect_used_identifiers_in_expr(&switch_stmt.discriminant, source_text, out);
            for case_clause in &switch_stmt.cases {
                collect_used_identifiers_in_expr(&case_clause.case_value, source_text, out);
                for inner in &case_clause.statements {
                    collect_used_identifiers_in_stmt(inner, source_text, out);
                }
            }
            if let Some(def_stmts) = &switch_stmt.default_case {
                for inner in def_stmts {
                    collect_used_identifiers_in_stmt(inner, source_text, out);
                }
            }
        }
        Statement::Try(try_stmt) => {
            collect_used_identifiers_in_block(&try_stmt.try_block, source_text, out);
            for catch in &try_stmt.catch_clauses {
                collect_used_identifiers_in_type(&catch.exception_type, source_text, out);
                collect_used_identifiers_in_block(&catch.block, source_text, out);
            }
            if let Some(fin) = &try_stmt.finally_block {
                collect_used_identifiers_in_block(fin, source_text, out);
            }
        }
        Statement::Throw(throw_stmt) => {
            collect_used_identifiers_in_expr(&throw_stmt.expression, source_text, out);
        }
        Statement::Return(ret_stmt) => {
            if let Some(val) = &ret_stmt.value {
                collect_used_identifiers_in_expr(val, source_text, out);
            }
        }
        Statement::VariableDeclaration(var_decl) => {
            collect_used_identifiers_in_type(&var_decl.var_type, source_text, out);
            if let Some(init) = &var_decl.initializer {
                collect_used_identifiers_in_expr(init, source_text, out);
            }
        }
        Statement::Expression(expr_stmt) => {
            collect_used_identifiers_in_expr(&expr_stmt.expression, source_text, out);
        }
        Statement::Assert(assert_stmt) => {
            collect_used_identifiers_in_expr(&assert_stmt.condition, source_text, out);
            if let Some(msg) = &assert_stmt.message {
                collect_used_identifiers_in_expr(msg, source_text, out);
            }
        }
        Statement::Exit(exit_stmt) => {
            collect_used_identifiers_in_expr(&exit_stmt.code, source_text, out);
        }
        Statement::Declaration(decl) => collect_used_identifiers_in_decl(decl, source_text, out),
        Statement::Break(_) | Statement::Continue(_) => {}
    }
}

fn collect_used_identifiers_in_expr(
    expr: &Expression,
    source_text: &str,
    out: &mut HashSet<String>,
) {
    match expr {
        Expression::Identifier { span } => {
            out.insert(span_text(source_text, *span).to_string());
        }
        Expression::MemberAccess {
            object,
            member_span,
            ..
        } => {
            out.insert(span_text(source_text, *member_span).to_string());
            collect_used_identifiers_in_expr(object, source_text, out);
        }
        Expression::Binary { left, right, .. }
        | Expression::Assignment {
            target: left,
            value: right,
            ..
        }
        | Expression::ArrayAccess {
            array: left,
            index: right,
            ..
        } => {
            collect_used_identifiers_in_expr(left, source_text, out);
            collect_used_identifiers_in_expr(right, source_text, out);
        }
        Expression::Unary { operand, .. } => {
            collect_used_identifiers_in_expr(operand, source_text, out);
        }
        Expression::Block {
            statements, result, ..
        } => {
            for inner in statements {
                collect_used_identifiers_in_stmt(inner, source_text, out);
            }
            if let Some(res) = result {
                collect_used_identifiers_in_expr(res, source_text, out);
            }
        }
        Expression::MethodCall {
            callee, arguments, ..
        } => {
            collect_used_identifiers_in_expr(callee, source_text, out);
            for arg in arguments {
                collect_used_identifiers_in_expr(arg, source_text, out);
            }
        }
        Expression::ArrayCreation {
            element_type, size, ..
        } => {
            collect_used_identifiers_in_type(element_type, source_text, out);
            collect_used_identifiers_in_expr(size, source_text, out);
        }
        Expression::NewInstance {
            instance_type,
            arguments,
            ..
        } => {
            collect_used_identifiers_in_type(instance_type, source_text, out);
            for arg in arguments {
                collect_used_identifiers_in_expr(arg, source_text, out);
            }
        }
        Expression::Cast {
            expression,
            target_type,
            ..
        }
        | Expression::Instanceof {
            expression,
            target_type,
            ..
        } => {
            collect_used_identifiers_in_expr(expression, source_text, out);
            collect_used_identifiers_in_type(target_type, source_text, out);
        }
        Expression::Ternary {
            condition,
            then_branch,
            else_branch,
            ..
        } => {
            collect_used_identifiers_in_expr(condition, source_text, out);
            collect_used_identifiers_in_expr(then_branch, source_text, out);
            collect_used_identifiers_in_expr(else_branch, source_text, out);
        }
        Expression::ArrayLiteral { elements, .. } | Expression::TupleCreation { elements, .. } => {
            for elem in elements {
                collect_used_identifiers_in_expr(elem, source_text, out);
            }
        }
        Expression::Lambda { body, .. } => match body {
            LambdaBody::Expression(inner) => {
                collect_used_identifiers_in_expr(inner, source_text, out)
            }
            LambdaBody::Block(block) => collect_used_identifiers_in_block(block, source_text, out),
        },
        Expression::Sizeof { target_type, .. } | Expression::Default { target_type, .. } => {
            collect_used_identifiers_in_type(target_type, source_text, out);
        }
        Expression::Literal { .. } => {}
    }
}

fn collect_member_usage_in_block(
    block: &BlockStatement,
    source_text: &str,
    read_idents: &mut HashSet<String>,
    called_names: &mut HashSet<String>,
) {
    for stmt in &block.statements {
        collect_member_usage_in_stmt(stmt, source_text, read_idents, called_names);
    }
}

fn collect_member_usage_in_stmt(
    stmt: &Statement,
    source_text: &str,
    read_idents: &mut HashSet<String>,
    called_names: &mut HashSet<String>,
) {
    match stmt {
        Statement::Block(block) => {
            collect_member_usage_in_block(block, source_text, read_idents, called_names);
        }
        Statement::If(if_stmt) => {
            collect_member_usage_in_expr(
                &if_stmt.condition,
                source_text,
                read_idents,
                called_names,
            );
            collect_member_usage_in_stmt(
                &if_stmt.then_branch,
                source_text,
                read_idents,
                called_names,
            );
            if let Some(else_br) = &if_stmt.else_branch {
                collect_member_usage_in_stmt(else_br, source_text, read_idents, called_names);
            }
        }
        Statement::While(while_stmt) => {
            collect_member_usage_in_expr(
                &while_stmt.condition,
                source_text,
                read_idents,
                called_names,
            );
            collect_member_usage_in_stmt(&while_stmt.body, source_text, read_idents, called_names);
        }
        Statement::DoWhile(do_stmt) => {
            collect_member_usage_in_stmt(&do_stmt.body, source_text, read_idents, called_names);
            collect_member_usage_in_expr(
                &do_stmt.condition,
                source_text,
                read_idents,
                called_names,
            );
        }
        Statement::For(for_stmt) => {
            if let Some(init) = &for_stmt.initializer {
                collect_member_usage_in_stmt(init, source_text, read_idents, called_names);
            }
            if let Some(cond) = &for_stmt.condition {
                collect_member_usage_in_expr(cond, source_text, read_idents, called_names);
            }
            if let Some(upd) = &for_stmt.update {
                collect_member_usage_in_expr(upd, source_text, read_idents, called_names);
            }
            collect_member_usage_in_stmt(&for_stmt.body, source_text, read_idents, called_names);
        }
        Statement::Switch(switch_stmt) => {
            collect_member_usage_in_expr(
                &switch_stmt.discriminant,
                source_text,
                read_idents,
                called_names,
            );
            for case_clause in &switch_stmt.cases {
                collect_member_usage_in_expr(
                    &case_clause.case_value,
                    source_text,
                    read_idents,
                    called_names,
                );
                for inner in &case_clause.statements {
                    collect_member_usage_in_stmt(inner, source_text, read_idents, called_names);
                }
            }
            if let Some(def_stmts) = &switch_stmt.default_case {
                for inner in def_stmts {
                    collect_member_usage_in_stmt(inner, source_text, read_idents, called_names);
                }
            }
        }
        Statement::Try(try_stmt) => {
            collect_member_usage_in_block(
                &try_stmt.try_block,
                source_text,
                read_idents,
                called_names,
            );
            for catch in &try_stmt.catch_clauses {
                collect_member_usage_in_block(&catch.block, source_text, read_idents, called_names);
            }
            if let Some(fin) = &try_stmt.finally_block {
                collect_member_usage_in_block(fin, source_text, read_idents, called_names);
            }
        }
        Statement::Throw(throw_stmt) => {
            collect_member_usage_in_expr(
                &throw_stmt.expression,
                source_text,
                read_idents,
                called_names,
            );
        }
        Statement::Return(ret_stmt) => {
            if let Some(val) = &ret_stmt.value {
                collect_member_usage_in_expr(val, source_text, read_idents, called_names);
            }
        }
        Statement::VariableDeclaration(var_decl) => {
            if let Some(init) = &var_decl.initializer {
                collect_member_usage_in_expr(init, source_text, read_idents, called_names);
            }
        }
        Statement::Expression(expr_stmt) => {
            collect_member_usage_in_expr(
                &expr_stmt.expression,
                source_text,
                read_idents,
                called_names,
            );
        }
        Statement::Assert(assert_stmt) => {
            collect_member_usage_in_expr(
                &assert_stmt.condition,
                source_text,
                read_idents,
                called_names,
            );
            if let Some(msg) = &assert_stmt.message {
                collect_member_usage_in_expr(msg, source_text, read_idents, called_names);
            }
        }
        Statement::Exit(exit_stmt) => {
            collect_member_usage_in_expr(&exit_stmt.code, source_text, read_idents, called_names);
        }
        Statement::Break(_) | Statement::Continue(_) | Statement::Declaration(_) => {}
    }
}

fn collect_member_usage_in_expr(
    expr: &Expression,
    source_text: &str,
    read_idents: &mut HashSet<String>,
    called_names: &mut HashSet<String>,
) {
    match expr {
        Expression::Identifier { span } => {
            read_idents.insert(span_text(source_text, *span).to_string());
        }
        Expression::MemberAccess {
            object,
            member_span,
            ..
        } => {
            read_idents.insert(span_text(source_text, *member_span).to_string());
            collect_member_usage_in_expr(object, source_text, read_idents, called_names);
        }
        Expression::MethodCall {
            callee, arguments, ..
        } => {
            match callee.as_ref() {
                Expression::Identifier { span } => {
                    called_names.insert(span_text(source_text, *span).to_string());
                }
                Expression::MemberAccess { member_span, .. } => {
                    called_names.insert(span_text(source_text, *member_span).to_string());
                }
                _ => {}
            }
            collect_member_usage_in_expr(callee, source_text, read_idents, called_names);
            for arg in arguments {
                collect_member_usage_in_expr(arg, source_text, read_idents, called_names);
            }
        }
        Expression::Binary { left, right, .. }
        | Expression::Assignment {
            target: left,
            value: right,
            ..
        }
        | Expression::ArrayAccess {
            array: left,
            index: right,
            ..
        } => {
            collect_member_usage_in_expr(left, source_text, read_idents, called_names);
            collect_member_usage_in_expr(right, source_text, read_idents, called_names);
        }
        Expression::Unary { operand, .. }
        | Expression::Cast {
            expression: operand,
            ..
        }
        | Expression::Instanceof {
            expression: operand,
            ..
        } => {
            collect_member_usage_in_expr(operand, source_text, read_idents, called_names);
        }
        Expression::Block {
            statements, result, ..
        } => {
            for inner in statements {
                collect_member_usage_in_stmt(inner, source_text, read_idents, called_names);
            }
            if let Some(res) = result {
                collect_member_usage_in_expr(res, source_text, read_idents, called_names);
            }
        }
        Expression::Ternary {
            condition,
            then_branch,
            else_branch,
            ..
        } => {
            collect_member_usage_in_expr(condition, source_text, read_idents, called_names);
            collect_member_usage_in_expr(then_branch, source_text, read_idents, called_names);
            collect_member_usage_in_expr(else_branch, source_text, read_idents, called_names);
        }
        Expression::ArrayCreation { size, .. } => {
            collect_member_usage_in_expr(size, source_text, read_idents, called_names);
        }
        Expression::ArrayLiteral { elements, .. }
        | Expression::TupleCreation { elements, .. }
        | Expression::NewInstance {
            arguments: elements,
            ..
        } => {
            for elem in elements {
                collect_member_usage_in_expr(elem, source_text, read_idents, called_names);
            }
        }
        Expression::Lambda { body, .. } => match body {
            LambdaBody::Expression(inner) => {
                collect_member_usage_in_expr(inner, source_text, read_idents, called_names);
            }
            LambdaBody::Block(block) => {
                collect_member_usage_in_block(block, source_text, read_idents, called_names);
            }
        },
        Expression::Literal { .. } | Expression::Sizeof { .. } | Expression::Default { .. } => {}
    }
}
