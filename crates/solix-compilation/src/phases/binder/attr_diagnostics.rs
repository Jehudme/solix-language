//! Diagnostic attribute analysis and warning suppression (`@Deprecated`, `@MustUse`,
//! `@Experimental`, `@Generated`, `@Suppress`, and `@Keep` unused-warning suppression).

#![forbid(unsafe_code)]

use crate::diagnostics::{CompilationWarning, LocatedWarning};
use crate::phases::binder::attributes::{KEEP_ATTR_FQN, ResolvedAttributeMap};
use crate::phases::binder::symbols::SymbolTable;
use crate::phases::binder::type_resolver::resolve_type_annotation;
use crate::phases::lexing::Span;
use crate::phases::parser::statements::control_flow::{
    BlockStatement, IfStatement, SwitchStatement,
};
use crate::phases::parser::statements::declarations::{ClassMember, Declaration};
use crate::phases::parser::statements::expressions::Expression;
use crate::phases::parser::statements::{ProgramAst, Statement};
use solix_common::Type;
use solix_common::bytecode::{AttributeRecord, AttributeValue};
use std::collections::{HashMap, HashSet};

/// Fully qualified symbol name of `@Deprecated`.
pub const DEPRECATED_ATTR_FQN: &str = "solix::core::Deprecated";
/// Fully qualified symbol name of `@Suppress`.
pub const SUPPRESS_ATTR_FQN: &str = "solix::core::Suppress";
/// Fully qualified symbol name of `@MustUse`.
pub const MUST_USE_ATTR_FQN: &str = "solix::core::MustUse";
/// Fully qualified symbol name of `@Experimental`.
pub const EXPERIMENTAL_ATTR_FQN: &str = "solix::core::Experimental";
/// Fully qualified symbol name of `@Generated`.
pub const GENERATED_ATTR_FQN: &str = "solix::core::Generated";

fn span_text(source: &str, span: Span) -> &str {
    let start = span.start as usize;
    let end = span.end as usize;
    if start <= end && end <= source.len() {
        &source[start..end]
    } else {
        ""
    }
}

fn format_attr_detail(rec: &AttributeRecord, message_field: &str) -> String {
    let msg = match rec.field(message_field) {
        Some(AttributeValue::String(text)) if !text.is_empty() => text.as_str(),
        _ => "",
    };
    let since = match rec.field("since") {
        Some(AttributeValue::String(text)) if !text.is_empty() => text.as_str(),
        _ => "",
    };
    match (msg, since) {
        ("", "") => String::new(),
        (text, "") => format!(": {text}"),
        ("", ver) => format!(" (since {ver})"),
        (text, ver) => format!(" (since {ver}): {text}"),
    }
}

fn span_contains(outer: Span, inner: Span) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

fn is_unused_warning(code: &str) -> bool {
    matches!(code, "W0100" | "W0101" | "W0103" | "W0104" | "W0105")
}

/// Emits `@Deprecated` (`W0500`), `@MustUse` (`W0501`), `@Experimental` (`W0502`), and
/// implicit narrowing conversion (`W0503`) warnings, and applies `@Suppress`, `@Generated`,
/// and `@Keep` filters across `warnings`.
pub fn apply_attribute_diagnostics_and_filters(
    asts: &[Option<ProgramAst>],
    sources: &[String],
    external_source_ids: &HashSet<u16>,
    symbol_table: &SymbolTable,
    node_types: &HashMap<Span, Type>,
    resolved_attrs: &ResolvedAttributeMap,
    warnings: &mut Vec<LocatedWarning>,
) {
    // 1. Collect annotated target lookup maps by FQN and short name.
    let mut deprecated_by_name: HashMap<String, String> = HashMap::new();
    let mut experimental_by_name: HashMap<String, String> = HashMap::new();
    let mut must_use_by_name: HashMap<String, String> = HashMap::new();

    let register_records = |symbol_fqn: &str,
                            recs: &[AttributeRecord],
                            dep_map: &mut HashMap<String, String>,
                            exp_map: &mut HashMap<String, String>,
                            must_map: &mut HashMap<String, String>| {
        let short = symbol_fqn.rsplit("::").next().unwrap_or(symbol_fqn);
        for rec in recs {
            match rec.attr_symbol.as_str() {
                DEPRECATED_ATTR_FQN => {
                    let detail = format_attr_detail(rec, "message");
                    dep_map.insert(symbol_fqn.to_string(), detail.clone());
                    dep_map.entry(short.to_string()).or_insert(detail);
                }
                EXPERIMENTAL_ATTR_FQN => {
                    let detail = format_attr_detail(rec, "message");
                    exp_map.insert(symbol_fqn.to_string(), detail.clone());
                    exp_map.entry(short.to_string()).or_insert(detail);
                }
                MUST_USE_ATTR_FQN => {
                    let detail = format_attr_detail(rec, "reason");
                    must_map.insert(symbol_fqn.to_string(), detail.clone());
                    must_map.entry(short.to_string()).or_insert(detail);
                }
                _ => {}
            }
        }
    };

    for (fqn, recs) in &resolved_attrs.by_class_fqn {
        register_records(
            fqn,
            recs,
            &mut deprecated_by_name,
            &mut experimental_by_name,
            &mut must_use_by_name,
        );
    }
    for (fqn, recs) in &resolved_attrs.by_method_fqn {
        register_records(
            fqn,
            recs,
            &mut deprecated_by_name,
            &mut experimental_by_name,
            &mut must_use_by_name,
        );
    }
    for (fqn, recs) in &resolved_attrs.by_enum_fqn {
        register_records(
            fqn,
            recs,
            &mut deprecated_by_name,
            &mut experimental_by_name,
            &mut must_use_by_name,
        );
    }
    for (fqn, recs) in &resolved_attrs.by_interface_fqn {
        register_records(
            fqn,
            recs,
            &mut deprecated_by_name,
            &mut experimental_by_name,
            &mut must_use_by_name,
        );
    }
    for ((owner_fqn, field_name), recs) in &resolved_attrs.by_field_fqn {
        let full = format!("{owner_fqn}::{field_name}");
        register_records(
            &full,
            recs,
            &mut deprecated_by_name,
            &mut experimental_by_name,
            &mut must_use_by_name,
        );
    }

    // 2. Scan non-external ASTs for attribute warnings and implicit narrowing (W0503).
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
        for decl in &program_ast.declarations {
            match decl {
                Declaration::Method(method) => {
                    let expected_ret = resolve_type_annotation(
                        source_id,
                        source_text,
                        &method.return_type,
                        symbol_table,
                    );
                    if let Some(body) = &method.body {
                        scan_block_for_attr_warnings(
                            body,
                            source_id,
                            source_text,
                            symbol_table,
                            node_types,
                            Some(&expected_ret),
                            &deprecated_by_name,
                            &experimental_by_name,
                            &must_use_by_name,
                            warnings,
                        );
                    }
                }
                Declaration::Class(cls) => {
                    for member in &cls.members {
                        match member {
                            ClassMember::Method(method) => {
                                let expected_ret = resolve_type_annotation(
                                    source_id,
                                    source_text,
                                    &method.return_type,
                                    symbol_table,
                                );
                                if let Some(body) = &method.body {
                                    scan_block_for_attr_warnings(
                                        body,
                                        source_id,
                                        source_text,
                                        symbol_table,
                                        node_types,
                                        Some(&expected_ret),
                                        &deprecated_by_name,
                                        &experimental_by_name,
                                        &must_use_by_name,
                                        warnings,
                                    );
                                }
                            }
                            ClassMember::Constructor(ctor) => {
                                scan_block_for_attr_warnings(
                                    &ctor.body,
                                    source_id,
                                    source_text,
                                    symbol_table,
                                    node_types,
                                    None,
                                    &deprecated_by_name,
                                    &experimental_by_name,
                                    &must_use_by_name,
                                    warnings,
                                );
                            }
                            ClassMember::Field(field) => {
                                if let Some(init_expr) = &field.initializer {
                                    let field_ty = resolve_type_annotation(
                                        source_id,
                                        source_text,
                                        &field.field_type,
                                        symbol_table,
                                    );
                                    check_narrowing_warning(
                                        init_expr, &field_ty, source_id, node_types, warnings,
                                    );
                                    scan_expr_for_attr_warnings(
                                        init_expr,
                                        source_id,
                                        source_text,
                                        node_types,
                                        &deprecated_by_name,
                                        &experimental_by_name,
                                        warnings,
                                    );
                                }
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
    }

    // 3. Collect @Suppress, @Generated, and @Keep suppression spans per source.
    let mut suppress_spans: HashMap<u16, Vec<(Span, HashSet<String>)>> = HashMap::new();
    let mut generated_spans: HashMap<u16, Vec<Span>> = HashMap::new();
    let mut keep_spans: HashMap<u16, Vec<Span>> = HashMap::new();

    for ((src_id, span), recs) in &resolved_attrs.by_decl_span {
        let mut codes = HashSet::new();
        let mut is_generated = false;
        let mut is_keep = false;
        for rec in recs {
            match rec.attr_symbol.as_str() {
                SUPPRESS_ATTR_FQN => {
                    if let Some(AttributeValue::Array(items)) = rec.field("codes") {
                        for item in items {
                            if let AttributeValue::String(code_str) = item {
                                codes.insert(code_str.to_ascii_lowercase());
                            }
                        }
                    }
                }
                GENERATED_ATTR_FQN => {
                    is_generated = true;
                }
                KEEP_ATTR_FQN => {
                    is_keep = true;
                }
                _ => {}
            }
        }
        if !codes.is_empty() {
            suppress_spans
                .entry(*src_id)
                .or_default()
                .push((*span, codes));
        }
        if is_generated {
            generated_spans.entry(*src_id).or_default().push(*span);
        }
        if is_keep {
            keep_spans.entry(*src_id).or_default().push(*span);
        }
    }

    if suppress_spans.is_empty() && generated_spans.is_empty() && keep_spans.is_empty() {
        return;
    }

    warnings.retain(|loc_warn| {
        let src_id = loc_warn.source_id;
        let warn_span = Span {
            id: src_id,
            start: loc_warn.warning.source_span().offset() as u32,
            end: (loc_warn.warning.source_span().offset() + loc_warn.warning.source_span().len())
                as u32,
        };
        let code = loc_warn.warning.error_code();
        let code_lower = code.to_ascii_lowercase();
        let alias_lower = loc_warn.warning.alias().to_ascii_lowercase();

        if let Some(gen_list) = generated_spans.get(&src_id)
            && gen_list
                .iter()
                .any(|outer| span_contains(*outer, warn_span))
        {
            return false;
        }
        if is_unused_warning(code)
            && let Some(keep_list) = keep_spans.get(&src_id)
            && keep_list
                .iter()
                .any(|outer| span_contains(*outer, warn_span))
        {
            return false;
        }
        if let Some(sup_list) = suppress_spans.get(&src_id)
            && sup_list.iter().any(|(outer, codes)| {
                span_contains(*outer, warn_span)
                    && (codes.contains(&code_lower) || codes.contains(&alias_lower))
            })
        {
            return false;
        }
        true
    });
}

fn callee_name_from_expr(expr: &Expression, source_text: &str) -> Option<String> {
    match expr {
        Expression::Identifier { span, .. } => Some(span_text(source_text, *span).to_string()),
        Expression::MemberAccess { member_span, .. } => {
            Some(span_text(source_text, *member_span).to_string())
        }
        _ => None,
    }
}

fn check_symbol_ref(
    name: &str,
    span: Span,
    source_id: u16,
    deprecated_map: &HashMap<String, String>,
    experimental_map: &HashMap<String, String>,
    warnings: &mut Vec<LocatedWarning>,
) {
    if let Some(detail) = deprecated_map.get(name) {
        warnings.push(LocatedWarning {
            source_id,
            warning: CompilationWarning::DeprecatedUsage {
                symbol: name.to_string(),
                detail: detail.clone(),
                span: span.to_source_span(),
            },
        });
    }
    if let Some(detail) = experimental_map.get(name) {
        warnings.push(LocatedWarning {
            source_id,
            warning: CompilationWarning::ExperimentalUsage {
                symbol: name.to_string(),
                detail: detail.clone(),
                span: span.to_source_span(),
            },
        });
    }
}

fn check_narrowing_warning(
    expr: &Expression,
    target_type: &Type,
    source_id: u16,
    node_types: &HashMap<Span, Type>,
    warnings: &mut Vec<LocatedWarning>,
) {
    if matches!(expr, Expression::Cast { .. }) {
        return;
    }
    if let Some(actual_type) = node_types.get(&expr.span())
        && actual_type.is_narrowing_numeric_convertible_to(target_type)
    {
        warnings.push(LocatedWarning {
            source_id,
            warning: CompilationWarning::ImplicitNarrowingConversion {
                source_type: actual_type.to_string(),
                target_type: target_type.to_string(),
                span: expr.span().to_source_span(),
            },
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn scan_statement_for_attr_warnings(
    stmt: &Statement,
    source_id: u16,
    source_text: &str,
    symbol_table: &SymbolTable,
    node_types: &HashMap<Span, Type>,
    return_type: Option<&Type>,
    deprecated_map: &HashMap<String, String>,
    experimental_map: &HashMap<String, String>,
    must_use_map: &HashMap<String, String>,
    warnings: &mut Vec<LocatedWarning>,
) {
    match stmt {
        Statement::Expression(expr_stmt) => {
            if let Expression::MethodCall { callee, .. } = &expr_stmt.expression
                && let Some(name) = callee_name_from_expr(callee, source_text)
                && let Some(detail) = must_use_map.get(&name)
            {
                warnings.push(LocatedWarning {
                    source_id,
                    warning: CompilationWarning::UnusedMustUseResult {
                        symbol: name,
                        detail: detail.clone(),
                        span: expr_stmt.expression.span().to_source_span(),
                    },
                });
            }
            scan_expr_for_attr_warnings(
                &expr_stmt.expression,
                source_id,
                source_text,
                node_types,
                deprecated_map,
                experimental_map,
                warnings,
            );
        }
        Statement::VariableDeclaration(var_decl) => {
            if let Some(init_expr) = &var_decl.initializer {
                let declared_ty = resolve_type_annotation(
                    source_id,
                    source_text,
                    &var_decl.var_type,
                    symbol_table,
                );
                check_narrowing_warning(init_expr, &declared_ty, source_id, node_types, warnings);
                scan_expr_for_attr_warnings(
                    init_expr,
                    source_id,
                    source_text,
                    node_types,
                    deprecated_map,
                    experimental_map,
                    warnings,
                );
            }
        }
        Statement::Return(ret_stmt) => {
            if let Some(val) = &ret_stmt.value {
                if let Some(expected_ret) = return_type {
                    check_narrowing_warning(val, expected_ret, source_id, node_types, warnings);
                }
                scan_expr_for_attr_warnings(
                    val,
                    source_id,
                    source_text,
                    node_types,
                    deprecated_map,
                    experimental_map,
                    warnings,
                );
            }
        }
        Statement::If(IfStatement {
            condition,
            then_branch,
            else_branch,
            ..
        }) => {
            scan_expr_for_attr_warnings(
                condition,
                source_id,
                source_text,
                node_types,
                deprecated_map,
                experimental_map,
                warnings,
            );
            scan_statement_for_attr_warnings(
                then_branch,
                source_id,
                source_text,
                symbol_table,
                node_types,
                return_type,
                deprecated_map,
                experimental_map,
                must_use_map,
                warnings,
            );
            if let Some(else_stmt) = else_branch {
                scan_statement_for_attr_warnings(
                    else_stmt,
                    source_id,
                    source_text,
                    symbol_table,
                    node_types,
                    return_type,
                    deprecated_map,
                    experimental_map,
                    must_use_map,
                    warnings,
                );
            }
        }
        Statement::While(while_stmt) => {
            scan_expr_for_attr_warnings(
                &while_stmt.condition,
                source_id,
                source_text,
                node_types,
                deprecated_map,
                experimental_map,
                warnings,
            );
            scan_statement_for_attr_warnings(
                &while_stmt.body,
                source_id,
                source_text,
                symbol_table,
                node_types,
                return_type,
                deprecated_map,
                experimental_map,
                must_use_map,
                warnings,
            );
        }
        Statement::DoWhile(do_while) => {
            scan_statement_for_attr_warnings(
                &do_while.body,
                source_id,
                source_text,
                symbol_table,
                node_types,
                return_type,
                deprecated_map,
                experimental_map,
                must_use_map,
                warnings,
            );
            scan_expr_for_attr_warnings(
                &do_while.condition,
                source_id,
                source_text,
                node_types,
                deprecated_map,
                experimental_map,
                warnings,
            );
        }
        Statement::For(for_stmt) => {
            if let Some(init_stmt) = &for_stmt.initializer {
                scan_statement_for_attr_warnings(
                    init_stmt,
                    source_id,
                    source_text,
                    symbol_table,
                    node_types,
                    return_type,
                    deprecated_map,
                    experimental_map,
                    must_use_map,
                    warnings,
                );
            }
            if let Some(cond_expr) = &for_stmt.condition {
                scan_expr_for_attr_warnings(
                    cond_expr,
                    source_id,
                    source_text,
                    node_types,
                    deprecated_map,
                    experimental_map,
                    warnings,
                );
            }
            if let Some(update_expr) = &for_stmt.update {
                scan_expr_for_attr_warnings(
                    update_expr,
                    source_id,
                    source_text,
                    node_types,
                    deprecated_map,
                    experimental_map,
                    warnings,
                );
            }
            scan_statement_for_attr_warnings(
                &for_stmt.body,
                source_id,
                source_text,
                symbol_table,
                node_types,
                return_type,
                deprecated_map,
                experimental_map,
                must_use_map,
                warnings,
            );
        }
        Statement::Switch(SwitchStatement {
            discriminant,
            cases,
            default_case,
            ..
        }) => {
            scan_expr_for_attr_warnings(
                discriminant,
                source_id,
                source_text,
                node_types,
                deprecated_map,
                experimental_map,
                warnings,
            );
            for case in cases {
                for inner in &case.statements {
                    scan_statement_for_attr_warnings(
                        inner,
                        source_id,
                        source_text,
                        symbol_table,
                        node_types,
                        return_type,
                        deprecated_map,
                        experimental_map,
                        must_use_map,
                        warnings,
                    );
                }
            }
            if let Some(default_stmts) = default_case {
                for inner in default_stmts {
                    scan_statement_for_attr_warnings(
                        inner,
                        source_id,
                        source_text,
                        symbol_table,
                        node_types,
                        return_type,
                        deprecated_map,
                        experimental_map,
                        must_use_map,
                        warnings,
                    );
                }
            }
        }
        Statement::Try(try_stmt) => {
            scan_block_for_attr_warnings(
                &try_stmt.try_block,
                source_id,
                source_text,
                symbol_table,
                node_types,
                return_type,
                deprecated_map,
                experimental_map,
                must_use_map,
                warnings,
            );
            for clause in &try_stmt.catch_clauses {
                scan_block_for_attr_warnings(
                    &clause.block,
                    source_id,
                    source_text,
                    symbol_table,
                    node_types,
                    return_type,
                    deprecated_map,
                    experimental_map,
                    must_use_map,
                    warnings,
                );
            }
            if let Some(finally_block) = &try_stmt.finally_block {
                scan_block_for_attr_warnings(
                    finally_block,
                    source_id,
                    source_text,
                    symbol_table,
                    node_types,
                    return_type,
                    deprecated_map,
                    experimental_map,
                    must_use_map,
                    warnings,
                );
            }
        }
        Statement::Throw(throw_stmt) => {
            scan_expr_for_attr_warnings(
                &throw_stmt.expression,
                source_id,
                source_text,
                node_types,
                deprecated_map,
                experimental_map,
                warnings,
            );
        }
        Statement::Assert(assert_stmt) => {
            scan_expr_for_attr_warnings(
                &assert_stmt.condition,
                source_id,
                source_text,
                node_types,
                deprecated_map,
                experimental_map,
                warnings,
            );
            if let Some(msg_expr) = &assert_stmt.message {
                scan_expr_for_attr_warnings(
                    msg_expr,
                    source_id,
                    source_text,
                    node_types,
                    deprecated_map,
                    experimental_map,
                    warnings,
                );
            }
        }
        Statement::Exit(exit_stmt) => {
            scan_expr_for_attr_warnings(
                &exit_stmt.code,
                source_id,
                source_text,
                node_types,
                deprecated_map,
                experimental_map,
                warnings,
            );
        }
        Statement::Block(inner) => {
            scan_block_for_attr_warnings(
                inner,
                source_id,
                source_text,
                symbol_table,
                node_types,
                return_type,
                deprecated_map,
                experimental_map,
                must_use_map,
                warnings,
            );
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn scan_block_for_attr_warnings(
    block: &BlockStatement,
    source_id: u16,
    source_text: &str,
    symbol_table: &SymbolTable,
    node_types: &HashMap<Span, Type>,
    return_type: Option<&Type>,
    deprecated_map: &HashMap<String, String>,
    experimental_map: &HashMap<String, String>,
    must_use_map: &HashMap<String, String>,
    warnings: &mut Vec<LocatedWarning>,
) {
    for stmt in &block.statements {
        scan_statement_for_attr_warnings(
            stmt,
            source_id,
            source_text,
            symbol_table,
            node_types,
            return_type,
            deprecated_map,
            experimental_map,
            must_use_map,
            warnings,
        );
    }
}

fn scan_expr_for_attr_warnings(
    expr: &Expression,
    source_id: u16,
    source_text: &str,
    node_types: &HashMap<Span, Type>,
    deprecated_map: &HashMap<String, String>,
    experimental_map: &HashMap<String, String>,
    warnings: &mut Vec<LocatedWarning>,
) {
    match expr {
        Expression::Identifier { span, .. } => {
            let name = span_text(source_text, *span);
            check_symbol_ref(
                name,
                *span,
                source_id,
                deprecated_map,
                experimental_map,
                warnings,
            );
        }
        Expression::MemberAccess {
            object,
            member_span,
            ..
        } => {
            let name = span_text(source_text, *member_span);
            check_symbol_ref(
                name,
                *member_span,
                source_id,
                deprecated_map,
                experimental_map,
                warnings,
            );
            scan_expr_for_attr_warnings(
                object,
                source_id,
                source_text,
                node_types,
                deprecated_map,
                experimental_map,
                warnings,
            );
        }
        Expression::MethodCall {
            callee, arguments, ..
        } => {
            scan_expr_for_attr_warnings(
                callee,
                source_id,
                source_text,
                node_types,
                deprecated_map,
                experimental_map,
                warnings,
            );
            for arg in arguments {
                scan_expr_for_attr_warnings(
                    arg,
                    source_id,
                    source_text,
                    node_types,
                    deprecated_map,
                    experimental_map,
                    warnings,
                );
            }
        }
        Expression::Binary { left, right, .. } => {
            scan_expr_for_attr_warnings(
                left,
                source_id,
                source_text,
                node_types,
                deprecated_map,
                experimental_map,
                warnings,
            );
            scan_expr_for_attr_warnings(
                right,
                source_id,
                source_text,
                node_types,
                deprecated_map,
                experimental_map,
                warnings,
            );
        }
        Expression::Unary { operand, .. } => {
            scan_expr_for_attr_warnings(
                operand,
                source_id,
                source_text,
                node_types,
                deprecated_map,
                experimental_map,
                warnings,
            );
        }
        Expression::Assignment { target, value, .. } => {
            if let Some(target_ty) = node_types.get(&target.span()) {
                check_narrowing_warning(value, target_ty, source_id, node_types, warnings);
            }
            scan_expr_for_attr_warnings(
                target,
                source_id,
                source_text,
                node_types,
                deprecated_map,
                experimental_map,
                warnings,
            );
            scan_expr_for_attr_warnings(
                value,
                source_id,
                source_text,
                node_types,
                deprecated_map,
                experimental_map,
                warnings,
            );
        }
        Expression::Cast {
            expression: inner, ..
        } => {
            scan_expr_for_attr_warnings(
                inner,
                source_id,
                source_text,
                node_types,
                deprecated_map,
                experimental_map,
                warnings,
            );
        }
        Expression::NewInstance {
            instance_type,
            arguments,
            ..
        } => {
            if let crate::phases::parser::statements::types::TypeAnnotation::Named { path, .. } =
                instance_type
                && let Some(last) = path.last()
            {
                let name = span_text(source_text, *last);
                check_symbol_ref(
                    name,
                    *last,
                    source_id,
                    deprecated_map,
                    experimental_map,
                    warnings,
                );
            }
            for arg in arguments {
                scan_expr_for_attr_warnings(
                    arg,
                    source_id,
                    source_text,
                    node_types,
                    deprecated_map,
                    experimental_map,
                    warnings,
                );
            }
        }
        Expression::ArrayLiteral { elements, .. }
        | Expression::TupleCreation { elements, .. } => {
            for elem in elements {
                scan_expr_for_attr_warnings(
                    elem,
                    source_id,
                    source_text,
                    node_types,
                    deprecated_map,
                    experimental_map,
                    warnings,
                );
            }
        }
        Expression::ArrayAccess { array, index, .. } => {
            scan_expr_for_attr_warnings(
                array,
                source_id,
                source_text,
                node_types,
                deprecated_map,
                experimental_map,
                warnings,
            );
            scan_expr_for_attr_warnings(
                index,
                source_id,
                source_text,
                node_types,
                deprecated_map,
                experimental_map,
                warnings,
            );
        }
        Expression::ArrayCreation { size, .. } => {
            scan_expr_for_attr_warnings(
                size,
                source_id,
                source_text,
                node_types,
                deprecated_map,
                experimental_map,
                warnings,
            );
        }
        Expression::Ternary {
            condition,
            then_branch,
            else_branch,
            ..
        } => {
            scan_expr_for_attr_warnings(
                condition,
                source_id,
                source_text,
                node_types,
                deprecated_map,
                experimental_map,
                warnings,
            );
            scan_expr_for_attr_warnings(
                then_branch,
                source_id,
                source_text,
                node_types,
                deprecated_map,
                experimental_map,
                warnings,
            );
            scan_expr_for_attr_warnings(
                else_branch,
                source_id,
                source_text,
                node_types,
                deprecated_map,
                experimental_map,
                warnings,
            );
        }
        Expression::Instanceof { expression, .. } => {
            scan_expr_for_attr_warnings(
                expression,
                source_id,
                source_text,
                node_types,
                deprecated_map,
                experimental_map,
                warnings,
            );
        }
        Expression::Lambda { body, .. } => match body {
            crate::phases::parser::LambdaBody::Expression(inner) => {
                scan_expr_for_attr_warnings(
                    inner,
                    source_id,
                    source_text,
                    node_types,
                    deprecated_map,
                    experimental_map,
                    warnings,
                );
            }
            crate::phases::parser::LambdaBody::Block(block) => {
                for stmt in &block.statements {
                    if let Statement::Expression(expr_stmt) = stmt {
                        scan_expr_for_attr_warnings(
                            &expr_stmt.expression,
                            source_id,
                            source_text,
                            node_types,
                            deprecated_map,
                            experimental_map,
                            warnings,
                        );
                    } else if let Statement::Return(ret_stmt) = stmt
                        && let Some(val) = &ret_stmt.value
                    {
                        scan_expr_for_attr_warnings(
                            val,
                            source_id,
                            source_text,
                            node_types,
                            deprecated_map,
                            experimental_map,
                            warnings,
                        );
                    }
                }
            }
        },
        Expression::Block {
            statements, result, ..
        } => {
            for stmt in statements {
                if let Statement::Expression(expr_stmt) = stmt {
                    scan_expr_for_attr_warnings(
                        &expr_stmt.expression,
                        source_id,
                        source_text,
                        node_types,
                        deprecated_map,
                        experimental_map,
                        warnings,
                    );
                }
            }
            if let Some(res) = result {
                scan_expr_for_attr_warnings(
                    res,
                    source_id,
                    source_text,
                    node_types,
                    deprecated_map,
                    experimental_map,
                    warnings,
                );
            }
        }
        _ => {}
    }
}
