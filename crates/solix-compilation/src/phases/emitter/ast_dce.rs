//! Pre-emission Abstract Syntax Tree (AST) dead-code pruning and entrypoint guardrail.
//!
//! When `strip_dead_code` is enabled, prunes unreachable top-level local functions,
//! unreachable non-virtual class methods, and unreferenced local classes rooted at
//! the binary entrypoint and top-level/static field initializers before bytecode
//! emission or `SLXAST01` serialization.

#![forbid(unsafe_code)]

use crate::CompilationContext::CompilationContext;
use crate::phases::lexing::Span;
use crate::phases::parser::statements::control_flow::{
    BlockStatement, CatchClause, ForStatement, IfStatement, SwitchStatement, TryStatement,
};
use crate::phases::parser::statements::declarations::{
    ClassDeclaration, ClassMember, ConstructorDeclaration, Declaration, DestructorDeclaration,
    FieldDeclaration, MethodDeclaration, Modifier, OperatorDeclaration, Parameter,
};
use crate::phases::parser::statements::expressions::{Expression, LambdaBody};
use crate::phases::parser::statements::types::TypeAnnotation;
use crate::phases::parser::statements::{ProgramAst, Statement};
use solix_common::TargetKind;
use solix_common::diagnostics::EmissionError;
use std::collections::{HashSet, VecDeque};

fn extract_span_slice(span: Span, sources: &[String]) -> &str {
    let source_index = span.id as usize;
    let Some(source_text) = sources.get(source_index) else {
        return "";
    };
    let start_offset = span.start as usize;
    let end_offset = span.end as usize;
    if start_offset <= end_offset && end_offset <= source_text.len() {
        &source_text[start_offset..end_offset]
    } else {
        ""
    }
}

fn format_package_prefix(ast: &ProgramAst, sources: &[String]) -> String {
    let Some(package_stmt) = &ast.package else {
        return String::new();
    };
    package_stmt
        .path
        .iter()
        .map(|segment| extract_span_slice(*segment, sources))
        .filter(|segment| !segment.is_empty())
        .collect::<Vec<_>>()
        .join("::")
}

fn format_namespace_prefix(namespace_path: &[Span], sources: &[String]) -> String {
    namespace_path
        .iter()
        .map(|segment| extract_span_slice(*segment, sources))
        .filter(|segment| !segment.is_empty())
        .collect::<Vec<_>>()
        .join("::")
}

fn qualify_declaration_symbol(
    package_prefix: &str,
    namespace_path: &[Span],
    owner_class: Option<&str>,
    declaration_name: &str,
    sources: &[String],
) -> String {
    let mut parts: Vec<String> = Vec::new();
    let explicit_namespace = format_namespace_prefix(namespace_path, sources);
    if !explicit_namespace.is_empty() {
        parts.push(explicit_namespace);
    } else if !package_prefix.is_empty() {
        parts.push(package_prefix.to_string());
    }
    if let Some(class_name) = owner_class
        && !class_name.is_empty()
    {
        parts.push(class_name.to_string());
    }
    if !declaration_name.is_empty() {
        parts.push(declaration_name.to_string());
    }
    parts.join("::")
}

fn symbol_matches_entrypoint(
    full_symbol: &str,
    short_symbol: &str,
    simple_name: &str,
    configured_entrypoint: Option<&str>,
) -> bool {
    if let Some(target_entry) = configured_entrypoint {
        let normalized_target = target_entry.replace('.', "::");
        let target_without_arity = normalized_target
            .split('(')
            .next()
            .unwrap_or(&normalized_target)
            .split('/')
            .next()
            .unwrap_or(&normalized_target);
        let candidates = [full_symbol, short_symbol, simple_name];
        candidates.iter().any(|candidate| {
            !candidate.is_empty()
                && (*candidate == target_without_arity
                    || candidate.ends_with(&format!("::{target_without_arity}"))
                    || (!target_without_arity.contains("::")
                        && target_without_arity.ends_with(&format!("::{candidate}"))))
        })
    } else {
        simple_name == "main"
    }
}

fn collect_identifiers_from_type(
    type_annotation: &TypeAnnotation,
    sources: &[String],
    referenced: &mut HashSet<String>,
) {
    match type_annotation {
        TypeAnnotation::Primitive { .. } => {}
        TypeAnnotation::Named { path, .. } => {
            for segment in path {
                let text = extract_span_slice(*segment, sources);
                if !text.is_empty() {
                    referenced.insert(text.to_string());
                }
            }
        }
        TypeAnnotation::Generic {
            base, arguments, ..
        } => {
            collect_identifiers_from_type(base, sources, referenced);
            for argument in arguments {
                collect_identifiers_from_type(argument, sources, referenced);
            }
        }
        TypeAnnotation::Array { element_type, .. } => {
            collect_identifiers_from_type(element_type, sources, referenced);
        }
        TypeAnnotation::Tuple { elements, .. } => {
            for element in elements {
                collect_identifiers_from_type(element, sources, referenced);
            }
        }
        TypeAnnotation::FunctionPointer {
            return_type,
            parameters,
            ..
        } => {
            collect_identifiers_from_type(return_type, sources, referenced);
            for parameter_type in parameters {
                collect_identifiers_from_type(parameter_type, sources, referenced);
            }
        }
    }
}

fn collect_identifiers_from_parameters(
    parameters: &[Parameter],
    sources: &[String],
    referenced: &mut HashSet<String>,
) {
    for parameter in parameters {
        collect_identifiers_from_type(&parameter.param_type, sources, referenced);
        if let Some(default_value) = &parameter.default_value {
            collect_identifiers_from_expression(default_value, sources, referenced);
        }
    }
}

fn collect_identifiers_from_expression(
    expression: &Expression,
    sources: &[String],
    referenced: &mut HashSet<String>,
) {
    match expression {
        Expression::Literal { .. } => {}
        Expression::Identifier { span } => {
            let ident = extract_span_slice(*span, sources);
            if !ident.is_empty() {
                referenced.insert(ident.to_string());
            }
        }
        Expression::Binary { left, right, .. } => {
            collect_identifiers_from_expression(left, sources, referenced);
            collect_identifiers_from_expression(right, sources, referenced);
        }
        Expression::Unary { operand, .. } => {
            collect_identifiers_from_expression(operand, sources, referenced);
        }
        Expression::Assignment { target, value, .. } => {
            collect_identifiers_from_expression(target, sources, referenced);
            collect_identifiers_from_expression(value, sources, referenced);
        }
        Expression::MemberAccess {
            object,
            member_span,
            ..
        } => {
            collect_identifiers_from_expression(object, sources, referenced);
            let member_name = extract_span_slice(*member_span, sources);
            if !member_name.is_empty() {
                referenced.insert(member_name.to_string());
            }
        }
        Expression::MethodCall {
            callee,
            generic_arguments,
            arguments,
            ..
        } => {
            collect_identifiers_from_expression(callee, sources, referenced);
            for generic_arg in generic_arguments {
                collect_identifiers_from_type(generic_arg, sources, referenced);
            }
            for argument in arguments {
                collect_identifiers_from_expression(argument, sources, referenced);
            }
        }
        Expression::ArrayAccess { array, index, .. } => {
            collect_identifiers_from_expression(array, sources, referenced);
            collect_identifiers_from_expression(index, sources, referenced);
        }
        Expression::ArrayCreation {
            element_type, size, ..
        } => {
            collect_identifiers_from_type(element_type, sources, referenced);
            collect_identifiers_from_expression(size, sources, referenced);
        }
        Expression::ArrayLiteral { elements, .. } | Expression::TupleCreation { elements, .. } => {
            for element in elements {
                collect_identifiers_from_expression(element, sources, referenced);
            }
        }
        Expression::NewInstance {
            instance_type,
            arguments,
            ..
        } => {
            collect_identifiers_from_type(instance_type, sources, referenced);
            for argument in arguments {
                collect_identifiers_from_expression(argument, sources, referenced);
            }
        }
        Expression::Cast {
            expression: inner_expr,
            target_type,
            ..
        }
        | Expression::Instanceof {
            expression: inner_expr,
            target_type,
            ..
        } => {
            collect_identifiers_from_expression(inner_expr, sources, referenced);
            collect_identifiers_from_type(target_type, sources, referenced);
        }
        Expression::Ternary {
            condition,
            then_branch,
            else_branch,
            ..
        } => {
            collect_identifiers_from_expression(condition, sources, referenced);
            collect_identifiers_from_expression(then_branch, sources, referenced);
            collect_identifiers_from_expression(else_branch, sources, referenced);
        }
        Expression::Lambda {
            captures,
            parameters,
            body,
            ..
        } => {
            for capture_span in captures {
                let capture_name = extract_span_slice(*capture_span, sources);
                if !capture_name.is_empty() {
                    referenced.insert(capture_name.to_string());
                }
            }
            collect_identifiers_from_parameters(parameters, sources, referenced);
            match body {
                LambdaBody::Expression(expr) => {
                    collect_identifiers_from_expression(expr, sources, referenced);
                }
                LambdaBody::Block(block) => {
                    collect_identifiers_from_block(block, sources, referenced);
                }
            }
        }
        Expression::Sizeof { target_type, .. } | Expression::Default { target_type, .. } => {
            collect_identifiers_from_type(target_type, sources, referenced);
        }
        Expression::Block {
            statements, result, ..
        } => {
            for stmt in statements {
                collect_identifiers_from_statement(stmt, sources, referenced);
            }
            if let Some(result_expr) = result {
                collect_identifiers_from_expression(result_expr, sources, referenced);
            }
        }
    }
}

fn collect_identifiers_from_block(
    block: &BlockStatement,
    sources: &[String],
    referenced: &mut HashSet<String>,
) {
    for stmt in &block.statements {
        collect_identifiers_from_statement(stmt, sources, referenced);
    }
}

fn collect_identifiers_from_statement(
    statement: &Statement,
    sources: &[String],
    referenced: &mut HashSet<String>,
) {
    match statement {
        Statement::Block(block) => collect_identifiers_from_block(block, sources, referenced),
        Statement::If(IfStatement {
            condition,
            then_branch,
            else_branch,
            ..
        }) => {
            collect_identifiers_from_expression(condition, sources, referenced);
            collect_identifiers_from_statement(then_branch, sources, referenced);
            if let Some(else_stmt) = else_branch {
                collect_identifiers_from_statement(else_stmt, sources, referenced);
            }
        }
        Statement::While(while_stmt) => {
            collect_identifiers_from_expression(&while_stmt.condition, sources, referenced);
            collect_identifiers_from_statement(&while_stmt.body, sources, referenced);
        }
        Statement::DoWhile(do_while_stmt) => {
            collect_identifiers_from_statement(&do_while_stmt.body, sources, referenced);
            collect_identifiers_from_expression(&do_while_stmt.condition, sources, referenced);
        }
        Statement::For(ForStatement {
            initializer,
            condition,
            update,
            body,
            ..
        }) => {
            if let Some(init_stmt) = initializer {
                collect_identifiers_from_statement(init_stmt, sources, referenced);
            }
            if let Some(cond_expr) = condition {
                collect_identifiers_from_expression(cond_expr, sources, referenced);
            }
            if let Some(update_expr) = update {
                collect_identifiers_from_expression(update_expr, sources, referenced);
            }
            collect_identifiers_from_statement(body, sources, referenced);
        }
        Statement::Switch(SwitchStatement {
            discriminant,
            cases,
            default_case,
            ..
        }) => {
            collect_identifiers_from_expression(discriminant, sources, referenced);
            for case_clause in cases {
                collect_identifiers_from_expression(&case_clause.case_value, sources, referenced);
                for case_stmt in &case_clause.statements {
                    collect_identifiers_from_statement(case_stmt, sources, referenced);
                }
            }
            if let Some(default_stmts) = default_case {
                for default_stmt in default_stmts {
                    collect_identifiers_from_statement(default_stmt, sources, referenced);
                }
            }
        }
        Statement::Try(TryStatement {
            try_block,
            catch_clauses,
            finally_block,
            ..
        }) => {
            collect_identifiers_from_block(try_block, sources, referenced);
            for CatchClause {
                exception_type,
                block,
                ..
            } in catch_clauses
            {
                collect_identifiers_from_type(exception_type, sources, referenced);
                collect_identifiers_from_block(block, sources, referenced);
            }
            if let Some(finally_blk) = finally_block {
                collect_identifiers_from_block(finally_blk, sources, referenced);
            }
        }
        Statement::Throw(throw_stmt) => {
            collect_identifiers_from_expression(&throw_stmt.expression, sources, referenced);
        }
        Statement::Return(return_stmt) => {
            if let Some(return_expr) = &return_stmt.value {
                collect_identifiers_from_expression(return_expr, sources, referenced);
            }
        }
        Statement::Break(_) | Statement::Continue(_) => {}
        Statement::VariableDeclaration(var_stmt) => {
            collect_identifiers_from_type(&var_stmt.var_type, sources, referenced);
            if let Some(init_expr) = &var_stmt.initializer {
                collect_identifiers_from_expression(init_expr, sources, referenced);
            }
        }
        Statement::Expression(expr_stmt) => {
            collect_identifiers_from_expression(&expr_stmt.expression, sources, referenced);
        }
        Statement::Assert(assert_stmt) => {
            collect_identifiers_from_expression(&assert_stmt.condition, sources, referenced);
            if let Some(msg_expr) = &assert_stmt.message {
                collect_identifiers_from_expression(msg_expr, sources, referenced);
            }
        }
        Statement::Exit(exit_stmt) => {
            collect_identifiers_from_expression(&exit_stmt.code, sources, referenced);
        }
        Statement::Declaration(decl) => {
            collect_identifiers_from_declaration(decl, sources, referenced);
        }
    }
}

fn collect_identifiers_from_method(
    method_decl: &MethodDeclaration,
    sources: &[String],
    referenced: &mut HashSet<String>,
) {
    collect_identifiers_from_type(&method_decl.return_type, sources, referenced);
    for generic_param in &method_decl.generic_params {
        for bound in &generic_param.bounds {
            collect_identifiers_from_type(bound, sources, referenced);
        }
    }
    collect_identifiers_from_parameters(&method_decl.parameters, sources, referenced);
    if let Some(body) = &method_decl.body {
        collect_identifiers_from_block(body, sources, referenced);
    }
}

fn collect_identifiers_from_field(
    field_decl: &FieldDeclaration,
    sources: &[String],
    referenced: &mut HashSet<String>,
) {
    collect_identifiers_from_type(&field_decl.field_type, sources, referenced);
    if let Some(init_expr) = &field_decl.initializer {
        collect_identifiers_from_expression(init_expr, sources, referenced);
    }
}

fn collect_identifiers_from_constructor(
    ctor_decl: &ConstructorDeclaration,
    sources: &[String],
    referenced: &mut HashSet<String>,
) {
    collect_identifiers_from_parameters(&ctor_decl.parameters, sources, referenced);
    if let Some(super_args) = &ctor_decl.super_call_args {
        for arg in super_args {
            collect_identifiers_from_expression(arg, sources, referenced);
        }
    }
    collect_identifiers_from_block(&ctor_decl.body, sources, referenced);
}

fn collect_identifiers_from_destructor(
    dtor_decl: &DestructorDeclaration,
    sources: &[String],
    referenced: &mut HashSet<String>,
) {
    collect_identifiers_from_block(&dtor_decl.body, sources, referenced);
}

fn collect_identifiers_from_operator(
    operator_decl: &OperatorDeclaration,
    sources: &[String],
    referenced: &mut HashSet<String>,
) {
    collect_identifiers_from_parameters(&operator_decl.parameters, sources, referenced);
    collect_identifiers_from_type(&operator_decl.return_type, sources, referenced);
    collect_identifiers_from_block(&operator_decl.body, sources, referenced);
}

fn collect_identifiers_from_class_signature_and_hooks(
    class_decl: &ClassDeclaration,
    sources: &[String],
    referenced: &mut HashSet<String>,
) {
    for generic_param in &class_decl.generic_params {
        for bound in &generic_param.bounds {
            collect_identifiers_from_type(bound, sources, referenced);
        }
    }
    if let Some(super_class) = &class_decl.super_class {
        collect_identifiers_from_type(super_class, sources, referenced);
    }
    for iface in &class_decl.interfaces {
        collect_identifiers_from_type(iface, sources, referenced);
    }
    for member in &class_decl.members {
        match member {
            ClassMember::Field(field_decl) => {
                collect_identifiers_from_field(field_decl, sources, referenced);
            }
            ClassMember::Constructor(ctor_decl) => {
                collect_identifiers_from_constructor(ctor_decl, sources, referenced);
            }
            ClassMember::Destructor(dtor_decl) => {
                collect_identifiers_from_destructor(dtor_decl, sources, referenced);
            }
            ClassMember::Operator(op_decl) => {
                collect_identifiers_from_operator(op_decl, sources, referenced);
            }
            ClassMember::Interface(iface_decl) => {
                for method_decl in &iface_decl.methods {
                    collect_identifiers_from_method(method_decl, sources, referenced);
                }
            }
            ClassMember::Class(nested_class) => {
                collect_identifiers_from_class_signature_and_hooks(
                    nested_class,
                    sources,
                    referenced,
                );
            }
            ClassMember::Method(_) | ClassMember::Enum(_) => {}
        }
    }
}

fn collect_identifiers_from_declaration(
    declaration: &Declaration,
    sources: &[String],
    referenced: &mut HashSet<String>,
) {
    match declaration {
        Declaration::Field(field_decl) => {
            collect_identifiers_from_field(field_decl, sources, referenced);
        }
        Declaration::Method(method_decl) => {
            collect_identifiers_from_method(method_decl, sources, referenced);
        }
        Declaration::Constructor(ctor_decl) => {
            collect_identifiers_from_constructor(ctor_decl, sources, referenced);
        }
        Declaration::Destructor(dtor_decl) => {
            collect_identifiers_from_destructor(dtor_decl, sources, referenced);
        }
        Declaration::Operator(op_decl) => {
            collect_identifiers_from_operator(op_decl, sources, referenced);
        }
        Declaration::Class(class_decl) => {
            collect_identifiers_from_class_signature_and_hooks(class_decl, sources, referenced);
            for member in &class_decl.members {
                if let ClassMember::Method(method_decl) = member {
                    collect_identifiers_from_method(method_decl, sources, referenced);
                }
            }
        }
        Declaration::Interface(iface_decl) => {
            for super_iface in &iface_decl.super_interfaces {
                collect_identifiers_from_type(super_iface, sources, referenced);
            }
            for method_decl in &iface_decl.methods {
                collect_identifiers_from_method(method_decl, sources, referenced);
            }
        }
        Declaration::Enum(_) => {}
    }
}

fn method_must_be_preserved(
    method_decl: &MethodDeclaration,
    method_name: &str,
    polymorphic_method_names: &HashSet<String>,
) -> bool {
    method_decl.modifiers.iter().any(|modifier| {
        matches!(
            modifier,
            Modifier::Virtual
                | Modifier::Override
                | Modifier::Abstract
                | Modifier::Native
                | Modifier::Extern
        )
    }) || polymorphic_method_names.contains(method_name)
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum ReachableAstNode {
    TopDecl(usize, usize),
    ClassMethod(usize, usize, usize),
}

fn collect_polymorphic_method_names(
    asts: &[Option<ProgramAst>],
    sources: &[String],
) -> HashSet<String> {
    let mut names = HashSet::new();
    for ast_opt in asts {
        let Some(ast) = ast_opt else {
            continue;
        };
        for declaration in &ast.declarations {
            match declaration {
                Declaration::Interface(iface_decl) => {
                    for method_decl in &iface_decl.methods {
                        let method_name = extract_span_slice(method_decl.name_span, sources);
                        if !method_name.is_empty() {
                            names.insert(method_name.to_string());
                        }
                    }
                }
                Declaration::Class(class_decl) => {
                    for member in &class_decl.members {
                        if let ClassMember::Method(method_decl) = member
                            && method_decl.modifiers.iter().any(|modifier| {
                                matches!(
                                    modifier,
                                    Modifier::Virtual | Modifier::Override | Modifier::Abstract
                                )
                            })
                        {
                            let method_name = extract_span_slice(method_decl.name_span, sources);
                            if !method_name.is_empty() {
                                names.insert(method_name.to_string());
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
    names
}

fn has_local_ast_entrypoint(context: &CompilationContext) -> bool {
    let configured = context.options.entry_point.as_deref();
    let resolved_attrs = context
        .binding_artifacts
        .as_ref()
        .map(|ba| &ba.resolved_attributes);
    let is_entry_attr = |src_id: u16, span: crate::phases::lexing::Span| {
        resolved_attrs
            .and_then(|map| map.by_decl_span.get(&(src_id, span)))
            .is_some_and(|recs| {
                crate::phases::binder::attributes::extract_entry_point_priority(recs).is_some()
            })
    };
    for (source_index, ast_opt) in context.ast.iter().enumerate() {
        if context.is_external_source(source_index as u16) {
            continue;
        }
        let Some(ast) = ast_opt else {
            continue;
        };
        let package_prefix = format_package_prefix(ast, &context.sources);
        for declaration in &ast.declarations {
            match declaration {
                Declaration::Method(method_decl)
                    if !method_decl.modifiers.contains(&Modifier::Extern) =>
                {
                    let method_name = extract_span_slice(method_decl.name_span, &context.sources);
                    let full_sym = qualify_declaration_symbol(
                        &package_prefix,
                        &method_decl.namespace_path,
                        None,
                        method_name,
                        &context.sources,
                    );
                    if is_entry_attr(source_index as u16, method_decl.span)
                        || symbol_matches_entrypoint(
                            &full_sym,
                            method_name,
                            method_name,
                            configured,
                        )
                    {
                        return true;
                    }
                }
                Declaration::Class(class_decl)
                    if !class_decl.modifiers.contains(&Modifier::Extern) =>
                {
                    let class_name = extract_span_slice(class_decl.name_span, &context.sources);
                    for member in &class_decl.members {
                        if let ClassMember::Method(method_decl) = member
                            && !method_decl.modifiers.contains(&Modifier::Extern)
                            && method_decl.modifiers.contains(&Modifier::Static)
                        {
                            let method_name =
                                extract_span_slice(method_decl.name_span, &context.sources);
                            let short_sym = format!("{class_name}::{method_name}");
                            let full_sym = qualify_declaration_symbol(
                                &package_prefix,
                                &class_decl.namespace_path,
                                Some(class_name),
                                method_name,
                                &context.sources,
                            );
                            if is_entry_attr(source_index as u16, method_decl.span)
                                || symbol_matches_entrypoint(
                                    &full_sym,
                                    &short_sym,
                                    method_name,
                                    configured,
                                )
                            {
                                return true;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
    false
}

pub(super) fn collect_dependency_entry_points(
    dependency_binaries: &[solix_common::bytecode::BinaryProgram],
) -> Vec<(String, i32)> {
    let mut results = Vec::new();
    let mut seen_symbols = HashSet::new();
    for dep_program in dependency_binaries {
        for entry in &dep_program.attributes.entries {
            if entry.target_kind != solix_common::bytecode::AttributeTargetKind::Function {
                continue;
            }
            if entry.attribute.attr_symbol
                != crate::phases::binder::attributes::ENTRY_POINT_ATTR_FQN
            {
                continue;
            }
            let priority = match entry.attribute.field("priority") {
                Some(solix_common::bytecode::AttributeValue::Int(raw_priority)) => {
                    i32::try_from(*raw_priority).unwrap_or(0)
                }
                _ => 0,
            };
            let symbol = if !entry.target_symbol.is_empty() {
                entry.target_symbol.clone()
            } else if let Some(func) = dep_program.functions.get(entry.target_id as usize) {
                func.symbol.clone()
            } else {
                continue;
            };
            if seen_symbols.insert(symbol.clone()) {
                results.push((symbol, priority));
            }
        }
    }
    results
}

fn has_dependency_entrypoint(context: &CompilationContext) -> bool {
    if !collect_dependency_entry_points(&context.options.dependency_binaries).is_empty() {
        return true;
    }
    let configured = context.options.entry_point.as_deref();
    if configured.is_none() {
        return false;
    }
    for dep_program in &context.options.dependency_binaries {
        for func in &dep_program.functions {
            let short_name = func
                .symbol
                .split('(')
                .next()
                .unwrap_or(func.symbol.as_str());
            let bare_name = short_name.rsplit("::").next().unwrap_or(short_name);
            if symbol_matches_entrypoint(&func.symbol, short_name, bare_name, configured) {
                return true;
            }
        }
    }
    false
}

/// Validates entrypoint presence when required and prunes unreachable local AST
/// declarations prior to bytecode emission and export-API generation.
///
/// # Errors
/// Returns `EmissionError::MissingEntryPoint` when `target_kind == TargetKind::Executable`
/// or `strip_dead_code == true` and no matching local or dependency entrypoint declaration exists.
pub fn enforce_and_prune_ast(context: &mut CompilationContext) -> Result<(), EmissionError> {
    let requires_entrypoint =
        context.options.target_kind == TargetKind::Executable || context.options.strip_dead_code;
    if requires_entrypoint
        && !has_local_ast_entrypoint(context)
        && !has_dependency_entrypoint(context)
    {
        return Err(EmissionError::MissingEntryPoint {
            entry_symbol: context
                .options
                .entry_point
                .clone()
                .unwrap_or_else(|| "main".to_string()),
        });
    }

    if !context.options.strip_dead_code {
        return Ok(());
    }

    let sources_snapshot = context.sources.clone();
    let is_external_flags: Vec<bool> = (0..context.ast.len())
        .map(|source_index| context.is_external_source(source_index as u16))
        .collect();
    let polymorphic_names = collect_polymorphic_method_names(&context.ast, &sources_snapshot);
    let configured_entrypoint = context.options.entry_point.as_deref();

    let resolved_attrs = context
        .binding_artifacts
        .as_ref()
        .map(|ba| &ba.resolved_attributes);
    let has_keep_attr = |src_idx: usize, span: crate::phases::lexing::Span| -> bool {
        let Ok(src_id) = u16::try_from(src_idx) else {
            return false;
        };
        resolved_attrs
            .and_then(|map| map.by_decl_span.get(&(src_id, span)))
            .is_some_and(|recs| {
                recs.iter().any(|rec| {
                    rec.attr_symbol == crate::phases::binder::attributes::KEEP_ATTR_FQN
                        || rec.attr_symbol
                            == crate::phases::binder::attributes::ENTRY_POINT_ATTR_FQN
                })
            })
    };

    let mut visited_nodes: HashSet<ReachableAstNode> = HashSet::new();
    let mut work_queue: VecDeque<ReachableAstNode> = VecDeque::new();
    let mut referenced_identifiers: HashSet<String> = HashSet::new();

    // Seed roots: matching entrypoints + global/static initializers + interfaces/enums + generic classes.
    for (source_index, ast_opt) in context.ast.iter().enumerate() {
        if *is_external_flags.get(source_index).unwrap_or(&false) {
            continue;
        }
        let Some(ast) = ast_opt else {
            continue;
        };
        let package_prefix = format_package_prefix(ast, &sources_snapshot);
        for alias_stmt in &ast.aliases {
            collect_identifiers_from_type(
                &alias_stmt.target_type,
                &sources_snapshot,
                &mut referenced_identifiers,
            );
        }

        for (decl_index, declaration) in ast.declarations.iter().enumerate() {
            match declaration {
                Declaration::Method(method_decl) => {
                    let method_name = extract_span_slice(method_decl.name_span, &sources_snapshot);
                    let full_sym = qualify_declaration_symbol(
                        &package_prefix,
                        &method_decl.namespace_path,
                        None,
                        method_name,
                        &sources_snapshot,
                    );
                    if method_decl.modifiers.contains(&Modifier::Extern)
                        || has_keep_attr(source_index, method_decl.span)
                        || symbol_matches_entrypoint(
                            &full_sym,
                            method_name,
                            method_name,
                            configured_entrypoint,
                        )
                    {
                        let node = ReachableAstNode::TopDecl(source_index, decl_index);
                        if visited_nodes.insert(node) {
                            work_queue.push_back(node);
                        }
                    }
                }
                Declaration::Field(_) | Declaration::Interface(_) | Declaration::Enum(_) => {
                    let node = ReachableAstNode::TopDecl(source_index, decl_index);
                    if visited_nodes.insert(node) {
                        work_queue.push_back(node);
                    }
                }
                Declaration::Class(class_decl) => {
                    let class_name = extract_span_slice(class_decl.name_span, &sources_snapshot);
                    let has_static_field = class_decl.members.iter().any(|member| {
                        matches!(
                            member,
                            ClassMember::Field(field_decl)
                                if field_decl.modifiers.contains(&Modifier::Static)
                                    || field_decl.modifiers.contains(&Modifier::Const)
                        )
                    });
                    if class_decl.modifiers.contains(&Modifier::Extern)
                        || has_static_field
                        || has_keep_attr(source_index, class_decl.span)
                    {
                        let node = ReachableAstNode::TopDecl(source_index, decl_index);
                        if visited_nodes.insert(node) {
                            work_queue.push_back(node);
                        }
                    }
                    for (member_index, member) in class_decl.members.iter().enumerate() {
                        if let ClassMember::Method(method_decl) = member {
                            let method_name =
                                extract_span_slice(method_decl.name_span, &sources_snapshot);
                            let short_sym = format!("{class_name}::{method_name}");
                            let full_sym = qualify_declaration_symbol(
                                &package_prefix,
                                &class_decl.namespace_path,
                                Some(class_name),
                                method_name,
                                &sources_snapshot,
                            );
                            if has_keep_attr(source_index, method_decl.span)
                                || symbol_matches_entrypoint(
                                    &full_sym,
                                    &short_sym,
                                    method_name,
                                    configured_entrypoint,
                                )
                            {
                                let class_node =
                                    ReachableAstNode::TopDecl(source_index, decl_index);
                                if visited_nodes.insert(class_node) {
                                    work_queue.push_back(class_node);
                                }
                                let method_node = ReachableAstNode::ClassMethod(
                                    source_index,
                                    decl_index,
                                    member_index,
                                );
                                if visited_nodes.insert(method_node) {
                                    work_queue.push_back(method_node);
                                }
                            }
                        }
                    }
                }
                _ => {
                    let node = ReachableAstNode::TopDecl(source_index, decl_index);
                    if visited_nodes.insert(node) {
                        work_queue.push_back(node);
                    }
                }
            }
        }
    }

    // Iterate fixed-point worklist until no newly referenced identifier matches another local declaration.
    loop {
        while let Some(active_node) = work_queue.pop_front() {
            match active_node {
                ReachableAstNode::TopDecl(source_index, decl_index) => {
                    let Some(ast) = context.ast.get(source_index).and_then(|opt| opt.as_ref())
                    else {
                        continue;
                    };
                    let Some(decl) = ast.declarations.get(decl_index) else {
                        continue;
                    };
                    match decl {
                        Declaration::Class(class_decl) => {
                            collect_identifiers_from_class_signature_and_hooks(
                                class_decl,
                                &sources_snapshot,
                                &mut referenced_identifiers,
                            );
                            for (member_index, member) in class_decl.members.iter().enumerate() {
                                if let ClassMember::Method(method_decl) = member {
                                    let method_name = extract_span_slice(
                                        method_decl.name_span,
                                        &sources_snapshot,
                                    );
                                    if method_must_be_preserved(
                                        method_decl,
                                        method_name,
                                        &polymorphic_names,
                                    ) {
                                        let method_node = ReachableAstNode::ClassMethod(
                                            source_index,
                                            decl_index,
                                            member_index,
                                        );
                                        if visited_nodes.insert(method_node) {
                                            work_queue.push_back(method_node);
                                        }
                                    }
                                }
                            }
                        }
                        other_decl => {
                            collect_identifiers_from_declaration(
                                other_decl,
                                &sources_snapshot,
                                &mut referenced_identifiers,
                            );
                        }
                    }
                }
                ReachableAstNode::ClassMethod(source_index, decl_index, member_index) => {
                    let Some(ast) = context.ast.get(source_index).and_then(|opt| opt.as_ref())
                    else {
                        continue;
                    };
                    let Some(Declaration::Class(class_decl)) = ast.declarations.get(decl_index)
                    else {
                        continue;
                    };
                    if let Some(ClassMember::Method(method_decl)) =
                        class_decl.members.get(member_index)
                    {
                        collect_identifiers_from_method(
                            method_decl,
                            &sources_snapshot,
                            &mut referenced_identifiers,
                        );
                    }
                }
            }
        }

        let mut discovered_new = false;
        for (source_index, ast_opt) in context.ast.iter().enumerate() {
            if *is_external_flags.get(source_index).unwrap_or(&false) {
                continue;
            }
            let Some(ast) = ast_opt else {
                continue;
            };
            for (decl_index, declaration) in ast.declarations.iter().enumerate() {
                match declaration {
                    Declaration::Method(method_decl) => {
                        let method_name =
                            extract_span_slice(method_decl.name_span, &sources_snapshot);
                        if referenced_identifiers.contains(method_name) {
                            let node = ReachableAstNode::TopDecl(source_index, decl_index);
                            if visited_nodes.insert(node) {
                                work_queue.push_back(node);
                                discovered_new = true;
                            }
                        }
                    }
                    Declaration::Class(class_decl) => {
                        let class_node = ReachableAstNode::TopDecl(source_index, decl_index);
                        let class_name =
                            extract_span_slice(class_decl.name_span, &sources_snapshot);
                        if !visited_nodes.contains(&class_node)
                            && referenced_identifiers.contains(class_name)
                        {
                            visited_nodes.insert(class_node);
                            work_queue.push_back(class_node);
                            discovered_new = true;
                        }
                        if visited_nodes.contains(&class_node) {
                            for (member_index, member) in class_decl.members.iter().enumerate() {
                                if let ClassMember::Method(method_decl) = member {
                                    let method_name = extract_span_slice(
                                        method_decl.name_span,
                                        &sources_snapshot,
                                    );
                                    if referenced_identifiers.contains(method_name) {
                                        let method_node = ReachableAstNode::ClassMethod(
                                            source_index,
                                            decl_index,
                                            member_index,
                                        );
                                        if visited_nodes.insert(method_node) {
                                            work_queue.push_back(method_node);
                                            discovered_new = true;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }

        if !discovered_new {
            break;
        }
    }

    // Prune unreachable local declarations and dead non-virtual class methods in place.
    for (source_index, ast_opt) in context.ast.iter_mut().enumerate() {
        if *is_external_flags.get(source_index).unwrap_or(&false) {
            continue;
        }
        let Some(ast) = ast_opt else {
            continue;
        };
        let mut surviving_declarations = Vec::with_capacity(ast.declarations.len());
        for (decl_index, mut declaration) in ast.declarations.drain(..).enumerate() {
            let decl_node = ReachableAstNode::TopDecl(source_index, decl_index);
            match &mut declaration {
                Declaration::Method(_) => {
                    if !visited_nodes.contains(&decl_node) {
                        continue;
                    }
                }
                Declaration::Class(class_decl) => {
                    if !visited_nodes.contains(&decl_node) {
                        continue;
                    }
                    let mut surviving_members = Vec::with_capacity(class_decl.members.len());
                    for (member_index, member) in class_decl.members.drain(..).enumerate() {
                        match member {
                            ClassMember::Method(_) => {
                                let method_node = ReachableAstNode::ClassMethod(
                                    source_index,
                                    decl_index,
                                    member_index,
                                );
                                if visited_nodes.contains(&method_node) {
                                    surviving_members.push(member);
                                }
                            }
                            other_member => surviving_members.push(other_member),
                        }
                    }
                    class_decl.members = surviving_members;
                }
                _ => {}
            }
            surviving_declarations.push(declaration);
        }
        ast.declarations = surviving_declarations;
    }

    Ok(())
}
