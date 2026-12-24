//! Recursive AST coordinate source-ID remapper for deserialized external `ProgramAst` payloads.

#![forbid(unsafe_code)]

use crate::phases::lexing::Span;
use crate::phases::parser::statements::{
    AliasStatement, AttributeAnnotation, BlockStatement, ClassDeclaration, ClassMember,
    ConstructorDeclaration, Declaration, DestructorDeclaration, EnumDeclaration, EnumVariant,
    Expression, FieldDeclaration, GenericParameter, ImportStatement, InterfaceDeclaration,
    LambdaBody, MethodDeclaration, OperatorDeclaration, PackageStatement, Parameter, ProgramAst,
    Statement, TypeAnnotation,
};

/// Coordinate transformation applied to every `Span` in a deserialized AST subtree.
#[derive(Debug, Clone, Copy)]
pub struct SpanTransform {
    /// Target `source_id` in the active `CompilationContext`.
    pub target_source_id: u16,
    /// Byte offset subtracted from `start`/`end` before adding `add_offset`.
    pub sub_offset: u32,
    /// Byte offset added to `start`/`end` after subtracting `sub_offset`.
    pub add_offset: u32,
}

impl SpanTransform {
    /// Applies this coordinate transform to `span`.
    pub fn apply(self, span: &mut Span) {
        span.id = self.target_source_id;
        span.start = span
            .start
            .saturating_sub(self.sub_offset)
            .saturating_add(self.add_offset);
        span.end = span
            .end
            .saturating_sub(self.sub_offset)
            .saturating_add(self.add_offset);
    }
}

fn remap_span_list(spans: &mut [Span], transform: SpanTransform) {
    for span_item in spans {
        transform.apply(span_item);
    }
}

fn remap_type_annotation(annotation: &mut TypeAnnotation, transform: SpanTransform) {
    match annotation {
        TypeAnnotation::Primitive { span, .. } => {
            transform.apply(span);
        }
        TypeAnnotation::Named { span, path } => {
            transform.apply(span);
            remap_span_list(path, transform);
        }
        TypeAnnotation::Generic {
            span,
            base,
            arguments,
        } => {
            transform.apply(span);
            remap_type_annotation(base, transform);
            for arg in arguments {
                remap_type_annotation(arg, transform);
            }
        }
        TypeAnnotation::Array {
            span, element_type, ..
        } => {
            transform.apply(span);
            remap_type_annotation(element_type, transform);
        }
        TypeAnnotation::Tuple { span, elements } => {
            transform.apply(span);
            for elem in elements {
                remap_type_annotation(elem, transform);
            }
        }
        TypeAnnotation::FunctionPointer {
            span,
            return_type,
            parameters,
        } => {
            transform.apply(span);
            remap_type_annotation(return_type, transform);
            for param in parameters {
                remap_type_annotation(param, transform);
            }
        }
    }
}

fn remap_expression(expr: &mut Expression, transform: SpanTransform) {
    match expr {
        Expression::Literal { span, .. } | Expression::Identifier { span } => {
            transform.apply(span);
        }
        Expression::Binary {
            span, left, right, ..
        } => {
            transform.apply(span);
            remap_expression(left, transform);
            remap_expression(right, transform);
        }
        Expression::Unary { span, operand, .. } => {
            transform.apply(span);
            remap_expression(operand, transform);
        }
        Expression::Assignment {
            span,
            target,
            value,
            ..
        } => {
            transform.apply(span);
            remap_expression(target, transform);
            remap_expression(value, transform);
        }
        Expression::MemberAccess {
            span,
            object,
            member_span,
            ..
        } => {
            transform.apply(span);
            transform.apply(member_span);
            remap_expression(object, transform);
        }
        Expression::MethodCall {
            span,
            callee,
            generic_arguments,
            arguments,
        } => {
            transform.apply(span);
            remap_expression(callee, transform);
            for generic_arg in generic_arguments {
                remap_type_annotation(generic_arg, transform);
            }
            for arg in arguments {
                remap_expression(arg, transform);
            }
        }
        Expression::ArrayAccess { span, array, index } => {
            transform.apply(span);
            remap_expression(array, transform);
            remap_expression(index, transform);
        }
        Expression::ArrayCreation {
            span,
            element_type,
            size,
        } => {
            transform.apply(span);
            remap_type_annotation(element_type, transform);
            remap_expression(size, transform);
        }
        Expression::ArrayLiteral { span, elements }
        | Expression::TupleCreation { span, elements } => {
            transform.apply(span);
            for elem in elements {
                remap_expression(elem, transform);
            }
        }
        Expression::NewInstance {
            span,
            instance_type,
            arguments,
        } => {
            transform.apply(span);
            remap_type_annotation(instance_type, transform);
            for arg in arguments {
                remap_expression(arg, transform);
            }
        }
        Expression::Cast {
            span,
            expression,
            target_type,
        }
        | Expression::Instanceof {
            span,
            expression,
            target_type,
        } => {
            transform.apply(span);
            remap_expression(expression, transform);
            remap_type_annotation(target_type, transform);
        }
        Expression::Ternary {
            span,
            condition,
            then_branch,
            else_branch,
        } => {
            transform.apply(span);
            remap_expression(condition, transform);
            remap_expression(then_branch, transform);
            remap_expression(else_branch, transform);
        }
        Expression::Lambda {
            span,
            captures,
            parameters,
            body,
        } => {
            transform.apply(span);
            remap_span_list(captures, transform);
            for param in parameters {
                remap_parameter(param, transform);
            }
            match body {
                LambdaBody::Expression(inner) => remap_expression(inner, transform),
                LambdaBody::Block(block) => remap_block(block, transform),
            }
        }
        Expression::Sizeof { span, target_type } | Expression::Default { span, target_type } => {
            transform.apply(span);
            remap_type_annotation(target_type, transform);
        }
        Expression::Block {
            span,
            statements,
            result,
        } => {
            transform.apply(span);
            for stmt in statements {
                remap_statement(stmt, transform);
            }
            if let Some(res_expr) = result {
                remap_expression(res_expr, transform);
            }
        }
    }
}

fn remap_block(block: &mut BlockStatement, transform: SpanTransform) {
    transform.apply(&mut block.span);
    remap_attributes(&mut block.attributes, transform);
    for stmt in &mut block.statements {
        remap_statement(stmt, transform);
    }
}

fn remap_statement(stmt: &mut Statement, transform: SpanTransform) {
    match stmt {
        Statement::Block(block) => remap_block(block, transform),
        Statement::If(if_stmt) => {
            transform.apply(&mut if_stmt.span);
            remap_expression(&mut if_stmt.condition, transform);
            remap_statement(&mut if_stmt.then_branch, transform);
            if let Some(else_branch) = &mut if_stmt.else_branch {
                remap_statement(else_branch, transform);
            }
        }
        Statement::While(while_stmt) => {
            transform.apply(&mut while_stmt.span);
            remap_expression(&mut while_stmt.condition, transform);
            remap_statement(&mut while_stmt.body, transform);
        }
        Statement::DoWhile(do_while) => {
            transform.apply(&mut do_while.span);
            remap_statement(&mut do_while.body, transform);
            remap_expression(&mut do_while.condition, transform);
        }
        Statement::For(for_stmt) => {
            transform.apply(&mut for_stmt.span);
            if let Some(init) = &mut for_stmt.initializer {
                remap_statement(init, transform);
            }
            if let Some(cond) = &mut for_stmt.condition {
                remap_expression(cond, transform);
            }
            if let Some(upd) = &mut for_stmt.update {
                remap_expression(upd, transform);
            }
            remap_statement(&mut for_stmt.body, transform);
        }
        Statement::Switch(switch_stmt) => {
            transform.apply(&mut switch_stmt.span);
            remap_expression(&mut switch_stmt.discriminant, transform);
            for case_clause in &mut switch_stmt.cases {
                transform.apply(&mut case_clause.span);
                remap_expression(&mut case_clause.case_value, transform);
                for inner_stmt in &mut case_clause.statements {
                    remap_statement(inner_stmt, transform);
                }
            }
            if let Some(default_stmts) = &mut switch_stmt.default_case {
                for inner_stmt in default_stmts {
                    remap_statement(inner_stmt, transform);
                }
            }
        }
        Statement::Try(try_stmt) => {
            transform.apply(&mut try_stmt.span);
            remap_block(&mut try_stmt.try_block, transform);
            for catch_clause in &mut try_stmt.catch_clauses {
                transform.apply(&mut catch_clause.span);
                transform.apply(&mut catch_clause.variable_name);
                remap_type_annotation(&mut catch_clause.exception_type, transform);
                remap_block(&mut catch_clause.block, transform);
            }
            if let Some(finally_block) = &mut try_stmt.finally_block {
                remap_block(finally_block, transform);
            }
        }
        Statement::Throw(throw_stmt) => {
            transform.apply(&mut throw_stmt.span);
            remap_expression(&mut throw_stmt.expression, transform);
        }
        Statement::Return(ret_stmt) => {
            transform.apply(&mut ret_stmt.span);
            if let Some(val_expr) = &mut ret_stmt.value {
                remap_expression(val_expr, transform);
            }
        }
        Statement::Break(break_stmt) => transform.apply(&mut break_stmt.span),
        Statement::Continue(cont_stmt) => transform.apply(&mut cont_stmt.span),
        Statement::VariableDeclaration(var_decl) => {
            transform.apply(&mut var_decl.span);
            transform.apply(&mut var_decl.name_span);
            remap_type_annotation(&mut var_decl.var_type, transform);
            if let Some(init_expr) = &mut var_decl.initializer {
                remap_expression(init_expr, transform);
            }
        }
        Statement::Expression(expr_stmt) => {
            transform.apply(&mut expr_stmt.span);
            remap_expression(&mut expr_stmt.expression, transform);
        }
        Statement::Assert(assert_stmt) => {
            transform.apply(&mut assert_stmt.span);
            remap_expression(&mut assert_stmt.condition, transform);
            if let Some(msg_expr) = &mut assert_stmt.message {
                remap_expression(msg_expr, transform);
            }
        }
        Statement::Exit(exit_stmt) => {
            transform.apply(&mut exit_stmt.span);
            remap_expression(&mut exit_stmt.code, transform);
        }
        Statement::Declaration(decl) => remap_declaration(decl, transform),
    }
}

fn remap_generic_parameter(param: &mut GenericParameter, transform: SpanTransform) {
    transform.apply(&mut param.span);
    transform.apply(&mut param.name_span);
    for bound in &mut param.bounds {
        remap_type_annotation(bound, transform);
    }
}

fn remap_attributes(attributes: &mut [AttributeAnnotation], transform: SpanTransform) {
    for attr in attributes {
        transform.apply(&mut attr.span);
        transform.apply(&mut attr.path_span);
        for type_arg in &mut attr.type_args {
            remap_type_annotation(type_arg, transform);
        }
        for arg in &mut attr.args {
            transform.apply(&mut arg.span);
            if let Some(name_span) = &mut arg.name_span {
                transform.apply(name_span);
            }
            remap_expression(&mut arg.value, transform);
        }
    }
}

fn remap_parameter(param: &mut Parameter, transform: SpanTransform) {
    transform.apply(&mut param.span);
    transform.apply(&mut param.name_span);
    remap_type_annotation(&mut param.param_type, transform);
    if let Some(default_val) = &mut param.default_value {
        remap_expression(default_val, transform);
    }
    remap_attributes(&mut param.attributes, transform);
}

fn remap_field(field: &mut FieldDeclaration, transform: SpanTransform) {
    transform.apply(&mut field.span);
    remap_span_list(&mut field.namespace_path, transform);
    transform.apply(&mut field.name_span);
    remap_type_annotation(&mut field.field_type, transform);
    if let Some(init_expr) = &mut field.initializer {
        remap_expression(init_expr, transform);
    }
    remap_attributes(&mut field.attributes, transform);
}

fn remap_method(method: &mut MethodDeclaration, transform: SpanTransform) {
    transform.apply(&mut method.span);
    remap_span_list(&mut method.namespace_path, transform);
    transform.apply(&mut method.name_span);
    remap_type_annotation(&mut method.return_type, transform);
    for generic_param in &mut method.generic_params {
        remap_generic_parameter(generic_param, transform);
    }
    for param in &mut method.parameters {
        remap_parameter(param, transform);
    }
    if let Some(body) = &mut method.body {
        remap_block(body, transform);
    }
    remap_attributes(&mut method.attributes, transform);
}

fn remap_constructor(ctor: &mut ConstructorDeclaration, transform: SpanTransform) {
    transform.apply(&mut ctor.span);
    transform.apply(&mut ctor.name_span);
    for param in &mut ctor.parameters {
        remap_parameter(param, transform);
    }
    if let Some(super_args) = &mut ctor.super_call_args {
        for arg in super_args {
            remap_expression(arg, transform);
        }
    }
    remap_block(&mut ctor.body, transform);
    remap_attributes(&mut ctor.attributes, transform);
}

fn remap_destructor(dtor: &mut DestructorDeclaration, transform: SpanTransform) {
    transform.apply(&mut dtor.span);
    transform.apply(&mut dtor.name_span);
    remap_block(&mut dtor.body, transform);
    remap_attributes(&mut dtor.attributes, transform);
}

fn remap_operator(op_decl: &mut OperatorDeclaration, transform: SpanTransform) {
    transform.apply(&mut op_decl.span);
    transform.apply(&mut op_decl.operator_span);
    for param in &mut op_decl.parameters {
        remap_parameter(param, transform);
    }
    remap_type_annotation(&mut op_decl.return_type, transform);
    remap_block(&mut op_decl.body, transform);
    remap_attributes(&mut op_decl.attributes, transform);
}

fn remap_enum(enum_decl: &mut EnumDeclaration, transform: SpanTransform) {
    transform.apply(&mut enum_decl.span);
    remap_span_list(&mut enum_decl.namespace_path, transform);
    transform.apply(&mut enum_decl.name_span);
    for EnumVariant {
        span,
        name_span,
        explicit_value,
        attributes,
    } in &mut enum_decl.variants
    {
        transform.apply(span);
        transform.apply(name_span);
        if let Some(val_expr) = explicit_value {
            remap_expression(val_expr, transform);
        }
        remap_attributes(attributes, transform);
    }
    remap_attributes(&mut enum_decl.attributes, transform);
}

fn remap_interface(iface_decl: &mut InterfaceDeclaration, transform: SpanTransform) {
    transform.apply(&mut iface_decl.span);
    remap_span_list(&mut iface_decl.namespace_path, transform);
    transform.apply(&mut iface_decl.name_span);
    for generic_param in &mut iface_decl.generic_params {
        remap_generic_parameter(generic_param, transform);
    }
    for super_iface in &mut iface_decl.super_interfaces {
        remap_type_annotation(super_iface, transform);
    }
    for method in &mut iface_decl.methods {
        remap_method(method, transform);
    }
    remap_attributes(&mut iface_decl.attributes, transform);
}

fn remap_class(class_decl: &mut ClassDeclaration, transform: SpanTransform) {
    transform.apply(&mut class_decl.span);
    remap_span_list(&mut class_decl.namespace_path, transform);
    transform.apply(&mut class_decl.name_span);
    for generic_param in &mut class_decl.generic_params {
        remap_generic_parameter(generic_param, transform);
    }
    if let Some(super_cls) = &mut class_decl.super_class {
        remap_type_annotation(super_cls, transform);
    }
    for iface in &mut class_decl.interfaces {
        remap_type_annotation(iface, transform);
    }
    for member in &mut class_decl.members {
        match member {
            ClassMember::Field(field) => remap_field(field, transform),
            ClassMember::Method(method) => remap_method(method, transform),
            ClassMember::Constructor(ctor) => remap_constructor(ctor, transform),
            ClassMember::Destructor(dtor) => remap_destructor(dtor, transform),
            ClassMember::Operator(op_decl) => remap_operator(op_decl, transform),
            ClassMember::Enum(enum_decl) => remap_enum(enum_decl, transform),
            ClassMember::Class(nested_cls) => remap_class(nested_cls, transform),
            ClassMember::Interface(nested_iface) => {
                remap_interface(nested_iface, transform);
            }
        }
    }
    remap_attributes(&mut class_decl.attributes, transform);
}

fn remap_declaration(decl: &mut Declaration, transform: SpanTransform) {
    match decl {
        Declaration::Class(cls) => remap_class(cls, transform),
        Declaration::Interface(iface) => remap_interface(iface, transform),
        Declaration::Enum(enum_decl) => remap_enum(enum_decl, transform),
        Declaration::Field(field) => remap_field(field, transform),
        Declaration::Method(method) => remap_method(method, transform),
        Declaration::Constructor(ctor) => remap_constructor(ctor, transform),
        Declaration::Destructor(dtor) => remap_destructor(dtor, transform),
        Declaration::Operator(op_decl) => remap_operator(op_decl, transform),
    }
}

/// Remaps `source_id` and every embedded `Span.id` inside a deserialized external [`ProgramAst`]
/// so source slicing during generic monomorphization and diagnostics resolves against the external
/// file entry instead of slot `0`.
pub fn remap_program_ast_source_id(program: &mut ProgramAst, target_source_id: u16) {
    let transform = SpanTransform {
        target_source_id,
        sub_offset: 0,
        add_offset: 0,
    };
    program.source_id = target_source_id;
    transform.apply(&mut program.span);
    if let Some(PackageStatement { span, path }) = &mut program.package {
        transform.apply(span);
        remap_span_list(path, transform);
    }
    for ImportStatement {
        span, path, alias, ..
    } in &mut program.imports
    {
        transform.apply(span);
        remap_span_list(path, transform);
        if let Some(alias_span) = alias {
            transform.apply(alias_span);
        }
    }
    for AliasStatement {
        span,
        namespace_path,
        name_span,
        generic_params,
        target_type,
    } in &mut program.aliases
    {
        transform.apply(span);
        remap_span_list(namespace_path, transform);
        transform.apply(name_span);
        remap_span_list(generic_params, transform);
        remap_type_annotation(target_type, transform);
    }
    for decl in &mut program.declarations {
        remap_declaration(decl, transform);
    }
}

/// Remaps `source_id` and shifts byte offsets on a deserialized `BlockStatement`.
pub fn remap_block_spans(block: &mut BlockStatement, transform: SpanTransform) {
    remap_block(block, transform);
}

/// Remaps `source_id` and shifts byte offsets on a deserialized `Expression`.
pub fn remap_expression_spans(expression: &mut Expression, transform: SpanTransform) {
    remap_expression(expression, transform);
}
