//! Recursive AST coordinate source-ID remapper for deserialized external `ProgramAst` payloads.

#![forbid(unsafe_code)]

use crate::phases::lexing::Span;
use crate::phases::parser::statements::{
    AliasStatement, BlockStatement, ClassDeclaration, ClassMember, ConstructorDeclaration,
    Declaration, DestructorDeclaration, EnumDeclaration, EnumVariant, Expression, FieldDeclaration,
    GenericParameter, ImportStatement, InterfaceDeclaration, LambdaBody, MethodDeclaration,
    OperatorDeclaration, PackageStatement, Parameter, ProgramAst, Statement, TypeAnnotation,
};

fn remap_span_list(spans: &mut [Span], target_source_id: u16) {
    for span_item in spans {
        span_item.id = target_source_id;
    }
}

fn remap_type_annotation(annotation: &mut TypeAnnotation, target_source_id: u16) {
    match annotation {
        TypeAnnotation::Primitive { span, .. } => {
            span.id = target_source_id;
        }
        TypeAnnotation::Named { span, path } => {
            span.id = target_source_id;
            remap_span_list(path, target_source_id);
        }
        TypeAnnotation::Generic {
            span,
            base,
            arguments,
        } => {
            span.id = target_source_id;
            remap_type_annotation(base, target_source_id);
            for arg in arguments {
                remap_type_annotation(arg, target_source_id);
            }
        }
        TypeAnnotation::Array {
            span, element_type, ..
        } => {
            span.id = target_source_id;
            remap_type_annotation(element_type, target_source_id);
        }
        TypeAnnotation::Tuple { span, elements } => {
            span.id = target_source_id;
            for elem in elements {
                remap_type_annotation(elem, target_source_id);
            }
        }
        TypeAnnotation::FunctionPointer {
            span,
            return_type,
            parameters,
        } => {
            span.id = target_source_id;
            remap_type_annotation(return_type, target_source_id);
            for param in parameters {
                remap_type_annotation(param, target_source_id);
            }
        }
    }
}

fn remap_expression(expr: &mut Expression, target_source_id: u16) {
    match expr {
        Expression::Literal { span, .. } | Expression::Identifier { span } => {
            span.id = target_source_id;
        }
        Expression::Binary {
            span, left, right, ..
        } => {
            span.id = target_source_id;
            remap_expression(left, target_source_id);
            remap_expression(right, target_source_id);
        }
        Expression::Unary { span, operand, .. } => {
            span.id = target_source_id;
            remap_expression(operand, target_source_id);
        }
        Expression::Assignment {
            span,
            target,
            value,
            ..
        } => {
            span.id = target_source_id;
            remap_expression(target, target_source_id);
            remap_expression(value, target_source_id);
        }
        Expression::MemberAccess {
            span,
            object,
            member_span,
            ..
        } => {
            span.id = target_source_id;
            member_span.id = target_source_id;
            remap_expression(object, target_source_id);
        }
        Expression::MethodCall {
            span,
            callee,
            generic_arguments,
            arguments,
        } => {
            span.id = target_source_id;
            remap_expression(callee, target_source_id);
            for generic_arg in generic_arguments {
                remap_type_annotation(generic_arg, target_source_id);
            }
            for arg in arguments {
                remap_expression(arg, target_source_id);
            }
        }
        Expression::ArrayAccess { span, array, index } => {
            span.id = target_source_id;
            remap_expression(array, target_source_id);
            remap_expression(index, target_source_id);
        }
        Expression::ArrayCreation {
            span,
            element_type,
            size,
        } => {
            span.id = target_source_id;
            remap_type_annotation(element_type, target_source_id);
            remap_expression(size, target_source_id);
        }
        Expression::ArrayLiteral { span, elements }
        | Expression::TupleCreation { span, elements } => {
            span.id = target_source_id;
            for elem in elements {
                remap_expression(elem, target_source_id);
            }
        }
        Expression::NewInstance {
            span,
            instance_type,
            arguments,
        } => {
            span.id = target_source_id;
            remap_type_annotation(instance_type, target_source_id);
            for arg in arguments {
                remap_expression(arg, target_source_id);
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
            span.id = target_source_id;
            remap_expression(expression, target_source_id);
            remap_type_annotation(target_type, target_source_id);
        }
        Expression::Ternary {
            span,
            condition,
            then_branch,
            else_branch,
        } => {
            span.id = target_source_id;
            remap_expression(condition, target_source_id);
            remap_expression(then_branch, target_source_id);
            remap_expression(else_branch, target_source_id);
        }
        Expression::Lambda {
            span,
            captures,
            parameters,
            body,
        } => {
            span.id = target_source_id;
            remap_span_list(captures, target_source_id);
            for param in parameters {
                remap_parameter(param, target_source_id);
            }
            match body {
                LambdaBody::Expression(inner) => remap_expression(inner, target_source_id),
                LambdaBody::Block(block) => remap_block(block, target_source_id),
            }
        }
        Expression::Sizeof { span, target_type } | Expression::Default { span, target_type } => {
            span.id = target_source_id;
            remap_type_annotation(target_type, target_source_id);
        }
        Expression::Block {
            span,
            statements,
            result,
        } => {
            span.id = target_source_id;
            for stmt in statements {
                remap_statement(stmt, target_source_id);
            }
            if let Some(res_expr) = result {
                remap_expression(res_expr, target_source_id);
            }
        }
    }
}

fn remap_block(block: &mut BlockStatement, target_source_id: u16) {
    block.span.id = target_source_id;
    for stmt in &mut block.statements {
        remap_statement(stmt, target_source_id);
    }
}

fn remap_statement(stmt: &mut Statement, target_source_id: u16) {
    match stmt {
        Statement::Block(block) => remap_block(block, target_source_id),
        Statement::If(if_stmt) => {
            if_stmt.span.id = target_source_id;
            remap_expression(&mut if_stmt.condition, target_source_id);
            remap_statement(&mut if_stmt.then_branch, target_source_id);
            if let Some(else_branch) = &mut if_stmt.else_branch {
                remap_statement(else_branch, target_source_id);
            }
        }
        Statement::While(while_stmt) => {
            while_stmt.span.id = target_source_id;
            remap_expression(&mut while_stmt.condition, target_source_id);
            remap_statement(&mut while_stmt.body, target_source_id);
        }
        Statement::DoWhile(do_while) => {
            do_while.span.id = target_source_id;
            remap_statement(&mut do_while.body, target_source_id);
            remap_expression(&mut do_while.condition, target_source_id);
        }
        Statement::For(for_stmt) => {
            for_stmt.span.id = target_source_id;
            if let Some(init) = &mut for_stmt.initializer {
                remap_statement(init, target_source_id);
            }
            if let Some(cond) = &mut for_stmt.condition {
                remap_expression(cond, target_source_id);
            }
            if let Some(upd) = &mut for_stmt.update {
                remap_expression(upd, target_source_id);
            }
            remap_statement(&mut for_stmt.body, target_source_id);
        }
        Statement::Switch(switch_stmt) => {
            switch_stmt.span.id = target_source_id;
            remap_expression(&mut switch_stmt.discriminant, target_source_id);
            for case_clause in &mut switch_stmt.cases {
                case_clause.span.id = target_source_id;
                remap_expression(&mut case_clause.case_value, target_source_id);
                for inner_stmt in &mut case_clause.statements {
                    remap_statement(inner_stmt, target_source_id);
                }
            }
            if let Some(default_stmts) = &mut switch_stmt.default_case {
                for inner_stmt in default_stmts {
                    remap_statement(inner_stmt, target_source_id);
                }
            }
        }
        Statement::Try(try_stmt) => {
            try_stmt.span.id = target_source_id;
            remap_block(&mut try_stmt.try_block, target_source_id);
            for catch_clause in &mut try_stmt.catch_clauses {
                catch_clause.span.id = target_source_id;
                catch_clause.variable_name.id = target_source_id;
                remap_type_annotation(&mut catch_clause.exception_type, target_source_id);
                remap_block(&mut catch_clause.block, target_source_id);
            }
            if let Some(finally_block) = &mut try_stmt.finally_block {
                remap_block(finally_block, target_source_id);
            }
        }
        Statement::Throw(throw_stmt) => {
            throw_stmt.span.id = target_source_id;
            remap_expression(&mut throw_stmt.expression, target_source_id);
        }
        Statement::Return(ret_stmt) => {
            ret_stmt.span.id = target_source_id;
            if let Some(val_expr) = &mut ret_stmt.value {
                remap_expression(val_expr, target_source_id);
            }
        }
        Statement::Break(break_stmt) => break_stmt.span.id = target_source_id,
        Statement::Continue(cont_stmt) => cont_stmt.span.id = target_source_id,
        Statement::VariableDeclaration(var_decl) => {
            var_decl.span.id = target_source_id;
            var_decl.name_span.id = target_source_id;
            remap_type_annotation(&mut var_decl.var_type, target_source_id);
            if let Some(init_expr) = &mut var_decl.initializer {
                remap_expression(init_expr, target_source_id);
            }
        }
        Statement::Expression(expr_stmt) => {
            expr_stmt.span.id = target_source_id;
            remap_expression(&mut expr_stmt.expression, target_source_id);
        }
        Statement::Assert(assert_stmt) => {
            assert_stmt.span.id = target_source_id;
            remap_expression(&mut assert_stmt.condition, target_source_id);
            if let Some(msg_expr) = &mut assert_stmt.message {
                remap_expression(msg_expr, target_source_id);
            }
        }
        Statement::Exit(exit_stmt) => {
            exit_stmt.span.id = target_source_id;
            remap_expression(&mut exit_stmt.code, target_source_id);
        }
        Statement::Declaration(decl) => remap_declaration(decl, target_source_id),
    }
}

fn remap_generic_parameter(param: &mut GenericParameter, target_source_id: u16) {
    param.span.id = target_source_id;
    param.name_span.id = target_source_id;
    for bound in &mut param.bounds {
        remap_type_annotation(bound, target_source_id);
    }
}

fn remap_parameter(param: &mut Parameter, target_source_id: u16) {
    param.span.id = target_source_id;
    param.name_span.id = target_source_id;
    remap_type_annotation(&mut param.param_type, target_source_id);
    if let Some(default_val) = &mut param.default_value {
        remap_expression(default_val, target_source_id);
    }
}

fn remap_field(field: &mut FieldDeclaration, target_source_id: u16) {
    field.span.id = target_source_id;
    remap_span_list(&mut field.namespace_path, target_source_id);
    field.name_span.id = target_source_id;
    remap_type_annotation(&mut field.field_type, target_source_id);
    if let Some(init_expr) = &mut field.initializer {
        remap_expression(init_expr, target_source_id);
    }
}

fn remap_method(method: &mut MethodDeclaration, target_source_id: u16) {
    method.span.id = target_source_id;
    remap_span_list(&mut method.namespace_path, target_source_id);
    method.name_span.id = target_source_id;
    remap_type_annotation(&mut method.return_type, target_source_id);
    for generic_param in &mut method.generic_params {
        remap_generic_parameter(generic_param, target_source_id);
    }
    for param in &mut method.parameters {
        remap_parameter(param, target_source_id);
    }
    if let Some(body) = &mut method.body {
        remap_block(body, target_source_id);
    }
}

fn remap_constructor(ctor: &mut ConstructorDeclaration, target_source_id: u16) {
    ctor.span.id = target_source_id;
    ctor.name_span.id = target_source_id;
    for param in &mut ctor.parameters {
        remap_parameter(param, target_source_id);
    }
    if let Some(super_args) = &mut ctor.super_call_args {
        for arg in super_args {
            remap_expression(arg, target_source_id);
        }
    }
    remap_block(&mut ctor.body, target_source_id);
}

fn remap_destructor(dtor: &mut DestructorDeclaration, target_source_id: u16) {
    dtor.span.id = target_source_id;
    dtor.name_span.id = target_source_id;
    remap_block(&mut dtor.body, target_source_id);
}

fn remap_operator(op_decl: &mut OperatorDeclaration, target_source_id: u16) {
    op_decl.span.id = target_source_id;
    op_decl.operator_span.id = target_source_id;
    for param in &mut op_decl.parameters {
        remap_parameter(param, target_source_id);
    }
    remap_type_annotation(&mut op_decl.return_type, target_source_id);
    remap_block(&mut op_decl.body, target_source_id);
}

fn remap_enum(enum_decl: &mut EnumDeclaration, target_source_id: u16) {
    enum_decl.span.id = target_source_id;
    remap_span_list(&mut enum_decl.namespace_path, target_source_id);
    enum_decl.name_span.id = target_source_id;
    for EnumVariant {
        span,
        name_span,
        explicit_value,
    } in &mut enum_decl.variants
    {
        span.id = target_source_id;
        name_span.id = target_source_id;
        if let Some(val_expr) = explicit_value {
            remap_expression(val_expr, target_source_id);
        }
    }
}

fn remap_interface(iface_decl: &mut InterfaceDeclaration, target_source_id: u16) {
    iface_decl.span.id = target_source_id;
    remap_span_list(&mut iface_decl.namespace_path, target_source_id);
    iface_decl.name_span.id = target_source_id;
    for generic_param in &mut iface_decl.generic_params {
        remap_generic_parameter(generic_param, target_source_id);
    }
    for super_iface in &mut iface_decl.super_interfaces {
        remap_type_annotation(super_iface, target_source_id);
    }
    for method in &mut iface_decl.methods {
        remap_method(method, target_source_id);
    }
}

fn remap_class(class_decl: &mut ClassDeclaration, target_source_id: u16) {
    class_decl.span.id = target_source_id;
    remap_span_list(&mut class_decl.namespace_path, target_source_id);
    class_decl.name_span.id = target_source_id;
    for generic_param in &mut class_decl.generic_params {
        remap_generic_parameter(generic_param, target_source_id);
    }
    if let Some(super_cls) = &mut class_decl.super_class {
        remap_type_annotation(super_cls, target_source_id);
    }
    for iface in &mut class_decl.interfaces {
        remap_type_annotation(iface, target_source_id);
    }
    for member in &mut class_decl.members {
        match member {
            ClassMember::Field(field) => remap_field(field, target_source_id),
            ClassMember::Method(method) => remap_method(method, target_source_id),
            ClassMember::Constructor(ctor) => remap_constructor(ctor, target_source_id),
            ClassMember::Destructor(dtor) => remap_destructor(dtor, target_source_id),
            ClassMember::Operator(op_decl) => remap_operator(op_decl, target_source_id),
            ClassMember::Enum(enum_decl) => remap_enum(enum_decl, target_source_id),
            ClassMember::Class(nested_cls) => remap_class(nested_cls, target_source_id),
            ClassMember::Interface(nested_iface) => {
                remap_interface(nested_iface, target_source_id);
            }
        }
    }
}

fn remap_declaration(decl: &mut Declaration, target_source_id: u16) {
    match decl {
        Declaration::Class(cls) => remap_class(cls, target_source_id),
        Declaration::Interface(iface) => remap_interface(iface, target_source_id),
        Declaration::Enum(enum_decl) => remap_enum(enum_decl, target_source_id),
        Declaration::Field(field) => remap_field(field, target_source_id),
        Declaration::Method(method) => remap_method(method, target_source_id),
        Declaration::Constructor(ctor) => remap_constructor(ctor, target_source_id),
        Declaration::Destructor(dtor) => remap_destructor(dtor, target_source_id),
        Declaration::Operator(op_decl) => remap_operator(op_decl, target_source_id),
    }
}

/// Remaps `source_id` and every embedded `Span.id` inside a deserialized external [`ProgramAst`]
/// so source slicing during generic monomorphization and diagnostics resolves against the external
/// file entry instead of slot `0`.
pub fn remap_program_ast_source_id(program: &mut ProgramAst, target_source_id: u16) {
    program.source_id = target_source_id;
    program.span.id = target_source_id;
    if let Some(PackageStatement { span, path }) = &mut program.package {
        span.id = target_source_id;
        remap_span_list(path, target_source_id);
    }
    for ImportStatement {
        span, path, alias, ..
    } in &mut program.imports
    {
        span.id = target_source_id;
        remap_span_list(path, target_source_id);
        if let Some(alias_span) = alias {
            alias_span.id = target_source_id;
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
        span.id = target_source_id;
        remap_span_list(namespace_path, target_source_id);
        name_span.id = target_source_id;
        remap_span_list(generic_params, target_source_id);
        remap_type_annotation(target_type, target_source_id);
    }
    for decl in &mut program.declarations {
        remap_declaration(decl, target_source_id);
    }
}
