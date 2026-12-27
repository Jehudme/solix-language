//! Pass 3: Detailed AST statement and expression type checking, scoping, overload resolution, and generic instantiation.

#![forbid(unsafe_code)]

use crate::BindingError;
use crate::phases::binder::layout::ClassLayout;
use crate::phases::binder::monomorphizer::GenericBlueprintRegistry;
use crate::phases::binder::passes::pass1_symbol_discovery::{
    compute_effective_package, extract_namespace_path,
};
use crate::phases::binder::symbols::{LocalSymbolEntry, SymbolEntry, SymbolId, SymbolTable};
use crate::phases::binder::type_resolver::resolve_type_annotation;
use crate::phases::lexing::{Span, TokenKind};
use crate::phases::parser::statements::Statement;
use crate::phases::parser::statements::control_flow::*;
use crate::phases::parser::statements::declarations::*;
use crate::phases::parser::statements::expressions::*;
use crate::phases::parser::statements::types::TypeAnnotation;
use crate::phases::parser::visitor::AstVisitor;
use solix_common::{PrimitiveKind, Type};
use std::collections::{HashMap, HashSet};

fn evaluate_integer_constant(expression: &Expression) -> Option<i64> {
    match expression {
        Expression::Literal {
            value: LiteralValue::Int(literal_value),
            ..
        } => Some(*literal_value),
        Expression::Literal {
            value: LiteralValue::UInt(literal_value),
            ..
        } => i64::try_from(*literal_value).ok(),
        Expression::Unary {
            operator: TokenKind::OperatorMinus,
            operand,
            ..
        } => {
            evaluate_integer_constant(operand).and_then(|operand_value| operand_value.checked_neg())
        }
        Expression::Unary {
            operator: TokenKind::OperatorPlus,
            operand,
            ..
        } => evaluate_integer_constant(operand),
        Expression::Unary {
            operator: TokenKind::OperatorBitwiseNot,
            operand,
            ..
        } => evaluate_integer_constant(operand).map(|operand_value| !operand_value),
        Expression::Binary {
            operator,
            left,
            right,
            ..
        } => {
            let left_value = evaluate_integer_constant(left)?;
            let right_value = evaluate_integer_constant(right)?;
            match operator {
                TokenKind::OperatorPlus => left_value.checked_add(right_value),
                TokenKind::OperatorMinus => left_value.checked_sub(right_value),
                TokenKind::OperatorMultiply => left_value.checked_mul(right_value),
                TokenKind::OperatorDivide => {
                    if right_value == 0 {
                        None
                    } else {
                        left_value.checked_div(right_value)
                    }
                }
                TokenKind::OperatorModulo => {
                    if right_value == 0 {
                        None
                    } else {
                        left_value.checked_rem(right_value)
                    }
                }
                TokenKind::OperatorShiftLeft => {
                    if !(0..64).contains(&right_value) {
                        None
                    } else {
                        left_value.checked_shl(right_value as u32)
                    }
                }
                TokenKind::OperatorShiftRight => {
                    if !(0..64).contains(&right_value) {
                        None
                    } else {
                        left_value.checked_shr(right_value as u32)
                    }
                }
                TokenKind::PunctuationAmpersand => Some(left_value & right_value),
                TokenKind::OperatorBitwiseOr => Some(left_value | right_value),
                TokenKind::OperatorBitwiseXor => Some(left_value ^ right_value),
                _ => None,
            }
        }
        _ => None,
    }
}

fn is_constant_expression_with_context(
    expression: &Expression,
    source_text: &str,
    symbol_table: &SymbolTable,
    resolved_symbols: &HashMap<Span, SymbolId>,
    source_id: u16,
) -> bool {
    match expression {
        Expression::Literal { .. } => true,
        Expression::Identifier { span } => {
            if let Some(sym_id) = resolved_symbols.get(span)
                && let Some(entry) = symbol_table.get_symbol(*sym_id)
            {
                return entry.is_const || matches!(entry.symbol_type, Type::Enum { .. });
            }
            let Some(name) = source_text.get(span.start as usize..span.end as usize) else {
                return false;
            };
            if let Some(local) = symbol_table
                .local_symbols
                .iter()
                .rev()
                .find(|loc| loc.source_id == source_id && loc.name == name)
            {
                return local.is_const;
            }
            symbol_table
                .resolve_symbol(source_id, name)
                .and_then(|sym_id| symbol_table.get_symbol(sym_id))
                .is_some_and(|entry| entry.is_const)
        }
        Expression::Sizeof { .. } => true,
        Expression::Default { .. } => true,
        Expression::Cast {
            expression: inner_expression,
            ..
        } => is_constant_expression_with_context(
            inner_expression,
            source_text,
            symbol_table,
            resolved_symbols,
            source_id,
        ),
        Expression::MemberAccess {
            span,
            object: inner_object,
            member_span,
            ..
        } => {
            if let Some(sym_id) = resolved_symbols
                .get(span)
                .or_else(|| resolved_symbols.get(member_span))
                && let Some(entry) = symbol_table.get_symbol(*sym_id)
            {
                if entry.is_const {
                    return true;
                }
                if let Some(parent_id) = entry.parent_symbol
                    && let Some(parent) = symbol_table.get_symbol(parent_id)
                    && matches!(parent.symbol_type, Type::Enum { .. })
                {
                    return true;
                }
            }
            if let Some(base_path) = get_qualified_member_path(inner_object, source_text)
                && let Some(member_name) =
                    source_text.get(member_span.start as usize..member_span.end as usize)
                && let Some(owner_id) = symbol_table.resolve_symbol(source_id, &base_path)
                && let Some(owner) = symbol_table.get_symbol(owner_id)
            {
                if matches!(owner.symbol_type, Type::Enum { .. }) {
                    return true;
                }
                if owner.members.iter().any(|&child_id| {
                    symbol_table.get_symbol(child_id).is_some_and(|child| {
                        child.name == member_name
                            && (child.is_const
                                || child.is_static
                                    && matches!(child.symbol_type, Type::Enum { .. }))
                    })
                }) {
                    return true;
                }
            }
            false
        }
        Expression::Unary {
            operand: operand_expression,
            ..
        } => is_constant_expression_with_context(
            operand_expression,
            source_text,
            symbol_table,
            resolved_symbols,
            source_id,
        ),
        Expression::Binary {
            left: left_operand,
            right: right_operand,
            operator,
            ..
        } => {
            if matches!(
                operator,
                TokenKind::OperatorDivide | TokenKind::OperatorModulo
            ) && let Some(right_constant_value) = evaluate_integer_constant(right_operand)
                && right_constant_value == 0
            {
                return false;
            }
            is_constant_expression_with_context(
                left_operand,
                source_text,
                symbol_table,
                resolved_symbols,
                source_id,
            ) && is_constant_expression_with_context(
                right_operand,
                source_text,
                symbol_table,
                resolved_symbols,
                source_id,
            )
        }
        Expression::Ternary {
            condition: condition_expression,
            then_branch: then_branch_expression,
            else_branch: else_branch_expression,
            ..
        } => {
            is_constant_expression_with_context(
                condition_expression,
                source_text,
                symbol_table,
                resolved_symbols,
                source_id,
            ) && is_constant_expression_with_context(
                then_branch_expression,
                source_text,
                symbol_table,
                resolved_symbols,
                source_id,
            ) && is_constant_expression_with_context(
                else_branch_expression,
                source_text,
                symbol_table,
                resolved_symbols,
                source_id,
            )
        }
        _ => false,
    }
}

fn evaluate_switch_case_key(
    expr: &Expression,
    source_text: &str,
    resolved_symbols: &HashMap<Span, SymbolId>,
    symbol_table: &SymbolTable,
) -> Option<String> {
    if let Some(int_val) = evaluate_integer_constant(expr) {
        return Some(format!("__int:{int_val}"));
    }
    match expr {
        Expression::Literal { value, .. } => match value {
            LiteralValue::UInt(val) => Some(format!("__uint:{val}")),
            LiteralValue::Bool(flag) => Some(format!("__bool:{flag}")),
            LiteralValue::Char(ch) => Some(format!("__char:{}", *ch as u32)),
            LiteralValue::String(text) => Some(format!("__str:{text}")),
            LiteralValue::Float(num) => {
                let norm = if *num == 0.0 { 0.0_f64 } else { *num };
                Some(format!("__flt:{}", norm.to_bits()))
            }
            LiteralValue::Null => Some("__null".to_string()),
            LiteralValue::Int(val) => Some(format!("__int:{val}")),
        },
        Expression::Unary {
            operator: TokenKind::OperatorMinus,
            operand,
            ..
        } => {
            if let Expression::Literal {
                value: LiteralValue::Float(num),
                ..
            } = operand.as_ref()
            {
                let norm = if *num == 0.0 { 0.0_f64 } else { -*num };
                Some(format!("__flt:{}", norm.to_bits()))
            } else {
                None
            }
        }
        Expression::Identifier { span } => resolved_symbols
            .get(span)
            .and_then(|sym_id| symbol_table.get_symbol(*sym_id))
            .map(|entry| format!("__sym:{}", entry.fully_qualified_name)),
        Expression::MemberAccess {
            span, member_span, ..
        } => resolved_symbols
            .get(span)
            .or_else(|| resolved_symbols.get(member_span))
            .and_then(|sym_id| symbol_table.get_symbol(*sym_id))
            .map(|entry| format!("__sym:{}", entry.fully_qualified_name))
            .or_else(|| {
                get_qualified_member_path(expr, source_text).map(|p| format!("__path:{p}"))
            }),
        _ => None,
    }
}

/// Active lambda context tracking expected and actual return types within lambda bodies.
#[derive(Debug, Clone)]
pub struct LambdaContext {
    /// Return types collected from return statements within the lambda body.
    pub return_types: Vec<Type>,
    /// Expected return type propagated from contextual type hints, if available.
    pub expected_return: Option<Type>,
}

/// Semantic type checking and expression evaluation visitor traversing the parsed AST.
pub struct TypeCheckingVisitor<'ctx> {
    pub source_id: u16,
    pub source_text: &'ctx str,
    pub symbol_table: &'ctx mut SymbolTable,
    pub blueprint_registry: &'ctx mut GenericBlueprintRegistry,
    pub layouts: &'ctx mut HashMap<SymbolId, ClassLayout>,
    pub node_types: &'ctx mut HashMap<Span, Type>,
    pub resolved_symbols: &'ctx mut HashMap<Span, SymbolId>,
    pub errors: &'ctx mut Vec<BindingError>,
    pub current_class: Option<SymbolId>,
    pub current_class_generic_names: std::collections::HashSet<String>,
    pub current_method_generic_names: std::collections::HashSet<String>,
    pub current_generic_bounds: HashMap<String, Vec<Type>>,
    pub current_method_return_type: Option<Type>,
    pub is_static_method: bool,
    pub is_inside_destructor: bool,
    pub loop_depth: usize,
    pub switch_depth: usize,
    pub lambda_stack: Vec<LambdaContext>,
    pub next_vtable_id: &'ctx mut u32,
    pub source_texts: &'ctx [String],
    /// Local variable SymbolIds declared inside the current callable scope for definite assignment checks.
    pub tracked_locals: std::collections::HashSet<SymbolId>,
    /// Local variable SymbolIds definitely assigned along the current control-flow path.
    pub initialized_locals: std::collections::HashSet<SymbolId>,
    /// Temporarily holds the target `Identifier` span of a plain assignment so LHS writes do not trigger `E0272`.
    pub suppress_uninit_ident_check: Option<Span>,
    /// Enclosing lexical block or callable span for local variable scope tracking.
    pub current_scope_span: Option<Span>,
    /// Concrete generic parameter substitutions active when checking a monomorphized class body.
    pub type_substitutions: HashMap<String, Type>,
}

impl<'ctx> TypeCheckingVisitor<'ctx> {
    fn resolve_type(&self, annotation: &TypeAnnotation) -> Type {
        let resolved = resolve_type_annotation(
            self.source_id,
            self.source_text,
            annotation,
            self.symbol_table,
        );
        if self.type_substitutions.is_empty() {
            resolved
        } else {
            Self::substitute_type(&resolved, &self.type_substitutions)
        }
    }

    fn ensure_type_monomorphized(&mut self, target_type: &Type) {
        match target_type {
            Type::Class {
                symbol_name,
                type_arguments,
            } => {
                for type_arg in type_arguments {
                    self.ensure_type_monomorphized(type_arg);
                }
                if !type_arguments.is_empty()
                    && target_type.first_unresolved_name().is_none()
                    && let Err(errors) = self.blueprint_registry.monomorphize_class(
                        symbol_name,
                        type_arguments,
                        self.symbol_table,
                        self.layouts,
                        self.source_texts,
                        self.next_vtable_id,
                    )
                {
                    self.errors.extend(errors);
                }
            }
            Type::Array { element_type, .. } => self.ensure_type_monomorphized(element_type),
            Type::Tuple(elements) => {
                for elem in elements {
                    self.ensure_type_monomorphized(elem);
                }
            }
            Type::FunctionPointer {
                return_type,
                parameter_types,
            } => {
                self.ensure_type_monomorphized(return_type);
                for param in parameter_types {
                    self.ensure_type_monomorphized(param);
                }
            }
            Type::Alias { target_type, .. } => self.ensure_type_monomorphized(target_type),
            _ => {}
        }
    }
}

fn get_qualified_member_path(expression: &Expression, source_text: &str) -> Option<String> {
    match expression {
        Expression::Identifier { span } => source_text
            .get(span.start as usize..span.end as usize)
            .map(str::to_string),
        Expression::MemberAccess {
            object,
            member_span,
            ..
        } => {
            let base_path = get_qualified_member_path(object, source_text)?;
            let member_name =
                source_text.get(member_span.start as usize..member_span.end as usize)?;
            Some(format!("{base_path}::{member_name}"))
        }
        _ => None,
    }
}

impl<'ctx> TypeCheckingVisitor<'ctx> {
    fn resolve_inherited_operator_return_type(
        &self,
        class_name: &str,
        operator_name: &str,
    ) -> Option<Type> {
        let mut current_class_id = self
            .symbol_table
            .resolve_symbol(self.source_id, class_name)?;
        let mut visited = HashSet::new();
        while let Some(class_entry) = self.symbol_table.get_symbol(current_class_id) {
            if !visited.insert(current_class_id) {
                break;
            }
            for &child_id in &class_entry.members {
                if let Some(child_entry) = self.symbol_table.get_symbol(child_id)
                    && child_entry.name == operator_name
                    && let Type::FunctionPointer {
                        ref return_type, ..
                    } = child_entry.symbol_type
                {
                    return Some(*return_type.clone());
                }
            }
            match class_entry.parent_symbol {
                Some(parent_id) => current_class_id = parent_id,
                None => break,
            }
        }
        None
    }

    fn is_read_only_symbol(&self, symbol_entry: &SymbolEntry) -> bool {
        if self.symbol_table.scope_stack.iter().any(|lexical_scope| {
            lexical_scope
                .values()
                .any(|&identifier_id| identifier_id == symbol_entry.id)
        }) {
            return false;
        }

        if self.layouts.contains_key(&symbol_entry.id) {
            return true;
        }

        if let Some(parent_symbol_id) = symbol_entry.parent_symbol {
            if let Some(class_layout) = self.layouts.get(&parent_symbol_id) {
                if class_layout.method_slots.contains_key(&symbol_entry.name) {
                    return true;
                }
                if class_layout.field_offsets.contains_key(&symbol_entry.name)
                    || (symbol_entry.is_static
                        && !matches!(symbol_entry.symbol_type, Type::FunctionPointer { .. }))
                {
                    return false;
                }
            }
            if symbol_entry.name == solix_common::CTOR_SYMBOL
                || symbol_entry.name == solix_common::DTOR_SYMBOL
            {
                return true;
            }
        }

        if matches!(symbol_entry.symbol_type, Type::FunctionPointer { .. }) {
            return true;
        }

        if let Type::Enum { ref symbol_name } = symbol_entry.symbol_type
            && (symbol_name == &symbol_entry.name || symbol_name.ends_with(&symbol_entry.name))
        {
            return true;
        }

        matches!(
            symbol_entry.symbol_type,
            Type::Alias { ref alias_name, .. }
                if alias_name == &symbol_entry.name || alias_name.ends_with(&format!("::{}", symbol_entry.name))
        )
    }

    pub fn class_implements_equality_operator(&self, symbol_name: &str) -> bool {
        let simple_name = symbol_name.rsplit(['.', ':']).next().unwrap_or(symbol_name);
        for candidate in [symbol_name, simple_name] {
            if let Some(class_id) = self.symbol_table.resolve_symbol(self.source_id, candidate)
                && let Some(class_entry) = self.symbol_table.get_symbol(class_id)
            {
                for &child_id in &class_entry.members {
                    if let Some(child_entry) = self.symbol_table.get_symbol(child_id)
                        && (child_entry.name == "@op_==" || child_entry.name == "@op_!=")
                    {
                        return true;
                    }
                }
            }
        }
        false
    }
    /// Evaluates the semantic [`Type`] of an arbitrary expression.
    pub fn evaluate_expression_type(&mut self, expression: &Expression) -> Type {
        let span = expression.span();
        let evaluated_type = self.evaluate_expression_type_internal(expression);
        self.node_types.insert(span, evaluated_type.clone());
        evaluated_type
    }

    /// Evaluates the semantic [`Type`] of an expression, coercing literals if an expected target type is provided.
    pub fn evaluate_expression_with_expected(
        &mut self,
        expression: &Expression,
        expected_type: Option<&Type>,
    ) -> Type {
        let span = expression.span();
        if let Some(target_type) = expected_type
            && coerce_literal_node_type(self.node_types, expression, target_type)
        {
            return target_type.clone();
        }
        let mut evaluated_type = match expression {
            Expression::Lambda {
                captures,
                parameters,
                body,
                ..
            } => {
                self.validate_lambda_captures(captures);
                self.evaluate_lambda_with_expected(parameters, body, expected_type)
            }
            _ => self.evaluate_expression_type_internal(expression),
        };
        if let Some(target_type) = expected_type {
            let mut unbound_generics = Vec::new();
            Self::collect_generic_params(&evaluated_type, &mut unbound_generics);
            if !unbound_generics.is_empty() {
                let mut substitutions = HashMap::new();
                if Self::deduce_template_argument(&evaluated_type, target_type, &mut substitutions)
                    && !substitutions.is_empty()
                {
                    evaluated_type = Self::substitute_type(&evaluated_type, &substitutions);
                }
            }
        }
        self.node_types.insert(span, evaluated_type.clone());
        evaluated_type
    }

    /// Coerces a literal or negated literal expression to a compatible target type,
    /// recording the updated type in `self.node_types`.
    pub fn coerce_literal_node_type(
        &mut self,
        expression: &Expression,
        target_type: &Type,
    ) -> bool {
        coerce_literal_node_type(self.node_types, expression, target_type)
    }

    fn evaluate_expression_type_internal(&mut self, expression: &Expression) -> Type {
        let span = expression.span();
        match expression {
            Expression::Literal { value, .. } => match value {
                LiteralValue::Int(literal_val) => {
                    if *literal_val > i32::MAX as i64 || *literal_val < i32::MIN as i64 {
                        Type::Primitive(PrimitiveKind::Int64)
                    } else {
                        Type::Primitive(PrimitiveKind::Int32)
                    }
                }
                LiteralValue::UInt(literal_val) => {
                    if *literal_val > u32::MAX as u64 {
                        Type::Primitive(PrimitiveKind::UInt64)
                    } else {
                        Type::Primitive(PrimitiveKind::UInt32)
                    }
                }
                LiteralValue::Float(_) => Type::Primitive(PrimitiveKind::Float64),
                LiteralValue::String(_) => Type::Class {
                    symbol_name: "std.string".to_string(),
                    type_arguments: Vec::new(),
                },
                LiteralValue::Char(_) => Type::Primitive(PrimitiveKind::Char),
                LiteralValue::Bool(_) => Type::Primitive(PrimitiveKind::Bool),
                LiteralValue::Null => Type::Null,
            },
            Expression::Identifier { span } => {
                let identifier_name = self
                    .source_text
                    .get(span.start as usize..span.end as usize)
                    .unwrap_or("");

                // Check "this"
                if identifier_name == "this" {
                    if self.is_static_method {
                        self.errors
                            .push(BindingError::ThisUsedOutsideInstanceMethod {
                                span: span.to_source_span(),
                            });
                        return Type::Error;
                    }
                    if let Some(class_id) = self.current_class
                        && let Some(class_entry) = self.symbol_table.get_symbol(class_id)
                    {
                        if let Type::Class {
                            ref symbol_name,
                            ref type_arguments,
                        } = class_entry.symbol_type
                            && type_arguments.is_empty()
                            && !class_entry.parameter_names.is_empty()
                        {
                            return Type::Class {
                                symbol_name: symbol_name.clone(),
                                type_arguments: class_entry
                                    .parameter_names
                                    .iter()
                                    .map(|name| Type::Unresolved(name.clone()))
                                    .collect(),
                            };
                        }
                        return class_entry.symbol_type.clone();
                    }
                    self.errors
                        .push(BindingError::ThisUsedOutsideInstanceMethod {
                            span: span.to_source_span(),
                        });
                    return Type::Error;
                }

                // Check "super"
                if identifier_name == "super" {
                    let Some(class_id) = self.current_class.filter(|_| !self.is_static_method)
                    else {
                        self.errors.push(BindingError::InvalidSuperCall {
                            span: span.to_source_span(),
                        });
                        return Type::Error;
                    };
                    let parent_class_id = self
                        .symbol_table
                        .get_symbol(class_id)
                        .and_then(|class_entry| class_entry.parent_symbol);
                    if let Some(base_id) = parent_class_id
                        && let Some(base_entry) = self.symbol_table.get_symbol(base_id)
                    {
                        return base_entry.symbol_type.clone();
                    } else {
                        self.errors.push(BindingError::InvalidSuperCall {
                            span: span.to_source_span(),
                        });
                        return Type::Error;
                    }
                }

                if let Some(symbol_id) = self
                    .symbol_table
                    .resolve_symbol(self.source_id, identifier_name)
                {
                    self.resolved_symbols.insert(*span, symbol_id);
                    if self.suppress_uninit_ident_check != Some(*span)
                        && self.tracked_locals.contains(&symbol_id)
                        && !self.initialized_locals.contains(&symbol_id)
                    {
                        self.errors.push(BindingError::UninitializedVariableUsed {
                            variable_name: identifier_name.to_string(),
                            span: span.to_source_span(),
                        });
                    }
                    if let Some(symbol_entry) = self.symbol_table.get_symbol(symbol_id) {
                        symbol_entry.symbol_type.clone()
                    } else {
                        Type::Error
                    }
                } else {
                    self.errors
                        .push(BindingError::undefined_symbol(identifier_name, *span));
                    Type::Error
                }
            }
            Expression::Binary {
                left,
                operator,
                right,
                ..
            } => {
                let mut left_type = self.evaluate_expression_type(left);
                let mut right_type = self.evaluate_expression_type(right);

                // If one side is a typed numeric variable/expr and the other side is a numeric literal:
                // Coerce the literal operand to the sibling operand's type if compatible!
                if left_type.is_numeric()
                    && !is_literal_or_negated_literal(left)
                    && is_literal_or_negated_literal(right)
                    && is_literal_compatible_with_type(right, &left_type)
                {
                    self.coerce_literal_node_type(right, &left_type);
                    right_type = left_type.clone();
                } else if right_type.is_numeric()
                    && !is_literal_or_negated_literal(right)
                    && is_literal_or_negated_literal(left)
                    && is_literal_compatible_with_type(left, &right_type)
                {
                    self.coerce_literal_node_type(left, &right_type);
                    left_type = right_type.clone();
                }

                match operator {
                    // Arithmetic operations
                    TokenKind::OperatorPlus
                    | TokenKind::OperatorMinus
                    | TokenKind::OperatorMultiply
                    | TokenKind::OperatorDivide
                    | TokenKind::OperatorModulo => {
                        // String concatenation
                        let is_string_left = matches!(
                            &left_type,
                            Type::Class { symbol_name, .. }
                                if symbol_name == "std.string"
                                    || symbol_name == "std::string"
                                    || symbol_name == "string"
                        );
                        let is_string_right = matches!(
                            &right_type,
                            Type::Class { symbol_name, .. }
                                if symbol_name == "std.string"
                                    || symbol_name == "std::string"
                                    || symbol_name == "string"
                        );
                        if *operator == TokenKind::OperatorPlus
                            && (is_string_left || is_string_right)
                        {
                            Type::Class {
                                symbol_name: "std.string".to_string(),
                                type_arguments: Vec::new(),
                            }
                        } else if left_type.is_numeric() && right_type.is_numeric() {
                            let float32_ty = Type::Primitive(PrimitiveKind::Float32);
                            let left_is_float_compat_literal =
                                is_literal_compatible_with_type(left, &float32_ty);
                            let right_is_float_compat_literal =
                                is_literal_compatible_with_type(right, &float32_ty);
                            if (left_type == float32_ty && right_is_float_compat_literal)
                                || (right_type == float32_ty && left_is_float_compat_literal)
                            {
                                if left_type == float32_ty {
                                    coerce_literal_node_type(self.node_types, right, &float32_ty);
                                } else {
                                    coerce_literal_node_type(self.node_types, left, &float32_ty);
                                }
                                float32_ty
                            } else if left_type == Type::Primitive(PrimitiveKind::Float64)
                                || right_type == Type::Primitive(PrimitiveKind::Float64)
                            {
                                Type::Primitive(PrimitiveKind::Float64)
                            } else if left_type == float32_ty || right_type == float32_ty {
                                float32_ty
                            } else if left_type == Type::Primitive(PrimitiveKind::Int64)
                                || right_type == Type::Primitive(PrimitiveKind::Int64)
                            {
                                Type::Primitive(PrimitiveKind::Int64)
                            } else if left_type == Type::Primitive(PrimitiveKind::UInt64)
                                || right_type == Type::Primitive(PrimitiveKind::UInt64)
                            {
                                Type::Primitive(PrimitiveKind::UInt64)
                            } else if left_type == Type::Primitive(PrimitiveKind::UInt32)
                                || right_type == Type::Primitive(PrimitiveKind::UInt32)
                            {
                                Type::Primitive(PrimitiveKind::UInt32)
                            } else {
                                Type::Primitive(PrimitiveKind::Int32)
                            }
                        } else if let Type::Class {
                            ref symbol_name,
                            ref type_arguments,
                        } = left_type
                        {
                            let op_str = operator.as_static_str();
                            let op_name = solix_common::op_member_name(op_str);
                            if let Some((ret_type, _)) = self.resolve_class_operator(
                                symbol_name,
                                type_arguments,
                                op_str,
                                std::slice::from_ref(&right_type),
                            ) {
                                return ret_type;
                            }
                            self.errors.push(BindingError::InvalidOperatorOverload {
                                operator_name: op_name,
                                reason: format!(
                                    "Class '{symbol_name}' does not implement operator '{op_str}' for operand type '{right_type}'"
                                ),
                                span: span.to_source_span(),
                            });
                            Type::Error
                        } else {
                            self.errors.push(BindingError::TypeMismatch {
                                expected: "numeric type".to_string(),
                                found: format!(
                                    "Cannot apply operator '{}' to types '{}' and '{}'",
                                    operator.as_static_str(),
                                    left_type,
                                    right_type
                                ),
                                span: span.to_source_span(),
                            });
                            Type::Error
                        }
                    }
                    // Equality comparisons
                    TokenKind::OperatorEqual | TokenKind::OperatorNotEqual => {
                        let is_null_comparison = left_type == Type::Null
                            || right_type == Type::Null
                            || matches!(
                                left.as_ref(),
                                Expression::Literal {
                                    value: LiteralValue::Null,
                                    ..
                                }
                            )
                            || matches!(
                                right.as_ref(),
                                Expression::Literal {
                                    value: LiteralValue::Null,
                                    ..
                                }
                            );

                        // Check if left class (or superclass) implements operator == or !=
                        if !is_null_comparison
                            && let Type::Class {
                                ref symbol_name,
                                ref type_arguments,
                            } = left_type
                            && let Some((ret_type, _)) = self.resolve_class_operator(
                                symbol_name,
                                type_arguments,
                                operator.as_static_str(),
                                std::slice::from_ref(&right_type),
                            )
                        {
                            return ret_type;
                        }

                        // Check enum comparison compatibility
                        if let (
                            Type::Enum {
                                symbol_name: left_enum_name,
                            },
                            Type::Enum {
                                symbol_name: right_enum_name,
                            },
                        ) = (&left_type, &right_type)
                            && left_enum_name != right_enum_name
                        {
                            self.errors.push(BindingError::TypeMismatch {
                                expected: left_enum_name.clone(),
                                found: right_enum_name.clone(),
                                span: right.span().to_source_span(),
                            });
                        }

                        Type::Primitive(PrimitiveKind::Bool)
                    }
                    // Relational ordering comparisons
                    TokenKind::OperatorLessThan
                    | TokenKind::OperatorLessEqual
                    | TokenKind::OperatorGreaterThan
                    | TokenKind::OperatorGreaterEqual => {
                        // Check if left class (or superclass) implements operator <, <=, >, or >=
                        if let Type::Class {
                            ref symbol_name,
                            ref type_arguments,
                        } = left_type
                            && let Some((ret_type, _)) = self.resolve_class_operator(
                                symbol_name,
                                type_arguments,
                                operator.as_static_str(),
                                std::slice::from_ref(&right_type),
                            )
                        {
                            return ret_type;
                        }

                        if left_type == Type::Error || right_type == Type::Error {
                            Type::Error
                        } else if (left_type.is_numeric() && right_type.is_numeric())
                            || (left_type.unwrap_alias() == &Type::Primitive(PrimitiveKind::Char)
                                && right_type.unwrap_alias()
                                    == &Type::Primitive(PrimitiveKind::Char))
                            || matches!(
                                left_type.unwrap_alias(),
                                Type::GenericParameter { .. } | Type::Unresolved(_)
                            )
                            || matches!(
                                right_type.unwrap_alias(),
                                Type::GenericParameter { .. } | Type::Unresolved(_)
                            )
                        {
                            Type::Primitive(PrimitiveKind::Bool)
                        } else {
                            self.errors.push(BindingError::BinaryOperatorTypeMismatch {
                                operator: operator.as_static_str().to_string(),
                                left_type: left_type.to_string(),
                                right_type: right_type.to_string(),
                                span: span.to_source_span(),
                            });
                            Type::Error
                        }
                    }
                    // Logical operations
                    TokenKind::OperatorLogicalAnd | TokenKind::OperatorLogicalOr => {
                        Type::Primitive(PrimitiveKind::Bool)
                    }
                    // Bitwise operations
                    TokenKind::PunctuationAmpersand
                    | TokenKind::OperatorBitwiseOr
                    | TokenKind::OperatorBitwiseXor
                    | TokenKind::OperatorShiftLeft
                    | TokenKind::OperatorShiftRight => {
                        if let Type::Class {
                            ref symbol_name,
                            ref type_arguments,
                        } = left_type
                            && let Some((ret_type, _)) = self.resolve_class_operator(
                                symbol_name,
                                type_arguments,
                                operator.as_static_str(),
                                std::slice::from_ref(&right_type),
                            )
                        {
                            return ret_type;
                        }
                        let mut has_error = false;
                        if !left_type.is_integer() && left_type != Type::Error {
                            self.errors.push(BindingError::BitwiseOperatorOnNonInteger {
                                operator: operator.as_static_str().to_string(),
                                found: left_type.to_string(),
                                span: left.span().to_source_span(),
                            });
                            has_error = true;
                        }
                        if !right_type.is_integer() && right_type != Type::Error {
                            self.errors.push(BindingError::BitwiseOperatorOnNonInteger {
                                operator: operator.as_static_str().to_string(),
                                found: right_type.to_string(),
                                span: right.span().to_source_span(),
                            });
                            has_error = true;
                        }
                        if has_error { Type::Error } else { left_type }
                    }
                    _ => left_type,
                }
            }
            Expression::Unary {
                operator,
                operand,
                span,
                ..
            } => {
                let operand_type = self.evaluate_expression_type(operand);
                if let Type::Class {
                    ref symbol_name,
                    ref type_arguments,
                } = operand_type
                    && let Some((ret_type, _)) = self.resolve_class_operator(
                        symbol_name,
                        type_arguments,
                        operator.as_static_str(),
                        &[],
                    )
                {
                    return ret_type;
                }
                match operator {
                    TokenKind::OperatorLogicalNot => {
                        if operand_type != Type::Primitive(PrimitiveKind::Bool)
                            && operand_type != Type::Error
                        {
                            self.errors.push(BindingError::TypeMismatch {
                                expected: "bool".to_string(),
                                found: operand_type.to_string(),
                                span: operand.span().to_source_span(),
                            });
                        }
                        Type::Primitive(PrimitiveKind::Bool)
                    }
                    TokenKind::OperatorMinus => {
                        if !operand_type.is_numeric() && operand_type != Type::Error {
                            self.errors.push(BindingError::TypeMismatch {
                                expected: "numeric type".to_string(),
                                found: format!(
                                    "Cannot apply unary operator '{}' to type '{}'",
                                    operator.as_static_str(),
                                    operand_type
                                ),
                                span: span.to_source_span(),
                            });
                            Type::Error
                        } else if let Expression::Literal {
                            value: LiteralValue::Int(int_val),
                            ..
                        } = &**operand
                        {
                            if *int_val == 2147483648 {
                                Type::Primitive(PrimitiveKind::Int32)
                            } else if *int_val > i32::MAX as i64 {
                                Type::Primitive(PrimitiveKind::Int64)
                            } else {
                                operand_type
                            }
                        } else if let Expression::Literal {
                            value: LiteralValue::UInt(uint_val),
                            ..
                        } = &**operand
                        {
                            if *uint_val == 2147483648 {
                                Type::Primitive(PrimitiveKind::Int32)
                            } else if *uint_val == 9223372036854775808 {
                                Type::Primitive(PrimitiveKind::Int64)
                            } else {
                                operand_type
                            }
                        } else if matches!(operand_type, Type::Primitive(PrimitiveKind::UInt64)) {
                            Type::Primitive(PrimitiveKind::Int64)
                        } else {
                            operand_type
                        }
                    }
                    TokenKind::OperatorBitwiseNot => {
                        if !operand_type.is_integer() && operand_type != Type::Error {
                            self.errors.push(BindingError::BitwiseOperatorOnNonInteger {
                                operator: "~".to_string(),
                                found: operand_type.to_string(),
                                span: operand.span().to_source_span(),
                            });
                            Type::Error
                        } else {
                            operand_type
                        }
                    }
                    TokenKind::OperatorPlus => {
                        if !operand_type.is_numeric() && operand_type != Type::Error {
                            self.errors.push(BindingError::TypeMismatch {
                                expected: "numeric type".to_string(),
                                found: format!(
                                    "Cannot apply unary operator '{}' to type '{}'",
                                    operator.as_static_str(),
                                    operand_type
                                ),
                                span: span.to_source_span(),
                            });
                            Type::Error
                        } else {
                            operand_type
                        }
                    }
                    TokenKind::OperatorIncrement | TokenKind::OperatorDecrement => {
                        if !operand_type.is_numeric() && operand_type != Type::Error {
                            self.errors.push(BindingError::TypeMismatch {
                                expected: "numeric type".to_string(),
                                found: format!(
                                    "Cannot apply unary operator '{}' to type '{}'",
                                    operator.as_static_str(),
                                    operand_type
                                ),
                                span: span.to_source_span(),
                            });
                            Type::Error
                        } else {
                            operand_type
                        }
                    }
                    _ => operand_type,
                }
            }
            Expression::ArrayAccess { array, index, .. } => {
                let target_type = self.evaluate_expression_type(array);
                let index_type = self.evaluate_expression_type(index);

                let is_builtin_string = matches!(
                    &target_type,
                    Type::Class { symbol_name, .. }
                        if symbol_name == "std.string"
                            || symbol_name == "string"
                            || symbol_name == "std::string"
                );

                if let Type::Class {
                    ref symbol_name,
                    ref type_arguments,
                } = target_type
                    && !is_builtin_string
                {
                    if let Some((ret_type, _)) = self.resolve_class_operator(
                        symbol_name,
                        type_arguments,
                        "[]",
                        std::slice::from_ref(&index_type),
                    ) {
                        return ret_type;
                    }
                    self.errors.push(BindingError::NonIndexableType {
                        found: target_type.to_string(),
                        span: span.to_source_span(),
                    });
                    return Type::Error;
                }

                if !(index_type.is_signed_integer() || index_type.is_unsigned_integer())
                    && index_type != Type::Error
                {
                    self.errors.push(BindingError::TypeMismatch {
                        expected: "int32".to_string(),
                        found: format!("Array index must be int32, got '{index_type}'"),
                        span: index.span().to_source_span(),
                    });
                }

                match target_type {
                    Type::Array {
                        element_type,
                        depth,
                    } => {
                        if depth > 1 {
                            Type::Array {
                                element_type,
                                depth: depth - 1,
                            }
                        } else {
                            *element_type
                        }
                    }
                    Type::Tuple(elements) => {
                        if elements.is_empty() {
                            Type::Primitive(PrimitiveKind::Int32)
                        } else {
                            let extracted_index = match &**index {
                                Expression::Literal {
                                    value: LiteralValue::Int(integer_value),
                                    ..
                                } => Some(*integer_value as usize),
                                Expression::Literal {
                                    value: LiteralValue::UInt(unsigned_integer_value),
                                    ..
                                } => Some(*unsigned_integer_value as usize),
                                _ => None,
                            };
                            match extracted_index {
                                Some(element_index) if element_index < elements.len() => {
                                    elements[element_index].clone()
                                }
                                Some(element_index) => {
                                    self.errors.push(BindingError::TupleIndexOutOfRange {
                                        index: element_index,
                                        size: elements.len(),
                                        span: index.span().to_source_span(),
                                    });
                                    Type::Error
                                }
                                None => elements
                                    .first()
                                    .cloned()
                                    .unwrap_or(Type::Primitive(PrimitiveKind::Void)),
                            }
                        }
                    }
                    Type::Primitive(PrimitiveKind::TuplePrimitive) => {
                        Type::Primitive(PrimitiveKind::Int32)
                    }
                    Type::Class { symbol_name, .. }
                        if symbol_name == "std.string"
                            || symbol_name == "string"
                            || symbol_name == "std::string" =>
                    {
                        Type::Primitive(PrimitiveKind::Char)
                    }
                    Type::Class { symbol_name, .. } => {
                        let op_name = solix_common::op_member_name("[]");
                        if let Some(ret_type) =
                            self.resolve_inherited_operator_return_type(&symbol_name, &op_name)
                        {
                            ret_type
                        } else {
                            self.errors.push(BindingError::NonIndexableType {
                                found: symbol_name,
                                span: span.to_source_span(),
                            });
                            Type::Error
                        }
                    }
                    _ => {
                        self.errors.push(BindingError::NonIndexableType {
                            found: target_type.to_string(),
                            span: span.to_source_span(),
                        });
                        Type::Error
                    }
                }
            }
            Expression::MemberAccess {
                span: member_access_span,
                object,
                member_span,
                is_scope_resolution,
            } => {
                let member_name = self
                    .source_text
                    .get(member_span.start as usize..member_span.end as usize)
                    .unwrap_or("");

                // Check if this MemberAccess chain represents a package-qualified top-level function or variable
                if let Some(qualified_path) =
                    get_qualified_member_path(expression, self.source_text)
                {
                    let resolved = self
                        .symbol_table
                        .resolve_symbol(self.source_id, &qualified_path)
                        .or_else(|| {
                            if let Some((prefix, suffix)) = qualified_path.split_once("::") {
                                self.symbol_table.resolve_symbol(
                                    self.source_id,
                                    &format!("{prefix}::{prefix}::{suffix}"),
                                )
                            } else {
                                None
                            }
                        });
                    if let Some(symbol_id) = resolved
                        && let Some(symbol_entry) = self.symbol_table.get_symbol(symbol_id)
                        && (symbol_entry.parent_symbol.is_none()
                            || (*is_scope_resolution && symbol_entry.is_static)
                            || (symbol_entry.is_static && {
                                let parent_entry = symbol_entry
                                    .parent_symbol
                                    .and_then(|parent_id| self.symbol_table.get_symbol(parent_id));
                                parent_entry
                                    .map(|parent_symbol_entry| {
                                        let fqn_parts: Vec<&str> = parent_symbol_entry
                                            .fully_qualified_name
                                            .split("::")
                                            .collect();
                                        fqn_parts.len() <= 2
                                            && fqn_parts
                                                .first()
                                                .map(|package_name| {
                                                    package_name.eq_ignore_ascii_case(
                                                        &parent_symbol_entry.name,
                                                    )
                                                })
                                                .unwrap_or(false)
                                    })
                                    .unwrap_or(false)
                            }))
                    {
                        self.resolved_symbols.insert(*member_span, symbol_id);
                        self.resolved_symbols.insert(*member_access_span, symbol_id);
                        return symbol_entry.symbol_type.clone();
                    }
                }

                let target_type = self.evaluate_expression_type(object);

                // Array, tuple, and string .length property
                let is_string_target = matches!(
                    &target_type,
                    Type::Class { symbol_name, .. }
                        if symbol_name == "std.string"
                            || symbol_name == "std::string"
                            || symbol_name == "string"
                );
                if (matches!(target_type, Type::Array { .. })
                    || matches!(target_type, Type::Tuple(_))
                    || matches!(target_type, Type::Primitive(PrimitiveKind::TuplePrimitive))
                    || is_string_target)
                    && member_name == "length"
                {
                    if *is_scope_resolution {
                        self.errors
                            .push(BindingError::InstanceAccessViaScopeResolution {
                                member_name: member_name.to_string(),
                                owner: if matches!(target_type, Type::Array { .. }) {
                                    "array".to_string()
                                } else if is_string_target {
                                    "string".to_string()
                                } else {
                                    "tuple".to_string()
                                },
                                span: member_span.to_source_span(),
                            });
                    }
                    return Type::Primitive(PrimitiveKind::Int32);
                }

                // Check enum variants
                if let Type::Enum { ref symbol_name } = target_type
                    && let Some(enum_id) = self
                        .symbol_table
                        .resolve_symbol(self.source_id, symbol_name)
                    && let Some(enum_entry) = self.symbol_table.get_symbol(enum_id)
                {
                    for &child_id in &enum_entry.members {
                        if let Some(child_entry) = self.symbol_table.get_symbol(child_id)
                            && child_entry.name == member_name
                        {
                            self.resolved_symbols.insert(*member_span, child_id);
                            return child_entry.symbol_type.clone();
                        }
                    }
                }

                // Check class field or method with inheritance hierarchy traversal
                if let Type::Class {
                    ref symbol_name,
                    ref type_arguments,
                } = target_type
                {
                    let resolved_class_id = if !type_arguments.is_empty() {
                        let mangled = crate::phases::binder::monomorphizer::GenericBlueprintRegistry::mangle_name(
                            symbol_name,
                            type_arguments,
                        );
                        self.blueprint_registry
                            .instantiated_classes
                            .get(&mangled)
                            .copied()
                            .or_else(|| self.symbol_table.resolve_symbol(self.source_id, &mangled))
                            .or_else(|| {
                                self.symbol_table
                                    .resolve_symbol(self.source_id, symbol_name)
                            })
                    } else {
                        self.symbol_table
                            .resolve_symbol(self.source_id, symbol_name)
                    };

                    if let Some(mut current_class_id) = resolved_class_id {
                        let mut visited_class_identifiers = HashSet::new();
                        while let Some(class_entry) = self.symbol_table.get_symbol(current_class_id)
                        {
                            if !visited_class_identifiers.insert(current_class_id) {
                                break;
                            }
                            for &child_id in &class_entry.members {
                                if let Some(child_entry) = self.symbol_table.get_symbol(child_id)
                                    && child_entry.name == member_name
                                {
                                    self.resolved_symbols.insert(*member_span, child_id);

                                    let is_method = matches!(
                                        child_entry.symbol_type,
                                        Type::FunctionPointer { .. }
                                    );
                                    if is_method && !child_entry.is_static && *is_scope_resolution {
                                        self.errors.push(
                                            BindingError::InstanceMethodAccessViaStatic {
                                                method_name: member_name.to_string(),
                                                class_name: symbol_name.clone(),
                                                span: member_span.to_source_span(),
                                            },
                                        );
                                    } else if !is_method
                                        && child_entry.is_static
                                        && !*is_scope_resolution
                                    {
                                        self.errors.push(BindingError::StaticAccessViaDot {
                                            member_name: member_name.to_string(),
                                            owner: symbol_name.clone(),
                                            span: member_span.to_source_span(),
                                        });
                                    } else if !is_method
                                        && !child_entry.is_static
                                        && !child_entry.is_const
                                        && *is_scope_resolution
                                    {
                                        self.errors.push(
                                            BindingError::InstanceAccessViaScopeResolution {
                                                member_name: member_name.to_string(),
                                                owner: symbol_name.clone(),
                                                span: member_span.to_source_span(),
                                            },
                                        );
                                    }

                                    // Access control check
                                    if child_entry.is_private()
                                        && self.current_class != Some(current_class_id)
                                    {
                                        self.errors.push(BindingError::PrivateAccessViolation {
                                            member_name: member_name.to_string(),
                                            owner_class: symbol_name.clone(),
                                            span: member_span.to_source_span(),
                                        });
                                    }

                                    if child_entry.is_protected() {
                                        let is_allowed = match self.current_class {
                                            Some(curr) => {
                                                self.is_subclass_or_same(curr, current_class_id)
                                            }
                                            None => false,
                                        };
                                        if !is_allowed {
                                            self.errors.push(
                                                BindingError::ProtectedAccessViolation {
                                                    member_name: member_name.to_string(),
                                                    owner_class: symbol_name.clone(),
                                                    span: member_span.to_source_span(),
                                                },
                                            );
                                        }
                                    }

                                    return child_entry.symbol_type.clone();
                                }
                            }

                            if let Some(super_id) = class_entry.parent_symbol {
                                current_class_id = super_id;
                            } else {
                                break;
                            }
                        }
                    }

                    self.errors.push(BindingError::UndefinedSymbol {
                        symbol_name: format!(
                            "Class '{symbol_name}' has no member named '{member_name}'"
                        ),
                        span: member_span.to_source_span(),
                    });
                    return Type::Error;
                }

                if let Type::Interface {
                    ref symbol_name, ..
                } = target_type
                {
                    if let Some(iface_id) = self
                        .symbol_table
                        .resolve_symbol(self.source_id, symbol_name)
                        && let Some(iface_entry) = self.symbol_table.get_symbol(iface_id)
                    {
                        for &child_id in &iface_entry.members {
                            if let Some(child_entry) = self.symbol_table.get_symbol(child_id)
                                && child_entry.name == member_name
                            {
                                self.resolved_symbols.insert(*member_span, child_id);
                                return child_entry.symbol_type.clone();
                            }
                        }
                    }
                    self.errors.push(BindingError::undefined_symbol(
                        format!("Interface '{symbol_name}' has no member named '{member_name}'"),
                        *member_span,
                    ));
                    return Type::Error;
                }

                if target_type == Type::Error {
                    return Type::Error;
                }

                if matches!(
                    target_type,
                    Type::Primitive(_)
                        | Type::Null
                        | Type::FunctionPointer { .. }
                        | Type::Array { .. }
                        | Type::Tuple(_)
                ) {
                    self.errors
                        .push(BindingError::MemberAccessOnNonCompositeType {
                            found: target_type.to_string(),
                            member_name: member_name.to_string(),
                            span: member_span.to_source_span(),
                        });
                    return Type::Error;
                }

                Type::Error
            }
            Expression::MethodCall {
                callee,
                generic_arguments,
                arguments,
                ..
            } => {
                let callee_type = self.evaluate_expression_type(callee);
                let has_lambda_arg = arguments
                    .iter()
                    .any(|argument| matches!(argument, Expression::Lambda { .. }));
                let mut evaluated_arg_types: Vec<Type> = arguments
                    .iter()
                    .map(|argument| {
                        if has_lambda_arg && matches!(argument, Expression::Lambda { .. }) {
                            Type::Error
                        } else {
                            self.evaluate_expression_type(argument)
                        }
                    })
                    .collect();

                // If callee is member access, check method return type and resolve exact overload
                if let Expression::MemberAccess {
                    object,
                    member_span,
                    ..
                } = &**callee
                {
                    let member_name = if member_span.end as usize <= self.source_text.len() {
                        &self.source_text[member_span.start as usize..member_span.end as usize]
                    } else {
                        ""
                    };
                    if member_name.starts_with('~') {
                        self.errors.push(BindingError::DestructorInvocationDirect {
                            span: member_span.to_source_span(),
                        });
                        return Type::Error;
                    }
                    let raw_obj_type = self
                        .node_types
                        .get(&object.span())
                        .cloned()
                        .unwrap_or(Type::Primitive(PrimitiveKind::Void));
                    let obj_type = match &raw_obj_type {
                        Type::GenericParameter { name, .. } | Type::Unresolved(name) => self
                            .current_generic_bounds
                            .get(name)
                            .and_then(|bounds| bounds.first().cloned())
                            .unwrap_or(raw_obj_type),
                        _ => raw_obj_type,
                    };
                    if let Type::Class {
                        ref symbol_name,
                        ref type_arguments,
                    } = obj_type
                    {
                        if type_arguments.is_empty() && !generic_arguments.is_empty() && {
                            let clean_name = symbol_name.replace("::", ".");
                            let short_name = symbol_name.rsplit("::").next().unwrap_or(symbol_name);
                            self.blueprint_registry
                                .blueprints
                                .get(symbol_name)
                                .or_else(|| self.blueprint_registry.blueprints.get(&clean_name))
                                .or_else(|| self.blueprint_registry.blueprints.get(short_name))
                                .is_some_and(|blueprint| {
                                    blueprint.parameter_names.len() == generic_arguments.len()
                                })
                        } {
                            let resolved_args: Vec<Type> = generic_arguments
                                .iter()
                                .map(|arg| {
                                    resolve_type_annotation(
                                        self.source_id,
                                        self.source_text,
                                        arg,
                                        self.symbol_table,
                                    )
                                })
                                .collect();
                            if let Err(errors) = self.blueprint_registry.monomorphize_class(
                                symbol_name,
                                &resolved_args,
                                self.symbol_table,
                                self.layouts,
                                self.source_texts,
                                self.next_vtable_id,
                            ) {
                                self.errors.extend(errors);
                            }
                        }

                        let mut class_substitutions = HashMap::new();
                        if !type_arguments.is_empty() {
                            let clean_name = symbol_name.replace("::", ".");
                            if let Some(blueprint) = self
                                .blueprint_registry
                                .blueprints
                                .get(symbol_name)
                                .or_else(|| self.blueprint_registry.blueprints.get(&clean_name))
                                .or_else(|| {
                                    let short_name =
                                        symbol_name.rsplit("::").next().unwrap_or(symbol_name);
                                    self.blueprint_registry.simple_blueprints.get(short_name)
                                })
                            {
                                for (param_name, arg_type) in
                                    blueprint.parameter_names.iter().zip(type_arguments)
                                {
                                    class_substitutions
                                        .insert(param_name.clone(), arg_type.clone());
                                }
                            }
                        }

                        let cls_id = if !type_arguments.is_empty() {
                            let mangled =
                                crate::phases::binder::monomorphizer::GenericBlueprintRegistry::mangle_name(
                                    symbol_name,
                                    type_arguments,
                                );
                            self.blueprint_registry
                                .instantiated_classes
                                .get(&mangled)
                                .copied()
                                .or_else(|| {
                                    self.symbol_table.resolve_symbol(self.source_id, &mangled)
                                })
                                .or_else(|| {
                                    self.symbol_table
                                        .resolve_symbol(self.source_id, symbol_name)
                                })
                        } else {
                            self.symbol_table
                                .resolve_symbol(self.source_id, symbol_name)
                        };

                        if let Some(mut current_class_id) = cls_id {
                            let mut found_method: Option<(SymbolId, Type)> = None;
                            let mut visited_class_identifiers = HashSet::new();
                            while let Some((member_ids, parent_sym)) = self
                                .symbol_table
                                .get_symbol(current_class_id)
                                .map(|entry| (entry.members.clone(), entry.parent_symbol))
                            {
                                if !visited_class_identifiers.insert(current_class_id) {
                                    break;
                                }
                                let mut matched_candidates: Vec<(
                                    SymbolId,
                                    Vec<Type>,
                                    Type,
                                    usize,
                                )> = Vec::new();
                                for child_id in member_ids {
                                    let Some((child_name, child_type)) =
                                        self.symbol_table.get_symbol(child_id).map(|entry| {
                                            (entry.name.clone(), entry.symbol_type.clone())
                                        })
                                    else {
                                        continue;
                                    };
                                    if child_name == member_name
                                        && let Type::FunctionPointer {
                                            ref parameter_types,
                                            ref return_type,
                                        } = child_type
                                    {
                                        let mut effective_params: Vec<Type> =
                                            if class_substitutions.is_empty() {
                                                parameter_types.clone()
                                            } else {
                                                parameter_types
                                                    .iter()
                                                    .map(|param_type| {
                                                        Self::substitute_type(
                                                            param_type,
                                                            &class_substitutions,
                                                        )
                                                    })
                                                    .collect()
                                            };
                                        let effective_return = if class_substitutions.is_empty() {
                                            *return_type.clone()
                                        } else {
                                            Self::substitute_type(return_type, &class_substitutions)
                                        };
                                        if !generic_arguments.is_empty() && has_lambda_arg {
                                            let mut method_generics = Vec::new();
                                            for param_type in &effective_params {
                                                Self::collect_generic_params(
                                                    param_type,
                                                    &mut method_generics,
                                                );
                                            }
                                            Self::collect_generic_params(
                                                &effective_return,
                                                &mut method_generics,
                                            );
                                            let mut method_subs = HashMap::new();
                                            for (param_name, arg_annot) in
                                                method_generics.iter().zip(generic_arguments.iter())
                                            {
                                                let resolved_arg = self.resolve_type(arg_annot);
                                                method_subs
                                                    .insert(param_name.clone(), resolved_arg);
                                            }
                                            if !method_subs.is_empty() {
                                                effective_params = effective_params
                                                    .iter()
                                                    .map(|param_type| {
                                                        Self::substitute_type(
                                                            param_type,
                                                            &method_subs,
                                                        )
                                                    })
                                                    .collect();
                                            }
                                        }
                                        if has_lambda_arg
                                            && effective_params.len() == arguments.len()
                                        {
                                            for (arg_idx, argument_expr) in
                                                arguments.iter().enumerate()
                                            {
                                                if matches!(
                                                    argument_expr,
                                                    Expression::Lambda { .. }
                                                ) {
                                                    let inferred_lambda = self
                                                        .evaluate_expression_with_expected(
                                                            argument_expr,
                                                            Some(&effective_params[arg_idx]),
                                                        );
                                                    evaluated_arg_types[arg_idx] = inferred_lambda;
                                                }
                                            }
                                        }
                                        if let Some(matched_return) = self.match_method_signature(
                                            &effective_params,
                                            &effective_return,
                                            generic_arguments,
                                            &evaluated_arg_types,
                                            arguments,
                                        ) {
                                            let exact_count = effective_params
                                                .iter()
                                                .zip(&evaluated_arg_types)
                                                .filter(|(expected, actual)| expected == actual)
                                                .count();
                                            matched_candidates.push((
                                                child_id,
                                                effective_params,
                                                matched_return,
                                                exact_count,
                                            ));
                                        }
                                    }
                                }
                                if !matched_candidates.is_empty() {
                                    let best_exact = matched_candidates
                                        .iter()
                                        .map(|(_, _, _, exact_count)| *exact_count)
                                        .max()
                                        .unwrap_or(0);
                                    let mut best_candidates: Vec<_> = matched_candidates
                                        .into_iter()
                                        .filter(|(_, _, _, exact_count)| *exact_count == best_exact)
                                        .collect();
                                    if best_candidates.len() > 1 {
                                        let arg_str = evaluated_arg_types
                                            .iter()
                                            .map(|arg_type| arg_type.to_string())
                                            .collect::<Vec<_>>()
                                            .join(", ");
                                        self.errors.push(BindingError::OverloadAmbiguity {
                                            method_name: format!("{symbol_name}.{member_name}"),
                                            argument_types: arg_str,
                                            span: member_span.to_source_span(),
                                        });
                                        return Type::Error;
                                    }
                                    if let Some((child_id, effective_params, matched_return, _)) =
                                        best_candidates.pop()
                                    {
                                        for (expected_param, argument_expr) in
                                            effective_params.iter().zip(arguments.iter())
                                        {
                                            if is_literal_compatible_with_type(
                                                argument_expr,
                                                expected_param,
                                            ) {
                                                coerce_literal_node_type(
                                                    self.node_types,
                                                    argument_expr,
                                                    expected_param,
                                                );
                                            }
                                        }
                                        found_method = Some((child_id, matched_return));
                                        break;
                                    }
                                }
                                current_class_id = match parent_sym {
                                    Some(parent) => parent,
                                    None => break,
                                };
                            }
                            if let Some((method_id, ret_type)) = found_method {
                                self.resolved_symbols.insert(*member_span, method_id);
                                if self.is_inside_destructor {
                                    let is_receiver_this = match &**object {
                                        Expression::Identifier { span } => {
                                            let start = span.start as usize;
                                            let end = span.end as usize;
                                            self.source_text
                                                .get(start..end)
                                                .is_some_and(|slice| slice == "this")
                                        }
                                        _ => false,
                                    };
                                    if is_receiver_this
                                        && let Some(target_method) =
                                            self.symbol_table.get_symbol(method_id)
                                        && (target_method.modifiers.contains(&Modifier::Virtual)
                                            || target_method
                                                .modifiers
                                                .contains(&Modifier::Override))
                                    {
                                        self.errors.push(
                                            BindingError::VirtualCallInDestructorForbidden {
                                                method_name: target_method.name.clone(),
                                                span: callee.span().to_source_span(),
                                            },
                                        );
                                    }
                                }
                                return ret_type;
                            } else {
                                let arg_str = evaluated_arg_types
                                    .iter()
                                    .map(|arg_type| arg_type.to_string())
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                self.errors.push(BindingError::NoMatchingOverload {
                                    method_name: format!("{symbol_name}.{member_name}"),
                                    argument_types: arg_str,
                                    span: member_span.to_source_span(),
                                });
                                return Type::Error;
                            }
                        }
                    }
                    if let Type::Interface {
                        ref symbol_name,
                        ref type_arguments,
                        ..
                    } = obj_type
                        && let Some(iface_id) = self
                            .symbol_table
                            .resolve_symbol(self.source_id, symbol_name)
                        && let Some(iface_entry) = self.symbol_table.get_symbol(iface_id)
                    {
                        let mut interface_substitutions = HashMap::new();
                        for (param_name, arg_type) in
                            iface_entry.parameter_names.iter().zip(type_arguments)
                        {
                            interface_substitutions.insert(param_name.clone(), arg_type.clone());
                        }

                        let mut found_method: Option<(SymbolId, Type, Vec<Type>)> = None;
                        for &child_id in &iface_entry.members {
                            if let Some(child_entry) = self.symbol_table.get_symbol(child_id)
                                && child_entry.name == member_name
                                && let Type::FunctionPointer {
                                    ref parameter_types,
                                    ref return_type,
                                } = child_entry.symbol_type
                            {
                                let effective_params: Vec<Type> =
                                    if interface_substitutions.is_empty() {
                                        parameter_types.clone()
                                    } else {
                                        parameter_types
                                            .iter()
                                            .map(|param_type| {
                                                Self::substitute_type(
                                                    param_type,
                                                    &interface_substitutions,
                                                )
                                            })
                                            .collect()
                                    };
                                let effective_return = if interface_substitutions.is_empty() {
                                    *return_type.clone()
                                } else {
                                    Self::substitute_type(return_type, &interface_substitutions)
                                };
                                found_method = Some((child_id, effective_return, effective_params));
                                break;
                            }
                        }
                        if let Some((method_id, return_type, parameter_types)) = found_method {
                            self.resolved_symbols.insert(*member_span, method_id);
                            if evaluated_arg_types.len() != parameter_types.len() {
                                self.errors.push(BindingError::ArgumentCountMismatch {
                                    expected: parameter_types.len(),
                                    found: evaluated_arg_types.len(),
                                    span: member_span.to_source_span(),
                                });
                            } else {
                                for (param_index, (expected_param, actual_arg)) in
                                    parameter_types.iter().zip(&evaluated_arg_types).enumerate()
                                {
                                    let is_compatible =
                                        actual_arg.is_assignable_to(expected_param, &|src, tgt| {
                                            self.check_is_subtype(src, tgt)
                                        }) || is_literal_compatible_with_type(
                                            &arguments[param_index],
                                            expected_param,
                                        );
                                    if is_compatible {
                                        coerce_literal_node_type(
                                            self.node_types,
                                            &arguments[param_index],
                                            expected_param,
                                        );
                                    } else if !is_compatible
                                        && *expected_param != Type::Error
                                        && *actual_arg != Type::Error
                                    {
                                        self.errors.push(BindingError::ArgumentTypeMismatch {
                                            parameter_index: param_index,
                                            expected: expected_param.to_string(),
                                            found: actual_arg.to_string(),
                                            span: arguments[param_index].span().to_source_span(),
                                        });
                                    }
                                }
                            }
                            return return_type;
                        } else {
                            self.errors.push(BindingError::undefined_symbol(
                                format!(
                                    "Interface '{symbol_name}' has no method named '{member_name}'"
                                ),
                                *member_span,
                            ));
                            return Type::Error;
                        }
                    }
                }

                if let Type::FunctionPointer {
                    return_type,
                    parameter_types,
                } = callee_type
                {
                    if has_lambda_arg && parameter_types.len() == arguments.len() {
                        for (arg_idx, argument_expr) in arguments.iter().enumerate() {
                            if matches!(argument_expr, Expression::Lambda { .. }) {
                                let inferred_lambda = self.evaluate_expression_with_expected(
                                    argument_expr,
                                    Some(&parameter_types[arg_idx]),
                                );
                                evaluated_arg_types[arg_idx] = inferred_lambda;
                            }
                        }
                    }
                    if let Some(matched_return) = self.match_method_signature(
                        &parameter_types,
                        &return_type,
                        generic_arguments,
                        &evaluated_arg_types,
                        arguments,
                    ) {
                        for (expected_param, argument_expr) in
                            parameter_types.iter().zip(arguments.iter())
                        {
                            if is_literal_compatible_with_type(argument_expr, expected_param) {
                                coerce_literal_node_type(
                                    self.node_types,
                                    argument_expr,
                                    expected_param,
                                );
                            }
                        }
                        return matched_return;
                    }
                    if evaluated_arg_types.len() != parameter_types.len() {
                        self.errors.push(BindingError::ArgumentCountMismatch {
                            expected: parameter_types.len(),
                            found: evaluated_arg_types.len(),
                            span: callee.span().to_source_span(),
                        });
                    } else {
                        for (param_index, (expected_param, actual_arg)) in
                            parameter_types.iter().zip(&evaluated_arg_types).enumerate()
                        {
                            let is_compatible =
                                actual_arg.is_assignable_to(expected_param, &|src, tgt| {
                                    self.check_is_subtype(src, tgt)
                                }) || is_literal_compatible_with_type(
                                    &arguments[param_index],
                                    expected_param,
                                );
                            if is_compatible {
                                coerce_literal_node_type(
                                    self.node_types,
                                    &arguments[param_index],
                                    expected_param,
                                );
                            } else if !is_compatible
                                && *expected_param != Type::Error
                                && *actual_arg != Type::Error
                            {
                                self.errors.push(BindingError::ArgumentTypeMismatch {
                                    parameter_index: param_index,
                                    expected: expected_param.to_string(),
                                    found: actual_arg.to_string(),
                                    span: arguments[param_index].span().to_source_span(),
                                });
                            }
                        }
                    }
                    return *return_type;
                }

                // If callee is member access, check method return type
                if let Expression::MemberAccess { member_span, .. } = &**callee
                    && let Some(&method_symbol_id) = self.resolved_symbols.get(member_span)
                    && let Some(entry) = self.symbol_table.get_symbol(method_symbol_id)
                    && let Type::FunctionPointer { return_type, .. } = &entry.symbol_type
                {
                    return *return_type.clone();
                }

                if let Expression::Identifier { span } = &**callee {
                    let function_name = self
                        .source_text
                        .get(span.start as usize..span.end as usize)
                        .unwrap_or("");
                    if function_name == "super" {
                        self.errors.push(BindingError::SuperConstructorMustBeFirst {
                            span: span.to_source_span(),
                        });
                        return Type::Primitive(PrimitiveKind::Void);
                    }
                    if let Some(function_id) = self
                        .symbol_table
                        .resolve_symbol(self.source_id, function_name)
                        && let Some(entry) = self.symbol_table.get_symbol(function_id)
                        && let Type::FunctionPointer {
                            return_type,
                            parameter_types,
                        } = &entry.symbol_type
                    {
                        if evaluated_arg_types.len() != parameter_types.len() {
                            self.errors.push(BindingError::ArgumentCountMismatch {
                                expected: parameter_types.len(),
                                found: evaluated_arg_types.len(),
                                span: span.to_source_span(),
                            });
                        } else {
                            for (param_index, (expected_param, actual_arg)) in
                                parameter_types.iter().zip(&evaluated_arg_types).enumerate()
                            {
                                let is_compatible =
                                    actual_arg.is_assignable_to(expected_param, &|src, tgt| {
                                        self.check_is_subtype(src, tgt)
                                    }) || is_literal_compatible_with_type(
                                        &arguments[param_index],
                                        expected_param,
                                    );
                                if is_compatible {
                                    coerce_literal_node_type(
                                        self.node_types,
                                        &arguments[param_index],
                                        expected_param,
                                    );
                                } else if !is_compatible
                                    && *expected_param != Type::Error
                                    && *actual_arg != Type::Error
                                {
                                    self.errors.push(BindingError::ArgumentTypeMismatch {
                                        parameter_index: param_index,
                                        expected: expected_param.to_string(),
                                        found: actual_arg.to_string(),
                                        span: arguments[param_index].span().to_source_span(),
                                    });
                                }
                            }
                        }
                        return *return_type.clone();
                    }
                }

                let is_non_callable = match &callee_type {
                    Type::Primitive(_)
                    | Type::Array { .. }
                    | Type::Tuple(_)
                    | Type::Enum { .. }
                    | Type::Interface { .. }
                    | Type::Null => true,
                    Type::Class { symbol_name, .. } => self
                        .symbol_table
                        .resolve_symbol(self.source_id, symbol_name)
                        .and_then(|sym_id| self.symbol_table.get_symbol(sym_id))
                        .is_some_and(|entry| matches!(entry.symbol_type, Type::Class { .. })),
                    _ => false,
                };
                if is_non_callable {
                    self.errors.push(BindingError::NonCallableType {
                        found: callee_type.to_string(),
                        span: callee.span().to_source_span(),
                    });
                    return Type::Error;
                }
                Type::Primitive(PrimitiveKind::Void)
            }
            Expression::NewInstance {
                span,
                instance_type,
                arguments,
            } => {
                let resolved_type = self.resolve_type(instance_type);

                let evaluated_arg_types: Vec<Type> = arguments
                    .iter()
                    .map(|argument| self.evaluate_expression_type(argument))
                    .collect();

                if let Type::Class {
                    ref symbol_name, ..
                } = resolved_type
                    && let Some(class_id) = self
                        .symbol_table
                        .resolve_symbol(self.source_id, symbol_name)
                {
                    self.resolved_symbols.insert(instance_type.span(), class_id);
                }

                if let Type::Class {
                    ref symbol_name,
                    ref type_arguments,
                } = resolved_type
                    && let Some(class_id) =
                        self.resolve_class_symbol_id(symbol_name, type_arguments)
                    && let Some(class_entry) = self.symbol_table.get_symbol(class_id)
                {
                    let mut ctor_substitutions = HashMap::default();
                    if !type_arguments.is_empty() {
                        let simple_sym = symbol_name
                            .rsplit_once("::")
                            .map_or(symbol_name.as_str(), |(_, leaf)| leaf);
                        let generic_param_names = self
                            .blueprint_registry
                            .blueprints
                            .get(symbol_name)
                            .or_else(|| self.blueprint_registry.simple_blueprints.get(simple_sym))
                            .map(|blueprint| blueprint.parameter_names.as_slice())
                            .filter(|names| !names.is_empty())
                            .unwrap_or(class_entry.parameter_names.as_slice());
                        if generic_param_names.len() == type_arguments.len() {
                            for (param_name, concrete_arg) in
                                generic_param_names.iter().zip(type_arguments.iter())
                            {
                                ctor_substitutions.insert(param_name.clone(), concrete_arg.clone());
                            }
                        }
                    }
                    let ctors: Vec<SymbolId> = class_entry
                        .members
                        .iter()
                        .filter_map(|&mid| {
                            self.symbol_table.get_symbol(mid).and_then(|sym_entry| {
                                if sym_entry.name == solix_common::CTOR_SYMBOL {
                                    Some(mid)
                                } else {
                                    None
                                }
                            })
                        })
                        .collect();

                    if !ctors.is_empty() {
                        let mut found_ctor = false;
                        for ctor_id in ctors {
                            if let Some(ctor_symbol) = self.symbol_table.get_symbol(ctor_id)
                                && let Type::FunctionPointer {
                                    ref parameter_types,
                                    ..
                                } = ctor_symbol.symbol_type
                                && parameter_types.len() == evaluated_arg_types.len()
                            {
                                let substituted_params: Vec<Type> = parameter_types
                                    .iter()
                                    .map(|expected_param| {
                                        if ctor_substitutions.is_empty() {
                                            expected_param.clone()
                                        } else {
                                            Self::substitute_type(
                                                expected_param,
                                                &ctor_substitutions,
                                            )
                                        }
                                    })
                                    .collect();
                                if substituted_params
                                    .iter()
                                    .zip(arguments.iter())
                                    .zip(&evaluated_arg_types)
                                    .all(|((expected_param, argument_expr), actual_arg)| {
                                        actual_arg.is_assignable_to(expected_param, &|src, tgt| {
                                            self.check_is_subtype(src, tgt)
                                        }) || actual_arg == expected_param
                                            || is_literal_compatible_with_type(
                                                argument_expr,
                                                expected_param,
                                            )
                                            || (matches!(actual_arg, Type::Null)
                                                && matches!(
                                                    expected_param,
                                                    Type::Unresolved(_)
                                                        | Type::GenericParameter { .. }
                                                ))
                                    })
                                {
                                    for (expected_param, argument_expr) in
                                        substituted_params.iter().zip(arguments.iter())
                                    {
                                        if is_literal_compatible_with_type(
                                            argument_expr,
                                            expected_param,
                                        ) {
                                            coerce_literal_node_type(
                                                self.node_types,
                                                argument_expr,
                                                expected_param,
                                            );
                                        }
                                    }
                                    let caller_pkg = self
                                        .symbol_table
                                        .file_packages
                                        .get(self.source_id as usize)
                                        .map(String::as_str)
                                        .unwrap_or("");
                                    let ctor_pkg = self
                                        .symbol_table
                                        .file_packages
                                        .get(ctor_symbol.source_id as usize)
                                        .map(String::as_str)
                                        .unwrap_or("");
                                    if (ctor_symbol.is_private()
                                        && self.current_class != Some(class_id))
                                        || (ctor_symbol.modifiers.contains(
                                            &crate::phases::parser::declarations::Modifier::Internal,
                                        ) && caller_pkg != ctor_pkg)
                                    {
                                        self.errors.push(BindingError::PrivateAccessViolation {
                                            member_name: "constructor".to_string(),
                                            owner_class: symbol_name.clone(),
                                            span: instance_type.span().to_source_span(),
                                        });
                                    }
                                    self.resolved_symbols.insert(*span, ctor_id);
                                    found_ctor = true;
                                    break;
                                }
                            }
                        }
                        if !found_ctor {
                            let arg_str = evaluated_arg_types
                                .iter()
                                .map(|arg_type| arg_type.to_string())
                                .collect::<Vec<_>>()
                                .join(", ");
                            self.errors.push(BindingError::NoMatchingOverload {
                                method_name: format!("{symbol_name}.constructor"),
                                argument_types: arg_str,
                                span: instance_type.span().to_source_span(),
                            });
                        }
                    } else if !evaluated_arg_types.is_empty() {
                        let arg_str = evaluated_arg_types
                            .iter()
                            .map(|arg_type| arg_type.to_string())
                            .collect::<Vec<_>>()
                            .join(", ");
                        self.errors.push(BindingError::NoMatchingOverload {
                            method_name: format!("{symbol_name}.constructor"),
                            argument_types: arg_str,
                            span: instance_type.span().to_source_span(),
                        });
                    }
                }

                if matches!(resolved_type, Type::Interface { .. }) {
                    self.errors
                        .push(BindingError::CannotInstantiateAbstractType {
                            type_name: resolved_type.to_string(),
                            span: instance_type.span().to_source_span(),
                        });
                } else if let Type::Class {
                    ref symbol_name, ..
                } = resolved_type
                    && let Some(class_id) = self
                        .symbol_table
                        .resolve_symbol(self.source_id, symbol_name)
                    && let Some(class_entry) = self.symbol_table.get_symbol(class_id)
                    && class_entry.modifiers.contains(&Modifier::Abstract)
                {
                    self.errors
                        .push(BindingError::CannotInstantiateAbstractType {
                            type_name: symbol_name.clone(),
                            span: instance_type.span().to_source_span(),
                        });
                }

                // If generic class instantiation, monomorphize on the fly
                self.ensure_type_monomorphized(&resolved_type);

                resolved_type
            }
            Expression::ArrayCreation {
                element_type, size, ..
            } => {
                let resolved_element = self.resolve_type(element_type);
                let size_type = self.evaluate_expression_type(size);
                if !size_type.is_signed_integer()
                    && !size_type.is_unsigned_integer()
                    && size_type != Type::Error
                {
                    self.errors.push(BindingError::ArrayLengthNotInteger {
                        found: size_type.to_string(),
                        span: size.span().to_source_span(),
                    });
                } else if let Some(constant_length) = evaluate_integer_constant(size)
                    && constant_length < 0
                {
                    self.errors.push(BindingError::NegativeArrayLength {
                        span: size.span().to_source_span(),
                    });
                }
                match resolved_element.unwrap_alias().clone() {
                    Type::Array {
                        element_type: inner_element,
                        depth,
                    } => Type::Array {
                        element_type: inner_element,
                        depth: depth + 1,
                    },
                    _ => Type::Array {
                        element_type: Box::new(resolved_element),
                        depth: 1,
                    },
                }
            }
            Expression::ArrayLiteral { elements, .. } => {
                let element_types: Vec<Type> = elements
                    .iter()
                    .map(|element| self.evaluate_expression_type(element))
                    .collect();
                let mut element_type = element_types
                    .first()
                    .cloned()
                    .unwrap_or(Type::Primitive(PrimitiveKind::Int32));

                for current_elem_type in &element_types {
                    if *current_elem_type == Type::Primitive(PrimitiveKind::Float64) {
                        element_type = Type::Primitive(PrimitiveKind::Float64);
                    } else if *current_elem_type == Type::Primitive(PrimitiveKind::Float32)
                        && element_type != Type::Primitive(PrimitiveKind::Float64)
                    {
                        element_type = Type::Primitive(PrimitiveKind::Float32);
                    } else if *current_elem_type == Type::Primitive(PrimitiveKind::Int64)
                        && !element_type.is_floating_point()
                    {
                        element_type = Type::Primitive(PrimitiveKind::Int64);
                    }
                }

                for (element, elem_type) in elements.iter().zip(element_types.iter()) {
                    let is_compatible = elem_type.is_assignable_to(&element_type, &|src, tgt| {
                        self.check_is_subtype(src, tgt)
                    }) || element_type
                        .is_assignable_to(elem_type, &|src, tgt| self.check_is_subtype(src, tgt))
                        || is_literal_compatible_with_type(element, &element_type);
                    if is_compatible {
                        self.coerce_literal_node_type(element, &element_type);
                    } else if *elem_type != Type::Error && element_type != Type::Error {
                        self.errors.push(BindingError::TypeMismatch {
                            expected: element_type.to_string(),
                            found: format!(
                                "Incompatible types in array literal: expected '{element_type}', found '{elem_type}'"
                            ),
                            span: element.span().to_source_span(),
                        });
                    }
                }
                match element_type {
                    Type::Array {
                        element_type: inner_element,
                        depth,
                    } => Type::Array {
                        element_type: inner_element,
                        depth: depth + 1,
                    },
                    other => Type::Array {
                        element_type: Box::new(other),
                        depth: 1,
                    },
                }
            }
            Expression::TupleCreation { elements, .. } => {
                let element_types: Vec<Type> = elements
                    .iter()
                    .map(|element| self.evaluate_expression_type(element))
                    .collect();
                Type::Tuple(element_types)
            }
            Expression::Block { result, .. } => {
                if let Some(res) = result {
                    self.evaluate_expression_type(res)
                } else {
                    Type::Primitive(PrimitiveKind::Void)
                }
            }
            Expression::Cast {
                target_type,
                expression,
                span,
            } => {
                let src_type = self.evaluate_expression_type(expression);
                let tgt_type = self.resolve_type(target_type);

                let src_unwrapped = src_type.unwrap_alias();
                let tgt_unwrapped = tgt_type.unwrap_alias();
                let is_deferred_type = |ty: &Type| {
                    matches!(
                        ty,
                        Type::GenericParameter { .. }
                            | Type::Unresolved(_)
                            | Type::Error
                            | Type::Primitive(PrimitiveKind::TuplePrimitive)
                    )
                };
                let is_numeric_or_char = |ty: &Type| {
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
                                | PrimitiveKind::Float32
                                | PrimitiveKind::Float64
                                | PrimitiveKind::Char
                        )
                    )
                };

                let is_tuple_element_cast =
                    if let Expression::ArrayAccess { array, .. } = &**expression {
                        matches!(
                            self.node_types.get(&array.span()),
                            Some(Type::Tuple(_) | Type::Primitive(PrimitiveKind::TuplePrimitive))
                        )
                    } else {
                        false
                    };

                if !is_tuple_element_cast
                    && !is_deferred_type(src_unwrapped)
                    && !is_deferred_type(tgt_unwrapped)
                {
                    let cast_allowed = match (src_unwrapped, tgt_unwrapped) {
                        (
                            Type::Class {
                                symbol_name: src_cls,
                                ..
                            },
                            Type::Class {
                                symbol_name: tgt_cls,
                                ..
                            },
                        ) => {
                            self.check_is_subtype(src_cls, tgt_cls)
                                || self.check_is_subtype(tgt_cls, src_cls)
                        }
                        (
                            Type::Class { .. } | Type::Interface { .. },
                            Type::Class { .. } | Type::Interface { .. },
                        ) => true,
                        (Type::Null, tgt) if tgt.is_reference_type() => true,
                        (Type::Tuple(_), _) => true,
                        (Type::Enum { .. }, tgt)
                            if tgt.is_signed_integer() || tgt.is_unsigned_integer() =>
                        {
                            true
                        }
                        (src, tgt) if is_numeric_or_char(src) && is_numeric_or_char(tgt) => true,
                        (
                            Type::Primitive(PrimitiveKind::Bool),
                            Type::Primitive(PrimitiveKind::Bool),
                        ) => true,
                        (src, tgt) if src == tgt => true,
                        _ => false,
                    };
                    if !cast_allowed {
                        self.errors.push(BindingError::InvalidCastType {
                            source_type: src_type.to_string(),
                            target_type: tgt_type.to_string(),
                            span: span.to_source_span(),
                        });
                    }
                }
                tgt_type
            }
            Expression::Instanceof {
                expression,
                target_type,
                span,
            } => {
                let src_type = self.evaluate_expression_type(expression);
                let tgt_type = self.resolve_type(target_type);
                let is_tuple_access = if let Expression::ArrayAccess { array, .. } = &**expression {
                    matches!(
                        self.evaluate_expression_type(array),
                        Type::Tuple(_) | Type::Primitive(PrimitiveKind::TuplePrimitive)
                    )
                } else {
                    false
                };

                if !is_tuple_access
                    && ((self.type_substitutions.is_empty() && src_type.is_primitive())
                        || tgt_type.is_primitive())
                {
                    self.errors.push(BindingError::InvalidTypeForInstanceOf {
                        found: if src_type.is_primitive() {
                            src_type.to_string()
                        } else {
                            tgt_type.to_string()
                        },
                        span: span.to_source_span(),
                    });
                }
                if let Type::Unresolved(ref name) = tgt_type {
                    self.errors.push(BindingError::UndefinedSymbol {
                        symbol_name: format!(
                            "Cannot resolve type '{name}' in instanceof expression"
                        ),
                        span: target_type.span().to_source_span(),
                    });
                }
                Type::Primitive(PrimitiveKind::Bool)
            }
            Expression::Ternary {
                span,
                condition,
                then_branch,
                else_branch,
            } => {
                let cond_type = self.evaluate_expression_type(condition);
                if cond_type != Type::Primitive(PrimitiveKind::Bool) && cond_type != Type::Error {
                    self.errors.push(BindingError::TypeMismatch {
                        expected: "bool".to_string(),
                        found: format!(
                            "Ternary condition must be of type 'bool', got '{cond_type}'"
                        ),
                        span: condition.span().to_source_span(),
                    });
                }
                let then_type = self.evaluate_expression_type(then_branch);
                let else_type = self.evaluate_expression_type(else_branch);
                if !then_type
                    .is_assignable_to(&else_type, &|src, tgt| self.check_is_subtype(src, tgt))
                    && !else_type
                        .is_assignable_to(&then_type, &|src, tgt| self.check_is_subtype(src, tgt))
                    && then_type != Type::Error
                    && else_type != Type::Error
                {
                    self.errors.push(BindingError::TypeMismatch {
                        expected: then_type.to_string(),
                        found: format!("Ternary branches must have the same type, got '{then_type}' and '{else_type}'"),
                        span: span.to_source_span(),
                    });
                }
                then_type
            }
            Expression::Sizeof { target_type, .. } => {
                let resolved = self.resolve_type(target_type);
                if matches!(resolved, Type::Error | Type::Unresolved(_)) {
                    let type_name = if target_type.span().end as usize <= self.source_text.len() {
                        &self.source_text
                            [target_type.span().start as usize..target_type.span().end as usize]
                    } else {
                        "unknown"
                    };
                    let local_sym = self.symbol_table.resolve_symbol(self.source_id, type_name);
                    if let Some(sym_id) = local_sym
                        && let Some(sym_entry) = self.symbol_table.get_symbol(sym_id)
                    {
                        self.node_types
                            .insert(target_type.span(), sym_entry.symbol_type.clone());
                    } else {
                        self.errors.push(BindingError::UndefinedSymbol {
                            symbol_name: type_name.to_string(),
                            span: target_type.span().to_source_span(),
                        });
                    }
                } else {
                    self.node_types.insert(target_type.span(), resolved);
                }
                Type::Primitive(PrimitiveKind::Int32)
            }
            Expression::Default { target_type, .. } => {
                let resolved_type = self.resolve_type(target_type);
                if let Some(unresolved_name) = resolved_type.first_unresolved_name()
                    && !self.current_class_generic_names.contains(unresolved_name)
                    && !self.current_method_generic_names.contains(unresolved_name)
                {
                    self.errors.push(BindingError::UnknownTypeInDeclaration {
                        type_name: unresolved_name.to_string(),
                        span: target_type.span().to_source_span(),
                    });
                }
                resolved_type
            }
            Expression::Lambda {
                captures,
                parameters,
                body,
                ..
            } => {
                self.validate_lambda_captures(captures);
                self.evaluate_lambda_with_expected(parameters, body, None)
            }
            Expression::Assignment {
                target,
                operator,
                value,
                ..
            } => {
                let is_plain_assign = matches!(operator, TokenKind::OperatorAssign);
                let plain_ident_span = if is_plain_assign {
                    if let Expression::Identifier { span } = &**target {
                        self.suppress_uninit_ident_check = Some(*span);
                        Some(*span)
                    } else {
                        None
                    }
                } else {
                    None
                };
                let mut custom_index_setter_target: Option<Type> = None;
                let target_type = if let Expression::ArrayAccess {
                    span: access_span,
                    array,
                    index,
                } = &**target
                {
                    let array_type = self.evaluate_expression_type(array);
                    let index_type = self.evaluate_expression_type(index);
                    let is_builtin_string = matches!(
                        &array_type,
                        Type::Class { symbol_name, .. }
                            if symbol_name == "std.string"
                                || symbol_name == "string"
                                || symbol_name == "std::string"
                    );
                    if let Type::Class {
                        ref symbol_name,
                        ref type_arguments,
                    } = array_type
                        && !is_builtin_string
                    {
                        if let Some((setter_val_type, _)) = self.resolve_class_index_setter(
                            symbol_name,
                            type_arguments,
                            &index_type,
                        ) {
                            custom_index_setter_target = Some(setter_val_type.clone());
                            if is_plain_assign {
                                self.node_types
                                    .insert(*access_span, setter_val_type.clone());
                                setter_val_type
                            } else if let Some((getter_type, _)) = self.resolve_class_operator(
                                symbol_name,
                                type_arguments,
                                "[]",
                                std::slice::from_ref(&index_type),
                            ) {
                                self.node_types.insert(*access_span, getter_type.clone());
                                getter_type
                            } else {
                                self.errors.push(BindingError::NonIndexableType {
                                    found: array_type.to_string(),
                                    span: access_span.to_source_span(),
                                });
                                Type::Error
                            }
                        } else {
                            self.errors.push(BindingError::NonIndexableType {
                                found: array_type.to_string(),
                                span: access_span.to_source_span(),
                            });
                            Type::Error
                        }
                    } else {
                        self.evaluate_expression_type(target)
                    }
                } else {
                    self.evaluate_expression_type(target)
                };
                self.suppress_uninit_ident_check = None;
                let _ = &custom_index_setter_target;

                // Check const and L-value assignment
                match &**target {
                    Expression::Identifier {
                        span: identifier_span,
                    } => {
                        let identifier_name =
                            if identifier_span.end as usize <= self.source_text.len() {
                                &self.source_text
                                    [identifier_span.start as usize..identifier_span.end as usize]
                            } else {
                                ""
                            };
                        if identifier_name == "this" || identifier_name == "super" {
                            self.errors.push(BindingError::CannotAssignToReadOnly {
                                name: identifier_name.to_string(),
                                span: identifier_span.to_source_span(),
                            });
                        } else if let Some(&symbol_id) = self.resolved_symbols.get(identifier_span)
                            && let Some(symbol_entry) = self.symbol_table.get_symbol(symbol_id)
                        {
                            if symbol_entry.is_const {
                                self.errors.push(BindingError::CannotAssignToConst {
                                    variable_name: identifier_name.to_string(),
                                    span: identifier_span.to_source_span(),
                                });
                            } else if self.is_read_only_symbol(symbol_entry) {
                                self.errors.push(BindingError::CannotAssignToReadOnly {
                                    name: identifier_name.to_string(),
                                    span: identifier_span.to_source_span(),
                                });
                            }
                        }
                    }
                    Expression::MemberAccess { member_span, .. } => {
                        let member_name = if member_span.end as usize <= self.source_text.len() {
                            &self.source_text[member_span.start as usize..member_span.end as usize]
                        } else {
                            ""
                        };
                        if let Some(&symbol_id) = self.resolved_symbols.get(member_span)
                            && let Some(symbol_entry) = self.symbol_table.get_symbol(symbol_id)
                        {
                            if symbol_entry.is_const {
                                self.errors.push(BindingError::CannotAssignToConst {
                                    variable_name: member_name.to_string(),
                                    span: member_span.to_source_span(),
                                });
                            } else if self.is_read_only_symbol(symbol_entry) {
                                self.errors.push(BindingError::CannotAssignToReadOnly {
                                    name: member_name.to_string(),
                                    span: member_span.to_source_span(),
                                });
                            }
                        }
                    }
                    Expression::ArrayAccess { .. } => {}
                    _ => {
                        self.errors.push(BindingError::CannotAssignToReadOnly {
                            name: "<expression>".to_string(),
                            span: target.span().to_source_span(),
                        });
                    }
                }

                let value_type = match &**value {
                    Expression::Lambda {
                        captures,
                        parameters,
                        body,
                        ..
                    } => {
                        self.validate_lambda_captures(captures);
                        let lambda_type = self.evaluate_lambda_with_expected(
                            parameters,
                            body,
                            Some(&target_type),
                        );
                        self.node_types.insert(value.span(), lambda_type.clone());
                        lambda_type
                    }
                    _ => self.evaluate_expression_with_expected(value, Some(&target_type)),
                };

                let is_compatible = value_type
                    .is_assignable_to(&target_type, &|src, tgt| self.check_is_subtype(src, tgt))
                    || is_literal_compatible_with_type(value, &target_type);

                if is_compatible {
                    self.coerce_literal_node_type(value, &target_type);
                } else if target_type != Type::Error && value_type != Type::Error {
                    self.errors.push(BindingError::TypeMismatch {
                        expected: target_type.to_string(),
                        found: value_type.to_string(),
                        span: value.span().to_source_span(),
                    });
                }
                if let Some(ident_span) = plain_ident_span
                    && let Some(&sym_id) = self.resolved_symbols.get(&ident_span)
                    && self.tracked_locals.contains(&sym_id)
                {
                    self.initialized_locals.insert(sym_id);
                }
                target_type
            }
        }
    }

    fn validate_lambda_captures(&mut self, captures: &[Span]) {
        for cap_span in captures {
            let cap_name = self
                .source_text
                .get(cap_span.start as usize..cap_span.end as usize)
                .unwrap_or("");
            if cap_name == "this" {
                if self.is_static_method || self.current_class.is_none() {
                    self.errors.push(BindingError::undefined_symbol(
                        "Cannot capture 'this' outside of an instance method",
                        *cap_span,
                    ));
                }
            } else {
                let found = self
                    .symbol_table
                    .resolve_symbol(self.source_id, cap_name)
                    .is_some();
                if !found {
                    self.errors.push(BindingError::undefined_symbol(
                        format!("Undefined capture variable: {cap_name}"),
                        *cap_span,
                    ));
                }
            }
        }
    }

    /// Evaluates the semantic function pointer type of a lambda expression, optionally propagating expected parameter and return types.
    pub fn evaluate_lambda_with_expected(
        &mut self,
        parameters: &[Parameter],
        body: &LambdaBody,
        expected_type: Option<&Type>,
    ) -> Type {
        let (expected_return, expected_params) = match expected_type.map(|item| item.unwrap_alias())
        {
            Some(Type::FunctionPointer {
                return_type,
                parameter_types,
            }) => (
                Some((**return_type).clone()),
                Some(parameter_types.as_slice()),
            ),
            _ => (None, None),
        };

        self.symbol_table.enter_scope();
        let parameter_types: Vec<Type> = parameters
            .iter()
            .enumerate()
            .map(|(param_index, parameter)| {
                let param_name = self
                    .source_text
                    .get(parameter.name_span.start as usize..parameter.name_span.end as usize)
                    .unwrap_or("param");

                let resolved_param = self.resolve_type(&parameter.param_type);

                // If parameter was untyped in lambda syntax, its type resolves to Type::Unresolved matching param_name
                let param_type = if matches!(&resolved_param, Type::Unresolved(name) if name == param_name) {
                    if let Some(expected_list) = expected_params {
                        expected_list
                            .get(param_index)
                            .cloned()
                            .unwrap_or(Type::Primitive(PrimitiveKind::Int32))
                    } else {
                        Type::Primitive(PrimitiveKind::Int32)
                    }
                } else {
                    resolved_param
                };

                let param_symbol = SymbolEntry {
                    id: SymbolId(0),
                    name: param_name.to_string(),
                    fully_qualified_name: param_name.to_string(),
                    source_id: self.source_id,
                    span: parameter.span,
                    modifiers: Vec::new(),
                    symbol_type: param_type.clone(),
                    parent_symbol: None,
                    members: Vec::new(),
                    is_static: false,
                    is_const: false,
                    slot_index: Some(param_index as u32),
                    parameter_names: Vec::new(),
                };
                let param_id = self.symbol_table.insert_symbol(param_symbol);
                self.symbol_table.declare_local(param_name, param_id);
                param_type
            })
            .collect();

        let previous_return = self.current_method_return_type.take();
        if let Some(expected_ret) = &expected_return {
            self.current_method_return_type = Some(expected_ret.clone());
        }

        self.lambda_stack.push(LambdaContext {
            return_types: Vec::new(),
            expected_return: expected_return.clone(),
        });
        let saved_initialized_locals = self.initialized_locals.clone();

        let return_type = match body {
            LambdaBody::Expression(expr) => {
                let expr_type = self.evaluate_expression_type(expr);
                if let Some(expected_ret) = &expected_return {
                    if expr_type == Type::Error || expr_type == Type::Primitive(PrimitiveKind::Void)
                    {
                        expected_ret.clone()
                    } else {
                        expr_type
                    }
                } else {
                    expr_type
                }
            }
            LambdaBody::Block(block) => {
                self.visit_block_statement(block);
                if let Some(expected_ret) = &expected_return {
                    expected_ret.clone()
                } else {
                    let active_lambda = self.lambda_stack.last();
                    active_lambda
                        .and_then(|lambda_context| {
                            lambda_context
                                .return_types
                                .iter()
                                .find(|candidate| **candidate != Type::Error)
                                .cloned()
                        })
                        .unwrap_or(Type::Primitive(PrimitiveKind::Void))
                }
            }
        };

        self.initialized_locals = saved_initialized_locals;
        self.lambda_stack.pop();
        self.current_method_return_type = previous_return;
        self.symbol_table.exit_scope();

        Type::FunctionPointer {
            return_type: Box::new(return_type),
            parameter_types,
        }
    }

    fn is_subclass_or_same(&self, mut current: SymbolId, target: SymbolId) -> bool {
        if current == target {
            return true;
        }
        let mut visited_symbols = HashSet::new();
        visited_symbols.insert(current);
        while let Some(entry) = self.symbol_table.get_symbol(current) {
            if let Some(parent) = entry.parent_symbol {
                if parent == target {
                    return true;
                }
                if !visited_symbols.insert(parent) {
                    break;
                }
                current = parent;
            } else {
                break;
            }
        }
        false
    }

    pub fn check_is_subtype(&self, source_name: &str, target_name: &str) -> bool {
        if source_name == target_name {
            return true;
        }
        // Compare dot- and `::`-separated path segments without heap-allocating `replace(...)`.
        fn split_segments(path: &str) -> impl Iterator<Item = &str> {
            path.split(['.', ':']).filter(|seg| !seg.is_empty())
        }
        if split_segments(source_name).eq(split_segments(target_name)) {
            return true;
        }
        let source_clean = source_name.rsplit(['.', ':']).next().unwrap_or(source_name);
        let target_clean = target_name.rsplit(['.', ':']).next().unwrap_or(target_name);
        let source_qualified = source_name.contains('.') || source_name.contains("::");
        let target_qualified = target_name.contains('.') || target_name.contains("::");
        let both_qualified = source_qualified && target_qualified;
        if !both_qualified && source_clean == target_clean {
            return true;
        }

        let source_id = match self
            .blueprint_registry
            .instantiated_classes
            .get(source_name)
            .copied()
            .or_else(|| {
                if let Some(base) = source_name.split('<').next() {
                    let base_clean = base.rsplit(['.', ':']).next().unwrap_or(base);
                    self.symbol_table
                        .resolve_symbol(self.source_id, base)
                        .or_else(|| self.symbol_table.resolve_symbol(self.source_id, base_clean))
                } else {
                    None
                }
            })
            .or_else(|| {
                self.symbol_table
                    .resolve_symbol(self.source_id, source_name)
            })
            .or_else(|| {
                self.symbol_table
                    .resolve_symbol(self.source_id, source_clean)
            }) {
            Some(identifier) => identifier,
            None => return false,
        };
        let target_id = match self
            .symbol_table
            .resolve_symbol(self.source_id, target_name)
            .or_else(|| {
                self.symbol_table
                    .resolve_symbol(self.source_id, target_clean)
            }) {
            Some(identifier) => identifier,
            None => return false,
        };

        if self.is_subclass_or_same(source_id, target_id) {
            return true;
        }

        // Interface conformance check
        let mut current_symbol_identifier = Some(source_id);
        let mut visited_identifiers = HashSet::new();
        while let Some(current_class_identifier) = current_symbol_identifier {
            if !visited_identifiers.insert(current_class_identifier) {
                break;
            }
            if let Some(layout) = self.layouts.get(&current_class_identifier)
                && (layout.itable_methods.contains_key(target_name)
                    || layout.itable_methods.contains_key(target_clean))
            {
                return true;
            }
            current_symbol_identifier = self
                .symbol_table
                .get_symbol(current_class_identifier)
                .and_then(|symbol_entry| symbol_entry.parent_symbol);
        }

        false
    }

    fn match_method_signature(
        &self,
        parameter_types: &[Type],
        return_type: &Type,
        generic_arguments: &[TypeAnnotation],
        evaluated_arg_types: &[Type],
        arguments: &[Expression],
    ) -> Option<Type> {
        if parameter_types.len() != evaluated_arg_types.len() {
            return None;
        }

        let mut generic_param_order = Vec::new();
        Self::collect_generic_params(return_type, &mut generic_param_order);
        for parameter_type in parameter_types {
            Self::collect_generic_params(parameter_type, &mut generic_param_order);
        }

        let mut generic_params_in_args = Vec::new();
        for parameter_type in parameter_types {
            Self::collect_generic_params(parameter_type, &mut generic_params_in_args);
        }

        if generic_arguments.is_empty() && generic_params_in_args.is_empty() {
            let is_matched = parameter_types
                .iter()
                .zip(evaluated_arg_types)
                .enumerate()
                .all(|(arg_index, (expected_type, actual_type))| {
                    actual_type.is_assignable_to(expected_type, &|src, tgt| {
                        self.check_is_subtype(src, tgt)
                    }) || actual_type == expected_type
                        || is_literal_compatible_with_type(&arguments[arg_index], expected_type)
                });
            if is_matched {
                Some(return_type.clone())
            } else {
                None
            }
        } else {
            let mut substitutions: HashMap<String, Type> = HashMap::new();
            if !generic_arguments.is_empty() {
                if generic_arguments.len() != generic_param_order.len() {
                    return None;
                }
                for (param_name, type_annotation) in
                    generic_param_order.iter().zip(generic_arguments)
                {
                    let resolved_type = resolve_type_annotation(
                        self.source_id,
                        self.source_text,
                        type_annotation,
                        self.symbol_table,
                    );
                    let substituted_type =
                        Self::substitute_type(&resolved_type, &self.type_substitutions);
                    substitutions.insert(param_name.clone(), substituted_type);
                }
            } else {
                for (parameter_type, argument_type) in
                    parameter_types.iter().zip(evaluated_arg_types)
                {
                    if !Self::deduce_template_argument(
                        parameter_type,
                        argument_type,
                        &mut substitutions,
                    ) {
                        return None;
                    }
                }
                for param_name in &generic_params_in_args {
                    if !substitutions.contains_key(param_name) {
                        return None;
                    }
                }
            }

            let concrete_params: Vec<Type> = parameter_types
                .iter()
                .map(|param_type| Self::substitute_type(param_type, &substitutions))
                .collect();
            let concrete_return = Self::substitute_type(return_type, &substitutions);

            let is_matched = concrete_params
                .iter()
                .zip(evaluated_arg_types)
                .enumerate()
                .all(|(arg_index, (expected, actual))| {
                    actual.is_assignable_to(expected, &|src, tgt| self.check_is_subtype(src, tgt))
                        || actual == expected
                        || is_literal_compatible_with_type(&arguments[arg_index], expected)
                });
            if is_matched {
                Some(concrete_return)
            } else {
                None
            }
        }
    }

    fn collect_generic_params(target_type: &Type, generic_param_order: &mut Vec<String>) {
        match target_type {
            Type::Unresolved(name) | Type::GenericParameter { name, .. } => {
                if !generic_param_order.contains(name) {
                    generic_param_order.push(name.clone());
                }
            }
            Type::Array { element_type, .. } => {
                Self::collect_generic_params(element_type, generic_param_order);
            }
            Type::Tuple(element_types) => {
                for element_type in element_types {
                    Self::collect_generic_params(element_type, generic_param_order);
                }
            }
            Type::FunctionPointer {
                parameter_types,
                return_type,
            } => {
                Self::collect_generic_params(return_type, generic_param_order);
                for parameter_type in parameter_types {
                    Self::collect_generic_params(parameter_type, generic_param_order);
                }
            }
            Type::Class { type_arguments, .. } | Type::Interface { type_arguments, .. } => {
                for type_arg in type_arguments {
                    Self::collect_generic_params(type_arg, generic_param_order);
                }
            }
            Type::Alias { target_type, .. } => {
                Self::collect_generic_params(target_type, generic_param_order);
            }
            _ => {}
        }
    }

    fn deduce_template_argument(
        pattern_type: &Type,
        concrete_type: &Type,
        substitutions: &mut HashMap<String, Type>,
    ) -> bool {
        match pattern_type {
            Type::Unresolved(param_name)
            | Type::GenericParameter {
                name: param_name, ..
            } => {
                if let Some(existing_type) = substitutions.get(param_name) {
                    existing_type == concrete_type
                } else {
                    substitutions.insert(param_name.clone(), concrete_type.clone());
                    true
                }
            }
            Type::Array {
                element_type: pattern_element,
                depth: pattern_depth,
            } => {
                if let Type::Array {
                    element_type: concrete_element,
                    depth: concrete_depth,
                } = concrete_type
                {
                    if pattern_depth != concrete_depth {
                        return false;
                    }
                    Self::deduce_template_argument(pattern_element, concrete_element, substitutions)
                } else {
                    false
                }
            }
            Type::Tuple(pattern_elements) => {
                if let Type::Tuple(concrete_elements) = concrete_type {
                    if pattern_elements.len() != concrete_elements.len() {
                        return false;
                    }
                    for (pattern_element, concrete_element) in
                        pattern_elements.iter().zip(concrete_elements)
                    {
                        if !Self::deduce_template_argument(
                            pattern_element,
                            concrete_element,
                            substitutions,
                        ) {
                            return false;
                        }
                    }
                    true
                } else {
                    false
                }
            }
            Type::Class {
                symbol_name: pattern_symbol_name,
                type_arguments: pattern_type_arguments,
            } => {
                if let Type::Class {
                    symbol_name: concrete_symbol_name,
                    type_arguments: concrete_type_arguments,
                } = concrete_type
                {
                    let pattern_norm = pattern_symbol_name.replace('.', "::");
                    let concrete_norm = concrete_symbol_name.replace('.', "::");
                    let names_match = pattern_norm == concrete_norm
                        || ((!pattern_norm.contains("::") || !concrete_norm.contains("::"))
                            && pattern_norm.rsplit("::").next()
                                == concrete_norm.rsplit("::").next());
                    if !names_match || pattern_type_arguments.len() != concrete_type_arguments.len()
                    {
                        return false;
                    }
                    for (pattern_argument, concrete_argument) in
                        pattern_type_arguments.iter().zip(concrete_type_arguments)
                    {
                        if !Self::deduce_template_argument(
                            pattern_argument,
                            concrete_argument,
                            substitutions,
                        ) {
                            return false;
                        }
                    }
                    true
                } else {
                    false
                }
            }
            Type::Interface {
                symbol_name: pattern_symbol_name,
                type_arguments: pattern_type_arguments,
            } => {
                if let Type::Interface {
                    symbol_name: concrete_symbol_name,
                    type_arguments: concrete_type_arguments,
                } = concrete_type
                {
                    let pattern_norm = pattern_symbol_name.replace('.', "::");
                    let concrete_norm = concrete_symbol_name.replace('.', "::");
                    let names_match = pattern_norm == concrete_norm
                        || ((!pattern_norm.contains("::") || !concrete_norm.contains("::"))
                            && pattern_norm.rsplit("::").next()
                                == concrete_norm.rsplit("::").next());
                    if !names_match || pattern_type_arguments.len() != concrete_type_arguments.len()
                    {
                        return false;
                    }
                    for (pattern_argument, concrete_argument) in
                        pattern_type_arguments.iter().zip(concrete_type_arguments)
                    {
                        if !Self::deduce_template_argument(
                            pattern_argument,
                            concrete_argument,
                            substitutions,
                        ) {
                            return false;
                        }
                    }
                    true
                } else {
                    false
                }
            }
            Type::FunctionPointer {
                parameter_types: pattern_parameters,
                return_type: pattern_return,
            } => {
                if let Type::FunctionPointer {
                    parameter_types: concrete_parameters,
                    return_type: concrete_return,
                } = concrete_type
                {
                    if pattern_parameters.len() != concrete_parameters.len() {
                        return false;
                    }
                    if !Self::deduce_template_argument(
                        pattern_return,
                        concrete_return,
                        substitutions,
                    ) {
                        return false;
                    }
                    for (pattern_param, concrete_param) in
                        pattern_parameters.iter().zip(concrete_parameters)
                    {
                        if !Self::deduce_template_argument(
                            pattern_param,
                            concrete_param,
                            substitutions,
                        ) {
                            return false;
                        }
                    }
                    true
                } else {
                    false
                }
            }
            Type::Alias { target_type, .. } => {
                Self::deduce_template_argument(target_type, concrete_type, substitutions)
            }
            _ => pattern_type == concrete_type,
        }
    }

    fn substitute_type(target_type: &Type, substitutions: &HashMap<String, Type>) -> Type {
        match target_type {
            Type::Unresolved(name) | Type::GenericParameter { name, .. } => substitutions
                .get(name)
                .cloned()
                .unwrap_or_else(|| target_type.clone()),
            Type::Array {
                element_type,
                depth,
            } => match Self::substitute_type(element_type, substitutions) {
                Type::Array {
                    element_type: inner_element,
                    depth: inner_depth,
                } => Type::Array {
                    element_type: inner_element,
                    depth: depth + inner_depth,
                },
                substituted_element => Type::Array {
                    element_type: Box::new(substituted_element),
                    depth: *depth,
                },
            },
            Type::Tuple(element_types) => Type::Tuple(
                element_types
                    .iter()
                    .map(|elem| Self::substitute_type(elem, substitutions))
                    .collect(),
            ),
            Type::FunctionPointer {
                parameter_types,
                return_type,
            } => Type::FunctionPointer {
                parameter_types: parameter_types
                    .iter()
                    .map(|param| Self::substitute_type(param, substitutions))
                    .collect(),
                return_type: Box::new(Self::substitute_type(return_type, substitutions)),
            },
            Type::Class {
                symbol_name,
                type_arguments,
            } => Type::Class {
                symbol_name: symbol_name.clone(),
                type_arguments: type_arguments
                    .iter()
                    .map(|arg| Self::substitute_type(arg, substitutions))
                    .collect(),
            },
            Type::Interface {
                symbol_name,
                type_arguments,
            } => Type::Interface {
                symbol_name: symbol_name.clone(),
                type_arguments: type_arguments
                    .iter()
                    .map(|arg| Self::substitute_type(arg, substitutions))
                    .collect(),
            },
            Type::Alias {
                alias_name,
                target_type,
            } => Type::Alias {
                alias_name: alias_name.clone(),
                target_type: Box::new(Self::substitute_type(target_type, substitutions)),
            },
            _ => target_type.clone(),
        }
    }

    fn is_valid_statement_expression(expr: &Expression) -> bool {
        match expr {
            Expression::MethodCall { .. }
            | Expression::Assignment { .. }
            | Expression::NewInstance { .. }
            | Expression::ArrayCreation { .. }
            | Expression::Block { .. } => true,
            Expression::Unary { operator, .. } => {
                matches!(
                    operator,
                    TokenKind::OperatorIncrement | TokenKind::OperatorDecrement
                )
            }
            Expression::Ternary {
                then_branch,
                else_branch,
                ..
            } => {
                Self::is_valid_statement_expression(then_branch)
                    && Self::is_valid_statement_expression(else_branch)
            }
            _ => false,
        }
    }

    fn format_callable_statement_hint(
        &self,
        expr: &Expression,
        evaluated_type: &Type,
    ) -> Option<String> {
        let is_callable_type = matches!(evaluated_type, Type::FunctionPointer { .. });
        match expr {
            Expression::Identifier { span } => {
                let is_callable_symbol = self
                    .resolved_symbols
                    .get(span)
                    .and_then(|sym_id| self.symbol_table.get_symbol(*sym_id))
                    .is_some_and(|entry| matches!(entry.symbol_type, Type::FunctionPointer { .. }));
                if is_callable_type || is_callable_symbol {
                    let ident = self.extract_span_text(*span);
                    if !ident.is_empty() {
                        return Some(format!(
                            "Function '{ident}' is referenced as a statement without being called; did you mean '{ident}()'?"
                        ));
                    }
                }
                None
            }
            Expression::MemberAccess {
                span, member_span, ..
            } => {
                let is_callable_symbol = self
                    .resolved_symbols
                    .get(member_span)
                    .and_then(|sym_id| self.symbol_table.get_symbol(*sym_id))
                    .is_some_and(|entry| matches!(entry.symbol_type, Type::FunctionPointer { .. }));
                if is_callable_type || is_callable_symbol {
                    let target_text = self.extract_span_text(*span);
                    if !target_text.is_empty() {
                        return Some(format!(
                            "Function '{target_text}' is referenced as a statement without being called; did you mean '{target_text}()'?"
                        ));
                    }
                }
                None
            }
            _ => None,
        }
    }

    fn extract_span_text(&self, span: Span) -> &str {
        self.source_text
            .get(span.start as usize..span.end as usize)
            .unwrap_or("")
    }

    fn resolve_class_symbol_id(
        &self,
        symbol_name: &str,
        type_arguments: &[Type],
    ) -> Option<SymbolId> {
        if !type_arguments.is_empty() {
            let mangled =
                crate::phases::binder::monomorphizer::GenericBlueprintRegistry::mangle_name(
                    symbol_name,
                    type_arguments,
                );
            self.blueprint_registry
                .instantiated_classes
                .get(&mangled)
                .copied()
                .or_else(|| self.symbol_table.resolve_symbol(self.source_id, &mangled))
                .or_else(|| {
                    self.symbol_table
                        .resolve_symbol(self.source_id, symbol_name)
                })
        } else {
            self.symbol_table
                .resolve_symbol(self.source_id, symbol_name)
        }
    }

    fn resolve_class_operator(
        &self,
        class_symbol_name: &str,
        type_arguments: &[Type],
        operator_token_str: &str,
        arg_types: &[Type],
    ) -> Option<(Type, Vec<Type>)> {
        let operator_member = solix_common::op_member_name(operator_token_str);
        let mut current_class_id = self.resolve_class_symbol_id(class_symbol_name, type_arguments);
        let mut visited_classes: smallvec::SmallVec<[SymbolId; 8]> = smallvec::SmallVec::new();
        let mut assignable_fallback: Option<(Type, Vec<Type>)> = None;

        while let Some(class_id) = current_class_id {
            if visited_classes.contains(&class_id) {
                break;
            }
            visited_classes.push(class_id);
            let Some(class_entry) = self.symbol_table.get_symbol(class_id) else {
                break;
            };
            for &child_id in &class_entry.members {
                let Some(child_entry) = self.symbol_table.get_symbol(child_id) else {
                    continue;
                };
                if child_entry.name != operator_member {
                    continue;
                }
                if let Type::FunctionPointer {
                    ref return_type,
                    ref parameter_types,
                } = child_entry.symbol_type
                {
                    if parameter_types.len() != arg_types.len() {
                        continue;
                    }
                    let exact_match = arg_types
                        .iter()
                        .zip(parameter_types.iter())
                        .all(|(arg_ty, param_ty)| arg_ty.unwrap_alias() == param_ty.unwrap_alias());
                    if exact_match {
                        return Some((*return_type.clone(), parameter_types.clone()));
                    }
                    if assignable_fallback.is_none() {
                        let compatible_match = arg_types.iter().zip(parameter_types.iter()).all(
                            |(arg_ty, param_ty)| {
                                arg_ty.is_assignable_to(param_ty, &|src, tgt| {
                                    self.check_is_subtype(src, tgt)
                                })
                            },
                        );
                        if compatible_match {
                            assignable_fallback =
                                Some((*return_type.clone(), parameter_types.clone()));
                        }
                    }
                }
            }
            current_class_id = class_entry.parent_symbol;
        }
        assignable_fallback
    }

    fn resolve_class_index_setter(
        &self,
        class_symbol_name: &str,
        type_arguments: &[Type],
        index_type: &Type,
    ) -> Option<(Type, Type)> {
        let operator_member = solix_common::op_member_name("[]");
        let mut current_class_id = self.resolve_class_symbol_id(class_symbol_name, type_arguments);
        let mut visited_classes = HashSet::new();
        let mut assignable_fallback: Option<(Type, Type)> = None;

        while let Some(class_id) = current_class_id {
            if !visited_classes.insert(class_id) {
                break;
            }
            let Some(class_entry) = self.symbol_table.get_symbol(class_id) else {
                break;
            };
            for &child_id in &class_entry.members {
                let Some(child_entry) = self.symbol_table.get_symbol(child_id) else {
                    continue;
                };
                if child_entry.name != operator_member {
                    continue;
                }
                if let Type::FunctionPointer {
                    ref return_type,
                    ref parameter_types,
                } = child_entry.symbol_type
                    && parameter_types.len() == 2
                {
                    if index_type.unwrap_alias() == parameter_types[0].unwrap_alias() {
                        return Some((parameter_types[1].clone(), *return_type.clone()));
                    }
                    if assignable_fallback.is_none()
                        && index_type.is_assignable_to(&parameter_types[0], &|src, tgt| {
                            self.check_is_subtype(src, tgt)
                        })
                    {
                        assignable_fallback =
                            Some((parameter_types[1].clone(), *return_type.clone()));
                    }
                }
            }
            current_class_id = class_entry.parent_symbol;
        }
        assignable_fallback
    }
}

impl<'ctx> AstVisitor for TypeCheckingVisitor<'ctx> {
    fn visit_class_declaration(&mut self, node: &ClassDeclaration) {
        let class_name = self
            .source_text
            .get(node.name_span.start as usize..node.name_span.end as usize)
            .unwrap_or("class");

        let file_package = self
            .symbol_table
            .file_packages
            .get(self.source_id as usize)
            .cloned()
            .unwrap_or_default();
        let decl_namespace = extract_namespace_path(&node.namespace_path, self.source_text);
        let effective_package = compute_effective_package(&file_package, &decl_namespace);
        let fully_qualified_name = if effective_package.is_empty() {
            class_name.to_string()
        } else {
            format!("{effective_package}::{class_name}")
        };

        let previous_active_package = self.symbol_table.active_package.clone();
        let resolved_pkg = node
            .resolved_symbol_id
            .and_then(|sym_id| self.symbol_table.get_symbol(SymbolId(sym_id)))
            .and_then(|sym_entry| {
                let base_fqn = sym_entry
                    .fully_qualified_name
                    .split('<')
                    .next()
                    .unwrap_or(&sym_entry.fully_qualified_name);
                base_fqn
                    .rsplit_once("::")
                    .map(|(pkg_part, _)| pkg_part.to_string())
            });
        if let Some(pkg) = resolved_pkg {
            self.symbol_table.active_package = Some(pkg);
        } else if !effective_package.is_empty() {
            self.symbol_table.active_package = Some(effective_package);
        }

        let previous_class = self.current_class;
        let previous_generic_names = self.current_class_generic_names.clone();
        let previous_generic_bounds = self.current_generic_bounds.clone();
        self.current_class = node
            .resolved_symbol_id
            .map(SymbolId)
            .or_else(|| self.symbol_table.lookup_global(&fully_qualified_name))
            .or_else(|| self.symbol_table.resolve_symbol(self.source_id, class_name));
        self.current_class_generic_names = node
            .generic_params
            .iter()
            .filter_map(|param| {
                let span = param.name_span;
                if let Some(slice) = self.source_text.get(span.start as usize..span.end as usize) {
                    let name = slice.to_string();
                    if !param.bounds.is_empty() {
                        let resolved_bounds: Vec<Type> = param
                            .bounds
                            .iter()
                            .map(|bound_annot| {
                                resolve_type_annotation(
                                    self.source_id,
                                    self.source_text,
                                    bound_annot,
                                    self.symbol_table,
                                )
                            })
                            .collect();
                        self.current_generic_bounds
                            .insert(name.clone(), resolved_bounds);
                    }
                    Some(name)
                } else {
                    None
                }
            })
            .collect();
        if self.current_class_generic_names.is_empty()
            && let Some(class_id) = self.current_class
            && let Some(class_entry) = self.symbol_table.get_symbol(class_id)
            && let Type::Class {
                ref symbol_name,
                ref type_arguments,
            } = class_entry.symbol_type
            && !type_arguments.is_empty()
        {
            let base_name = symbol_name.split('<').next().unwrap_or(symbol_name);
            let clean_base = base_name.replace("::", ".");
            let short_base = base_name.rsplit("::").next().unwrap_or(base_name);
            if let Some(blueprint) = self
                .blueprint_registry
                .blueprints
                .get(base_name)
                .or_else(|| self.blueprint_registry.blueprints.get(&clean_base))
                .or_else(|| self.blueprint_registry.blueprints.get(short_base))
            {
                for param_name in &blueprint.parameter_names {
                    self.current_class_generic_names.insert(param_name.clone());
                }
            }
        }

        for member in &node.members {
            match member {
                ClassMember::Field(field) => self.visit_field_declaration(field),
                ClassMember::Method(method) => self.visit_method_declaration(method),
                ClassMember::Constructor(constructor) => {
                    self.visit_constructor_declaration(constructor)
                }
                ClassMember::Destructor(destructor) => {
                    self.visit_destructor_declaration(destructor)
                }
                ClassMember::Operator(operator) => self.visit_operator_declaration(operator),
                ClassMember::Enum(enum_decl) => self.visit_enum_declaration(enum_decl),
                ClassMember::Class(class_decl) => self.visit_class_declaration(class_decl),
                ClassMember::Interface(iface_decl) => self.visit_interface_declaration(iface_decl),
            }
        }

        self.symbol_table.active_package = previous_active_package;
        self.current_class = previous_class;
        self.current_class_generic_names = previous_generic_names;
        self.current_generic_bounds = previous_generic_bounds;
    }

    fn visit_interface_declaration(&mut self, node: &InterfaceDeclaration) {
        let file_package = self
            .symbol_table
            .file_packages
            .get(self.source_id as usize)
            .cloned()
            .unwrap_or_default();
        let decl_namespace = extract_namespace_path(&node.namespace_path, self.source_text);
        let effective_package = compute_effective_package(&file_package, &decl_namespace);
        let previous_active_package = self.symbol_table.active_package.clone();
        let resolved_pkg = node
            .resolved_symbol_id
            .and_then(|sym_id| self.symbol_table.get_symbol(SymbolId(sym_id)))
            .and_then(|sym_entry| {
                let base_fqn = sym_entry
                    .fully_qualified_name
                    .split('<')
                    .next()
                    .unwrap_or(&sym_entry.fully_qualified_name);
                base_fqn
                    .rsplit_once("::")
                    .map(|(pkg_part, _)| pkg_part.to_string())
            });
        if let Some(pkg) = resolved_pkg {
            self.symbol_table.active_package = Some(pkg);
        } else if !effective_package.is_empty() {
            self.symbol_table.active_package = Some(effective_package);
        }

        let previous_generic_names = self.current_class_generic_names.clone();
        self.current_class_generic_names = node
            .generic_params
            .iter()
            .filter_map(|param| {
                let span = param.name_span;
                self.source_text
                    .get(span.start as usize..span.end as usize)
                    .map(str::to_string)
            })
            .collect();
        if self.current_class_generic_names.is_empty()
            && let Some(class_id) = self.current_class
            && let Some(class_entry) = self.symbol_table.get_symbol(class_id)
            && let Type::Class {
                ref symbol_name,
                ref type_arguments,
            } = class_entry.symbol_type
            && !type_arguments.is_empty()
        {
            let base_name = symbol_name.split('<').next().unwrap_or(symbol_name);
            let clean_base = base_name.replace("::", ".");
            let short_base = base_name.rsplit("::").next().unwrap_or(base_name);
            if let Some(blueprint) = self
                .blueprint_registry
                .blueprints
                .get(base_name)
                .or_else(|| self.blueprint_registry.blueprints.get(&clean_base))
                .or_else(|| self.blueprint_registry.blueprints.get(short_base))
            {
                for param_name in &blueprint.parameter_names {
                    self.current_class_generic_names.insert(param_name.clone());
                }
            }
        }

        for method in &node.methods {
            self.visit_method_declaration(method);
        }

        self.symbol_table.active_package = previous_active_package;
        self.current_class_generic_names = previous_generic_names;
    }

    fn visit_field_declaration(&mut self, node: &FieldDeclaration) {
        let field_name = self
            .source_text
            .get(node.name_span.start as usize..node.name_span.end as usize)
            .unwrap_or("field");
        let field_type = self.resolve_type(&node.field_type);
        self.ensure_type_monomorphized(&field_type);
        if node.modifiers.contains(&Modifier::Const) {
            if let Some(initializer) = &node.initializer {
                if !is_constant_expression_with_context(
                    initializer,
                    self.source_text,
                    self.symbol_table,
                    self.resolved_symbols,
                    self.source_id,
                ) {
                    let expression_text = self
                        .source_text
                        .get(initializer.span().start as usize..initializer.span().end as usize)
                        .unwrap_or("expression")
                        .to_string();
                    self.errors
                        .push(BindingError::InvalidExpressionInConstantContext {
                            reason: expression_text,
                            span: initializer.span().to_source_span(),
                        });
                }
            } else {
                self.errors
                    .push(BindingError::InvalidExpressionInConstantContext {
                        reason: field_name.to_string(),
                        span: node.name_span.to_source_span(),
                    });
            }
        }
        if let Some(initializer) = &node.initializer {
            let init_type = self.evaluate_expression_with_expected(initializer, Some(&field_type));
            let is_compatible = init_type
                .is_assignable_to(&field_type, &|src, tgt| self.check_is_subtype(src, tgt))
                || is_literal_compatible_with_type(initializer, &field_type);
            if is_compatible {
                self.coerce_literal_node_type(initializer, &field_type);
            } else if field_type != Type::Error && init_type != Type::Error {
                self.errors
                    .push(BindingError::FieldInitializerTypeMismatch {
                        field_name: field_name.to_string(),
                        expected: field_type.to_string(),
                        found: init_type.to_string(),
                        span: initializer.span().to_source_span(),
                    });
            }
        }
    }

    fn visit_method_declaration(&mut self, node: &MethodDeclaration) {
        let method_generic_names: std::collections::HashSet<String> = node
            .generic_params
            .iter()
            .filter_map(|param| {
                let span = param.name_span;
                self.source_text
                    .get(span.start as usize..span.end as usize)
                    .map(str::to_string)
            })
            .collect();

        let previous_method_generic_names = std::mem::replace(
            &mut self.current_method_generic_names,
            method_generic_names.clone(),
        );

        let return_type = self.resolve_type(&node.return_type);
        self.ensure_type_monomorphized(&return_type);
        self.node_types
            .insert(node.return_type.span(), return_type.clone());

        if let Some(unresolved_name) = return_type.first_unresolved_name()
            && !self.current_class_generic_names.contains(unresolved_name)
            && !method_generic_names.contains(unresolved_name)
        {
            self.errors.push(BindingError::UnknownTypeInDeclaration {
                type_name: unresolved_name.to_string(),
                span: node.return_type.span().to_source_span(),
            });
        }

        let previous_return = self.current_method_return_type.take();
        self.current_method_return_type = Some(return_type.clone());
        let previous_static = self.is_static_method;
        self.is_static_method = node.modifiers.contains(&Modifier::Static);
        let previous_scope_span = self.current_scope_span.replace(
            node.body
                .as_ref()
                .map_or(node.span, |body_block| body_block.span),
        );

        self.symbol_table.enter_scope();
        let saved_tracked_locals = std::mem::take(&mut self.tracked_locals);
        let saved_initialized_locals = std::mem::take(&mut self.initialized_locals);

        for (slot_index, parameter) in node.parameters.iter().enumerate() {
            let param_name = if parameter.name_span.end as usize <= self.source_text.len() {
                &self.source_text
                    [parameter.name_span.start as usize..parameter.name_span.end as usize]
            } else {
                "arg"
            };

            let param_type = if parameter.is_variadic {
                Type::Primitive(PrimitiveKind::TuplePrimitive)
            } else {
                let resolved_param = self.resolve_type(&parameter.param_type);
                self.ensure_type_monomorphized(&resolved_param);
                resolved_param
            };
            self.node_types
                .insert(parameter.name_span, param_type.clone());

            if param_type == Type::Primitive(PrimitiveKind::Void) {
                self.errors.push(BindingError::VoidTypeNotAllowedHere {
                    span: parameter.span.to_source_span(),
                });
            }
            if let Some(unresolved_name) = param_type.first_unresolved_name()
                && !self.current_class_generic_names.contains(unresolved_name)
                && !method_generic_names.contains(unresolved_name)
            {
                self.errors.push(BindingError::UnknownTypeInDeclaration {
                    type_name: unresolved_name.to_string(),
                    span: parameter.param_type.span().to_source_span(),
                });
            }

            if let Some(default_val) = &parameter.default_value {
                let default_type =
                    self.evaluate_expression_with_expected(default_val, Some(&param_type));
                let is_compatible = default_type
                    .is_assignable_to(&param_type, &|src, tgt| self.check_is_subtype(src, tgt))
                    || is_literal_compatible_with_type(default_val, &param_type);
                if is_compatible {
                    self.coerce_literal_node_type(default_val, &param_type);
                } else if param_type != Type::Error && default_type != Type::Error {
                    self.errors
                        .push(BindingError::ParameterDefaultValueMismatch {
                            parameter_name: param_name.to_string(),
                            expected: param_type.to_string(),
                            found: default_type.to_string(),
                            span: default_val.span().to_source_span(),
                        });
                }
            }

            let param_symbol = SymbolEntry {
                id: SymbolId(0),
                name: param_name.to_string(),
                fully_qualified_name: String::new(),
                source_id: self.source_id,
                span: parameter.span,
                modifiers: Vec::new(),
                symbol_type: param_type.clone(),
                parent_symbol: None,
                members: Vec::new(),
                is_static: false,
                is_const: false,
                slot_index: Some(slot_index as u32),
                parameter_names: Vec::new(),
            };
            if let Some(innermost_scope) = self.symbol_table.scope_stack.last()
                && innermost_scope.contains_key(param_name)
            {
                self.errors.push(BindingError::DuplicateSymbol {
                    symbol_name: format!(
                        "Parameter '{param_name}' is already defined in this parameter list"
                    ),
                    span: parameter.name_span.to_source_span(),
                });
            }
            let param_id = self.symbol_table.insert_symbol(param_symbol);
            self.symbol_table.declare_local(param_name, param_id);
            self.symbol_table.record_local_symbol(LocalSymbolEntry {
                name: param_name.to_string(),
                symbol_type: param_type.clone(),
                decl_span: parameter.name_span,
                scope_span: node.span,
                source_id: self.source_id,
                is_const: false,
                symbol_id: param_id,
            });
            self.resolved_symbols.insert(parameter.name_span, param_id);
            self.node_types.insert(parameter.name_span, param_type);
        }

        if let Some(body) = &node.body {
            for statement in &body.statements {
                self.visit_statement(statement);
            }

            if !return_type.is_void()
                && !node.modifiers.contains(&Modifier::Abstract)
                && !node.modifiers.contains(&Modifier::Native)
                && !node.modifiers.contains(&Modifier::Extern)
                && !node.has_syntax_errors
                && !block_definitely_returns(body)
            {
                let method_name = self
                    .source_text
                    .get(node.name_span.start as usize..node.name_span.end as usize)
                    .unwrap_or("method");
                self.errors.push(BindingError::MissingReturn {
                    method_name: method_name.to_string(),
                    expected_type: return_type.to_string(),
                    span: node.span.to_source_span(),
                });
            }
        }

        self.tracked_locals = saved_tracked_locals;
        self.initialized_locals = saved_initialized_locals;
        self.symbol_table.exit_scope();
        self.current_scope_span = previous_scope_span;
        self.current_method_return_type = previous_return;
        self.is_static_method = previous_static;
        self.current_method_generic_names = previous_method_generic_names;
    }

    fn visit_constructor_declaration(&mut self, node: &ConstructorDeclaration) {
        self.symbol_table.enter_scope();
        let previous_scope_span = self.current_scope_span.replace(node.body.span);
        let saved_tracked_locals = std::mem::take(&mut self.tracked_locals);
        let saved_initialized_locals = std::mem::take(&mut self.initialized_locals);
        for (slot_index, parameter) in node.parameters.iter().enumerate() {
            let param_name = if parameter.name_span.end as usize <= self.source_text.len() {
                &self.source_text
                    [parameter.name_span.start as usize..parameter.name_span.end as usize]
            } else {
                "arg"
            };
            let param_type = if parameter.is_variadic {
                Type::Primitive(PrimitiveKind::TuplePrimitive)
            } else {
                let resolved_param = self.resolve_type(&parameter.param_type);
                self.ensure_type_monomorphized(&resolved_param);
                resolved_param
            };
            self.node_types
                .insert(parameter.name_span, param_type.clone());
            if param_type == Type::Primitive(PrimitiveKind::Void) {
                self.errors.push(BindingError::VoidTypeNotAllowedHere {
                    span: parameter.span.to_source_span(),
                });
            }
            if let Some(unresolved_name) = param_type.first_unresolved_name()
                && !self.current_class_generic_names.contains(unresolved_name)
            {
                self.errors.push(BindingError::UnknownTypeInDeclaration {
                    type_name: unresolved_name.to_string(),
                    span: parameter.param_type.span().to_source_span(),
                });
            }
            let param_symbol = SymbolEntry {
                id: SymbolId(0),
                name: param_name.to_string(),
                fully_qualified_name: String::new(),
                source_id: self.source_id,
                span: parameter.span,
                modifiers: Vec::new(),
                symbol_type: param_type.clone(),
                parent_symbol: None,
                members: Vec::new(),
                is_static: false,
                is_const: false,
                slot_index: Some(slot_index as u32),
                parameter_names: Vec::new(),
            };
            if let Some(innermost_scope) = self.symbol_table.scope_stack.last()
                && innermost_scope.contains_key(param_name)
            {
                self.errors.push(BindingError::DuplicateSymbol {
                    symbol_name: format!(
                        "Parameter '{param_name}' is already defined in this parameter list"
                    ),
                    span: parameter.name_span.to_source_span(),
                });
            }
            let param_id = self.symbol_table.insert_symbol(param_symbol);
            self.symbol_table.declare_local(param_name, param_id);
            self.symbol_table.record_local_symbol(LocalSymbolEntry {
                name: param_name.to_string(),
                symbol_type: param_type.clone(),
                decl_span: parameter.name_span,
                scope_span: node.span,
                source_id: self.source_id,
                is_const: false,
                symbol_id: param_id,
            });
            self.resolved_symbols.insert(parameter.name_span, param_id);
            self.node_types.insert(parameter.name_span, param_type);
        }

        if let Some(super_args) = &node.super_call_args {
            let target_class_id = if node.is_this_delegation {
                self.current_class
            } else {
                self.current_class
                    .and_then(|class_id| self.symbol_table.get_symbol(class_id))
                    .and_then(|class_entry| class_entry.parent_symbol)
            };

            if let Some(base_class_id) = target_class_id {
                let evaluated_super_arg_types: Vec<Type> = super_args
                    .iter()
                    .map(|arg| self.evaluate_expression_type(arg))
                    .collect();

                let mut matching_ctor = false;
                let mut expected_counts = Vec::new();

                if let Some(base_entry) = self.symbol_table.get_symbol(base_class_id) {
                    for &member_id in &base_entry.members {
                        if let Some(member_entry) = self.symbol_table.get_symbol(member_id)
                            && member_entry.name == solix_common::CTOR_SYMBOL
                            && let Type::FunctionPointer {
                                ref parameter_types,
                                ..
                            } = member_entry.symbol_type
                        {
                            expected_counts.push(parameter_types.len());
                            if parameter_types.len() == evaluated_super_arg_types.len() {
                                let types_match = parameter_types
                                    .iter()
                                    .zip(super_args.iter())
                                    .zip(&evaluated_super_arg_types)
                                    .all(|((expected_param, argument_expr), actual_arg)| {
                                        actual_arg.is_assignable_to(expected_param, &|src, tgt| {
                                            self.check_is_subtype(src, tgt)
                                        }) || actual_arg == expected_param
                                            || is_literal_compatible_with_type(
                                                argument_expr,
                                                expected_param,
                                            )
                                            || (matches!(actual_arg, Type::Null)
                                                && matches!(
                                                    expected_param,
                                                    Type::Unresolved(_)
                                                        | Type::GenericParameter { .. }
                                                ))
                                    });
                                if types_match {
                                    self.resolved_symbols.insert(node.span, member_id);
                                    for (expected_param, argument_expr) in
                                        parameter_types.iter().zip(super_args.iter())
                                    {
                                        if is_literal_compatible_with_type(
                                            argument_expr,
                                            expected_param,
                                        ) {
                                            coerce_literal_node_type(
                                                self.node_types,
                                                argument_expr,
                                                expected_param,
                                            );
                                        }
                                    }
                                    matching_ctor = true;
                                    break;
                                }
                            }
                        }
                    }
                }

                if !matching_ctor
                    && !(expected_counts.is_empty() && evaluated_super_arg_types.is_empty())
                {
                    let expected_count = expected_counts.first().copied().unwrap_or(0);
                    self.errors
                        .push(BindingError::SuperConstructorArgumentMismatch {
                            expected: expected_count,
                            found: evaluated_super_arg_types.len(),
                            span: node.span.to_source_span(),
                        });
                }
            } else {
                self.errors.push(BindingError::InvalidSuperCall {
                    span: node.span.to_source_span(),
                });
            }
        } else if let Some(base_class_id) = self
            .current_class
            .and_then(|class_id| self.symbol_table.get_symbol(class_id))
            .and_then(|class_entry| class_entry.parent_symbol)
            && let Some(base_entry) = self.symbol_table.get_symbol(base_class_id)
        {
            let mut expected_counts = Vec::new();
            for &member_id in &base_entry.members {
                if let Some(member_entry) = self.symbol_table.get_symbol(member_id)
                    && member_entry.name == solix_common::CTOR_SYMBOL
                    && let Type::FunctionPointer {
                        ref parameter_types,
                        ..
                    } = member_entry.symbol_type
                {
                    expected_counts.push(parameter_types.len());
                }
            }
            if !expected_counts.is_empty() && !expected_counts.contains(&0) {
                self.errors
                    .push(BindingError::SuperConstructorArgumentMismatch {
                        expected: expected_counts[0],
                        found: 0,
                        span: node.span.to_source_span(),
                    });
            }
        }

        for statement in &node.body.statements {
            self.visit_statement(statement);
        }
        self.tracked_locals = saved_tracked_locals;
        self.initialized_locals = saved_initialized_locals;
        self.symbol_table.exit_scope();
        self.current_scope_span = previous_scope_span;
    }

    fn visit_destructor_declaration(&mut self, node: &DestructorDeclaration) {
        let previous_return = self.current_method_return_type.take();
        self.current_method_return_type = Some(Type::Primitive(PrimitiveKind::Void));
        let previous_static = self.is_static_method;
        self.is_static_method = false;
        let previous_destructor = self.is_inside_destructor;
        self.is_inside_destructor = true;

        self.symbol_table.enter_scope();
        let previous_scope_span = self.current_scope_span.replace(node.body.span);
        let saved_tracked_locals = std::mem::take(&mut self.tracked_locals);
        let saved_initialized_locals = std::mem::take(&mut self.initialized_locals);
        for statement in &node.body.statements {
            self.visit_statement(statement);
        }
        self.tracked_locals = saved_tracked_locals;
        self.initialized_locals = saved_initialized_locals;
        self.current_scope_span = previous_scope_span;
        self.symbol_table.exit_scope();

        self.is_inside_destructor = previous_destructor;
        self.current_method_return_type = previous_return;
        self.is_static_method = previous_static;
    }

    fn visit_operator_declaration(&mut self, node: &OperatorDeclaration) {
        let return_type = self.resolve_type(&node.return_type);
        self.ensure_type_monomorphized(&return_type);
        self.node_types
            .insert(node.return_type.span(), return_type.clone());

        let previous_return = self.current_method_return_type.take();
        self.current_method_return_type = Some(return_type.clone());
        let previous_static = self.is_static_method;
        self.is_static_method = node.modifiers.contains(&Modifier::Static);
        let previous_scope_span = self.current_scope_span.replace(node.body.span);

        self.symbol_table.enter_scope();
        let saved_tracked_locals = std::mem::take(&mut self.tracked_locals);
        let saved_initialized_locals = std::mem::take(&mut self.initialized_locals);

        for (slot_index, parameter) in node.parameters.iter().enumerate() {
            let param_name = if parameter.name_span.end as usize <= self.source_text.len() {
                &self.source_text
                    [parameter.name_span.start as usize..parameter.name_span.end as usize]
            } else {
                "param"
            };

            let param_type = if parameter.is_variadic {
                Type::Primitive(PrimitiveKind::TuplePrimitive)
            } else {
                let resolved_param = self.resolve_type(&parameter.param_type);
                self.ensure_type_monomorphized(&resolved_param);
                resolved_param
            };
            self.node_types
                .insert(parameter.name_span, param_type.clone());

            let param_symbol = SymbolEntry {
                id: SymbolId(0),
                name: param_name.to_string(),
                fully_qualified_name: String::new(),
                source_id: self.source_id,
                span: parameter.span,
                modifiers: Vec::new(),
                symbol_type: param_type.clone(),
                parent_symbol: self.current_class,
                members: Vec::new(),
                is_static: false,
                is_const: false,
                slot_index: Some(slot_index as u32),
                parameter_names: Vec::new(),
            };
            if let Some(innermost_scope) = self.symbol_table.scope_stack.last()
                && innermost_scope.contains_key(param_name)
            {
                self.errors.push(BindingError::DuplicateSymbol {
                    symbol_name: format!(
                        "Parameter '{param_name}' is already defined in this parameter list"
                    ),
                    span: parameter.name_span.to_source_span(),
                });
            }
            let param_id = self.symbol_table.insert_symbol(param_symbol);
            self.symbol_table.declare_local(param_name, param_id);
            self.symbol_table.record_local_symbol(LocalSymbolEntry {
                name: param_name.to_string(),
                symbol_type: param_type.clone(),
                decl_span: parameter.name_span,
                scope_span: node.span,
                source_id: self.source_id,
                is_const: false,
                symbol_id: param_id,
            });
            self.resolved_symbols.insert(parameter.name_span, param_id);
            self.node_types.insert(parameter.name_span, param_type);
        }

        for statement in &node.body.statements {
            self.visit_statement(statement);
        }

        self.tracked_locals = saved_tracked_locals;
        self.initialized_locals = saved_initialized_locals;
        self.current_scope_span = previous_scope_span;
        self.symbol_table.exit_scope();
        self.current_method_return_type = previous_return;
        self.is_static_method = previous_static;
    }

    fn visit_block_statement(&mut self, node: &BlockStatement) {
        self.symbol_table.enter_scope();
        let previous_scope_span = self.current_scope_span.replace(node.span);
        for statement in &node.statements {
            self.visit_statement(statement);
        }
        self.current_scope_span = previous_scope_span;
        self.symbol_table.exit_scope();
    }

    fn visit_variable_declaration(&mut self, node: &VariableDeclarationStatement) {
        let var_name = self
            .source_text
            .get(node.name_span.start as usize..node.name_span.end as usize)
            .unwrap_or("var");

        let mut declared_type = self.resolve_type(&node.var_type);

        let mut pre_evaluated_initializer_type: Option<Type> = None;
        if let Type::Class {
            ref symbol_name,
            ref type_arguments,
        } = declared_type.clone()
            && type_arguments.is_empty()
        {
            let simple_sym = symbol_name
                .rsplit_once("::")
                .map_or(symbol_name.as_str(), |(_, leaf)| leaf);
            let expected_arity = self
                .blueprint_registry
                .blueprints
                .get(symbol_name)
                .or_else(|| self.blueprint_registry.simple_blueprints.get(simple_sym))
                .map(|blueprint| blueprint.parameter_names.len())
                .or_else(|| {
                    self.symbol_table
                        .resolve_symbol(self.source_id, symbol_name)
                        .and_then(|id| self.symbol_table.get_symbol(id))
                        .map(|entry| entry.parameter_names.len())
                })
                .unwrap_or(0);
            if expected_arity > 0 {
                let mut deduced = None;
                if let Some(initializer) = &node.initializer
                    && !matches!(initializer, Expression::Lambda { .. })
                {
                    let init_type = self.evaluate_expression_with_expected(initializer, None);
                    if let Type::Class {
                        symbol_name: ref init_name,
                        type_arguments: ref init_args,
                    } = init_type
                        && !init_args.is_empty()
                        && (init_name == symbol_name
                            || init_name
                                .rsplit_once("::")
                                .map_or(init_name.as_str(), |(_, leaf)| leaf)
                                == simple_sym
                            || self.check_is_subtype(init_name, symbol_name))
                    {
                        deduced = Some(init_type.clone());
                    }
                    pre_evaluated_initializer_type = Some(init_type);
                }
                if let Some(deduced_type) = deduced {
                    declared_type = deduced_type;
                } else {
                    self.errors.push(BindingError::GenericArityMismatch {
                        template_name: symbol_name.clone(),
                        expected: expected_arity,
                        found: 0,
                        span: node.var_type.span().to_source_span(),
                    });
                    declared_type = Type::Error;
                }
            }
        }

        if let Type::Class {
            ref symbol_name, ..
        } = declared_type
            && let Some(class_id) = self
                .symbol_table
                .resolve_symbol(self.source_id, symbol_name)
        {
            self.resolved_symbols.insert(node.var_type.span(), class_id);
        }

        if let TypeAnnotation::Named { path, .. } = &node.var_type {
            let segments: Vec<&str> = path
                .iter()
                .map(|span| {
                    let start = span.start as usize;
                    let end = span.end as usize;
                    self.source_text.get(start..end).unwrap_or("")
                })
                .collect();
            let name = segments.join(".");
            let wildcard_matches = self
                .symbol_table
                .find_wildcard_matches(self.source_id, &name);
            if wildcard_matches.len() > 1 {
                self.errors.push(BindingError::AmbiguousImport {
                    symbol_name: name,
                    candidates: wildcard_matches,
                    span: node.var_type.span().to_source_span(),
                });
                declared_type = Type::Error;
            }
        }

        if let Some(unresolved_name) = declared_type.first_unresolved_name()
            && !self.current_class_generic_names.contains(unresolved_name)
            && !self.current_method_generic_names.contains(unresolved_name)
        {
            self.errors.push(BindingError::undefined_symbol(
                unresolved_name,
                node.var_type.span(),
            ));
            declared_type = Type::Error;
        }

        if declared_type == Type::Primitive(PrimitiveKind::Void) {
            self.errors.push(BindingError::VoidTypeNotAllowedHere {
                span: node.var_type.span().to_source_span(),
            });
            return;
        }

        if let Some(innermost_scope) = self.symbol_table.scope_stack.last()
            && innermost_scope.contains_key(var_name)
        {
            self.errors.push(BindingError::DuplicateSymbol {
                symbol_name: format!("Variable '{var_name}' is already defined in this scope"),
                span: node.name_span.to_source_span(),
            });
            return;
        }

        self.ensure_type_monomorphized(&declared_type);

        if node.is_const {
            if let Some(initializer) = &node.initializer {
                if !is_constant_expression_with_context(
                    initializer,
                    self.source_text,
                    self.symbol_table,
                    self.resolved_symbols,
                    self.source_id,
                ) {
                    let expression_text = self
                        .source_text
                        .get(initializer.span().start as usize..initializer.span().end as usize)
                        .unwrap_or("expression")
                        .to_string();
                    self.errors
                        .push(BindingError::InvalidExpressionInConstantContext {
                            reason: expression_text,
                            span: initializer.span().to_source_span(),
                        });
                }
            } else {
                self.errors
                    .push(BindingError::InvalidExpressionInConstantContext {
                        reason: var_name.to_string(),
                        span: node.name_span.to_source_span(),
                    });
            }
        }
        if let Some(initializer) = &node.initializer {
            let initializer_type = if let Some(already_evaluated) = pre_evaluated_initializer_type {
                already_evaluated
            } else {
                match initializer {
                    Expression::Lambda {
                        captures,
                        parameters,
                        body,
                        ..
                    } => {
                        self.validate_lambda_captures(captures);
                        let lambda_type = self.evaluate_lambda_with_expected(
                            parameters,
                            body,
                            Some(&declared_type),
                        );
                        self.node_types
                            .insert(initializer.span(), lambda_type.clone());
                        lambda_type
                    }
                    _ => self.evaluate_expression_with_expected(initializer, Some(&declared_type)),
                }
            };

            let is_compatible = initializer_type
                .is_assignable_to(&declared_type, &|src, tgt| self.check_is_subtype(src, tgt))
                || is_literal_compatible_with_type(initializer, &declared_type);

            if is_compatible {
                self.coerce_literal_node_type(initializer, &declared_type);
            } else if declared_type != Type::Error && initializer_type != Type::Error {
                self.errors.push(BindingError::TypeMismatch {
                    expected: declared_type.to_string(),
                    found: initializer_type.to_string(),
                    span: initializer.span().to_source_span(),
                });
            }
        }

        let is_const = node.is_const;
        let var_symbol = SymbolEntry {
            id: SymbolId(0),
            name: var_name.to_string(),
            fully_qualified_name: String::new(),
            source_id: self.source_id,
            span: node.span,
            modifiers: if is_const {
                vec![Modifier::Const]
            } else {
                Vec::new()
            },
            symbol_type: declared_type.clone(),
            parent_symbol: None,
            members: Vec::new(),
            is_static: false,
            is_const,
            slot_index: None,
            parameter_names: Vec::new(),
        };
        let var_id = self.symbol_table.insert_symbol(var_symbol);
        self.symbol_table.declare_local(var_name, var_id);
        let local_scope_span = Span::new(
            self.source_id,
            node.name_span.start,
            self.current_scope_span
                .map_or(node.span.end, |enclosing| enclosing.end.max(node.span.end)),
        );
        self.symbol_table.record_local_symbol(LocalSymbolEntry {
            name: var_name.to_string(),
            symbol_type: declared_type.clone(),
            decl_span: node.name_span,
            scope_span: local_scope_span,
            source_id: self.source_id,
            is_const,
            symbol_id: var_id,
        });
        self.resolved_symbols.insert(node.name_span, var_id);
        self.tracked_locals.insert(var_id);
        if node.initializer.is_some() {
            self.initialized_locals.insert(var_id);
        }
        self.node_types
            .insert(node.name_span, declared_type.clone());
        self.node_types.insert(node.span, declared_type);
    }

    fn visit_return_statement(&mut self, node: &ReturnStatement) {
        if self.is_inside_destructor {
            if node.value.is_some() {
                self.errors.push(BindingError::ReturnOutsideFunction {
                    span: node.span.to_source_span(),
                });
            }
            return;
        }

        if !self.lambda_stack.is_empty() {
            let lambda_index = self.lambda_stack.len() - 1;
            let expected_return_opt = self.lambda_stack[lambda_index].expected_return.clone();
            let returned_type = if let Some(expr) = &node.value {
                self.evaluate_expression_with_expected(expr, expected_return_opt.as_ref())
            } else {
                Type::Primitive(PrimitiveKind::Void)
            };

            if let Some(expected_return) = &expected_return_opt {
                let is_compatible = returned_type
                    .is_assignable_to(expected_return, &|src, tgt| self.check_is_subtype(src, tgt))
                    || node
                        .value
                        .as_ref()
                        .is_some_and(|expr| is_literal_compatible_with_type(expr, expected_return));

                if is_compatible {
                    if let Some(expr) = &node.value {
                        coerce_literal_node_type(self.node_types, expr, expected_return);
                    }
                } else if *expected_return != Type::Error && returned_type != Type::Error {
                    self.errors.push(BindingError::ReturnTypeMismatch {
                        expected: expected_return.to_string(),
                        found: returned_type.to_string(),
                        span: node.span.to_source_span(),
                    });
                }
            }

            if let Some(active_lambda) = self.lambda_stack.last_mut() {
                active_lambda.return_types.push(returned_type);
            }
            return;
        }

        let expected_return_opt = self.current_method_return_type.clone();

        let returned_type = if let Some(expr) = &node.value {
            self.evaluate_expression_with_expected(expr, expected_return_opt.as_ref())
        } else {
            Type::Primitive(PrimitiveKind::Void)
        };

        if let Some(expected_return) = &expected_return_opt {
            let is_compatible = returned_type
                .is_assignable_to(expected_return, &|src, tgt| self.check_is_subtype(src, tgt))
                || node
                    .value
                    .as_ref()
                    .is_some_and(|expr| is_literal_compatible_with_type(expr, expected_return));

            if is_compatible {
                if let Some(expr) = &node.value {
                    coerce_literal_node_type(self.node_types, expr, expected_return);
                }
            } else if *expected_return != Type::Error && returned_type != Type::Error {
                self.errors.push(BindingError::ReturnTypeMismatch {
                    expected: expected_return.to_string(),
                    found: returned_type.to_string(),
                    span: node.span.to_source_span(),
                });
            }
        } else {
            self.errors.push(BindingError::ReturnOutsideFunction {
                span: node.span.to_source_span(),
            });
        }
    }

    fn visit_if_statement(&mut self, node: &IfStatement) {
        let cond_type = self.evaluate_expression_type(&node.condition);
        if cond_type != Type::Primitive(PrimitiveKind::Bool) {
            self.errors.push(BindingError::TypeMismatch {
                expected: "bool".to_string(),
                found: cond_type.to_string(),
                span: node.condition.span().to_source_span(),
            });
        }
        let before_if = self.initialized_locals.clone();
        self.visit_statement(&node.then_branch);
        let after_then = self.initialized_locals.clone();
        let then_terminates = statement_definitely_returns(&node.then_branch);

        if let Some(else_branch) = &node.else_branch {
            self.initialized_locals = before_if;
            self.visit_statement(else_branch);
            let else_terminates = statement_definitely_returns(else_branch);
            if !then_terminates && !else_terminates {
                self.initialized_locals
                    .retain(|sym_id| after_then.contains(sym_id));
            } else if !then_terminates && else_terminates {
                self.initialized_locals = after_then;
            }
        } else {
            self.initialized_locals = before_if;
        }
    }

    fn visit_while_statement(&mut self, node: &WhileStatement) {
        let cond_type = self.evaluate_expression_type(&node.condition);
        if cond_type != Type::Primitive(PrimitiveKind::Bool) {
            self.errors.push(BindingError::TypeMismatch {
                expected: "bool".to_string(),
                found: cond_type.to_string(),
                span: node.condition.span().to_source_span(),
            });
        }
        let before_loop = self.initialized_locals.clone();
        self.loop_depth += 1;
        self.visit_statement(&node.body);
        self.loop_depth -= 1;
        self.initialized_locals = before_loop;
    }

    fn visit_do_while_statement(&mut self, node: &DoWhileStatement) {
        let before_loop = self.initialized_locals.clone();
        self.loop_depth += 1;
        self.visit_statement(&node.body);
        self.loop_depth -= 1;
        let cond_type = self.evaluate_expression_type(&node.condition);
        if cond_type != Type::Primitive(PrimitiveKind::Bool) {
            self.errors.push(BindingError::TypeMismatch {
                expected: "bool".to_string(),
                found: cond_type.to_string(),
                span: node.condition.span().to_source_span(),
            });
        }
        if statement_definitely_returns(&node.body) || statement_may_break(&node.body) {
            self.initialized_locals = before_loop;
        }
    }

    fn visit_for_statement(&mut self, node: &ForStatement) {
        self.symbol_table.enter_scope();
        let previous_scope_span = self.current_scope_span.replace(node.span);
        if let Some(init) = &node.initializer {
            self.visit_statement(init);
        }
        let before_loop = self.initialized_locals.clone();
        if let Some(cond) = &node.condition {
            let cond_type = self.evaluate_expression_type(cond);
            if cond_type != Type::Primitive(PrimitiveKind::Bool) {
                self.errors.push(BindingError::TypeMismatch {
                    expected: "bool".to_string(),
                    found: cond_type.to_string(),
                    span: cond.span().to_source_span(),
                });
            }
        }
        self.loop_depth += 1;
        self.visit_statement(&node.body);
        self.loop_depth -= 1;
        if let Some(update) = &node.update {
            self.evaluate_expression_type(update);
        }
        self.initialized_locals = before_loop;
        self.current_scope_span = previous_scope_span;
        self.symbol_table.exit_scope();
    }

    fn visit_switch_statement(&mut self, node: &SwitchStatement) {
        let discriminant_type = self.evaluate_expression_type(&node.discriminant);
        self.switch_depth += 1;
        let before_switch = self.initialized_locals.clone();
        let mut switch_exit_intersection: Option<std::collections::HashSet<SymbolId>> = None;
        let mut seen_cases = std::collections::HashSet::new();

        for case_clause in &node.cases {
            let case_source_span = case_clause.case_value.span().to_source_span();
            let case_span = case_clause.case_value.span();

            // 1. Check for duplicate case constant representation (evaluate integer constants first)
            let case_display = self
                .source_text
                .get(case_span.start as usize..case_span.end as usize)
                .map(|slice| slice.trim().to_string())
                .unwrap_or_else(|| match &case_clause.case_value {
                    Expression::Literal { value, .. } => value.to_string(),
                    _ => String::new(),
                });
            let case_key = evaluate_switch_case_key(
                &case_clause.case_value,
                self.source_text,
                self.resolved_symbols,
                self.symbol_table,
            )
            .unwrap_or_else(|| case_display.clone());

            if !case_key.is_empty() && !seen_cases.insert(case_key) {
                self.errors.push(BindingError::DuplicateSwitchCaseConstant {
                    case_value: case_display,
                    span: case_source_span,
                });
            }

            // 2. Pattern and Type Checking
            match &case_clause.case_value {
                Expression::Instanceof { target_type, .. } => {
                    let resolved_target = resolve_type_annotation(
                        self.source_id,
                        self.source_text,
                        target_type,
                        self.symbol_table,
                    );
                    let is_valid_pattern = matches!(
                        resolved_target,
                        Type::Class { .. } | Type::Interface { .. } | Type::Tuple(..)
                    );
                    if !is_valid_pattern {
                        let found_description = resolved_target.to_string();
                        self.errors.push(BindingError::InvalidSwitchPatternTarget {
                            found: found_description,
                            span: target_type.span().to_source_span(),
                        });
                    }
                }
                Expression::TupleCreation { elements, .. } => {
                    if let Type::Tuple(ref disc_elements) = discriminant_type {
                        let case_arity = elements.len();
                        let disc_arity = disc_elements.len();
                        if case_arity != disc_arity {
                            self.errors.push(BindingError::TupleArityMismatchInCase {
                                case_arity,
                                disc_arity,
                                span: case_source_span,
                            });
                        } else {
                            for (element_index, element_expr) in elements.iter().enumerate() {
                                let element_type = self.evaluate_expression_type(element_expr);
                                let expected_type = &disc_elements[element_index];
                                let is_compatible = element_type
                                    .is_assignable_to(expected_type, &|source, target| {
                                        self.check_is_subtype(source, target)
                                    })
                                    || expected_type
                                        .is_assignable_to(&element_type, &|source, target| {
                                            self.check_is_subtype(source, target)
                                        })
                                    || (element_type.is_integer() && expected_type.is_integer());

                                if !is_compatible {
                                    self.errors.push(BindingError::IncompatibleSwitchCaseType {
                                        case_type: element_type.to_string(),
                                        discriminant_type: expected_type.to_string(),
                                        span: element_expr.span().to_source_span(),
                                    });
                                }
                            }
                        }
                    } else {
                        self.errors.push(BindingError::IncompatibleSwitchCaseType {
                            case_type: format!("tuple<{}>", elements.len()),
                            discriminant_type: discriminant_type.to_string(),
                            span: case_source_span,
                        });
                    }
                }
                Expression::Literal {
                    value: LiteralValue::Null,
                    ..
                } => {
                    if !discriminant_type.is_reference_type()
                        && !matches!(
                            discriminant_type,
                            Type::Class { .. }
                                | Type::Interface { .. }
                                | Type::Tuple(_)
                                | Type::Array { .. }
                        )
                    {
                        self.errors.push(BindingError::IncompatibleSwitchCaseType {
                            case_type: "null".to_string(),
                            discriminant_type: discriminant_type.to_string(),
                            span: case_source_span,
                        });
                    }
                }
                _ => {
                    if (discriminant_type.is_integer()
                        || discriminant_type.is_floating_point()
                        || discriminant_type == Type::Primitive(PrimitiveKind::Bool))
                        && matches!(&case_clause.case_value, Expression::Identifier { .. })
                    {
                        self.errors.push(BindingError::NonConstantCaseValue {
                            span: case_source_span,
                        });
                    }

                    let case_type = self.evaluate_expression_type(&case_clause.case_value);
                    if let Type::Class {
                        ref symbol_name, ..
                    } = discriminant_type
                    {
                        let is_string = symbol_name == "std::string"
                            || symbol_name == "std.string"
                            || symbol_name == "string";
                        if !is_string && !self.class_implements_equality_operator(symbol_name) {
                            self.errors
                                .push(BindingError::SwitchClassMissingEqualityOperator {
                                    class_name: symbol_name.clone(),
                                    span: case_source_span,
                                });
                        }
                    }

                    let are_both_integers =
                        case_type.is_integer() && discriminant_type.is_integer();
                    let are_both_floats =
                        case_type.is_floating_point() && discriminant_type.is_floating_point();
                    let is_assignable =
                        case_type.is_assignable_to(&discriminant_type, &|source, target| {
                            self.check_is_subtype(source, target)
                        }) || discriminant_type.is_assignable_to(&case_type, &|source, target| {
                            self.check_is_subtype(source, target)
                        });

                    if !are_both_integers
                        && !are_both_floats
                        && !is_assignable
                        && case_type != Type::Error
                        && discriminant_type != Type::Error
                    {
                        self.errors.push(BindingError::IncompatibleSwitchCaseType {
                            case_type: case_type.to_string(),
                            discriminant_type: discriminant_type.to_string(),
                            span: case_source_span,
                        });
                    }
                }
            }

            if !case_clause.statements.is_empty() {
                self.initialized_locals = before_switch.clone();
                for statement in &case_clause.statements {
                    self.visit_statement(statement);
                }
                if !case_clause
                    .statements
                    .iter()
                    .any(statement_definitely_returns)
                {
                    let branch_state = &self.initialized_locals;
                    match &mut switch_exit_intersection {
                        Some(acc) => acc.retain(|sym_id| branch_state.contains(sym_id)),
                        None => switch_exit_intersection = Some(branch_state.clone()),
                    }
                }
            }
        }

        let mut switch_is_exhaustive = node.default_case.is_some();
        let trailing_empty_without_default = node.default_case.is_none()
            && node
                .cases
                .last()
                .is_some_and(|clause| clause.statements.is_empty());
        if let Some(default_statements) = &node.default_case {
            self.initialized_locals = before_switch.clone();
            for statement in default_statements {
                self.visit_statement(statement);
            }
            if !default_statements.iter().any(statement_definitely_returns) {
                let branch_state = &self.initialized_locals;
                match &mut switch_exit_intersection {
                    Some(acc) => acc.retain(|sym_id| branch_state.contains(sym_id)),
                    None => switch_exit_intersection = Some(branch_state.clone()),
                }
            }
        } else if let Type::Enum { ref symbol_name } = discriminant_type {
            let variant_symbols: std::collections::HashSet<SymbolId> = self
                .symbol_table
                .resolve_symbol(self.source_id, symbol_name)
                .and_then(|symbol_id| self.symbol_table.get_symbol(symbol_id))
                .map(|entry| entry.members.iter().copied().collect())
                .unwrap_or_default();
            let mut covered_variant_symbols = std::collections::HashSet::new();
            for case_clause in &node.cases {
                let resolved_member_id = match &case_clause.case_value {
                    Expression::MemberAccess { member_span, .. } => {
                        self.resolved_symbols.get(member_span).copied()
                    }
                    Expression::Identifier { span, .. } => self.resolved_symbols.get(span).copied(),
                    _ => None,
                };
                if let Some(symbol_id) = resolved_member_id
                    && variant_symbols.contains(&symbol_id)
                {
                    covered_variant_symbols.insert(symbol_id);
                }
            }
            if covered_variant_symbols.len() < variant_symbols.len() || variant_symbols.is_empty() {
                self.errors.push(BindingError::InexhaustiveEnumSwitch {
                    enum_name: symbol_name.clone(),
                    span: node.span.to_source_span(),
                });
            } else {
                switch_is_exhaustive = true;
            }
        }
        self.initialized_locals = if switch_is_exhaustive && !trailing_empty_without_default {
            switch_exit_intersection.unwrap_or(before_switch)
        } else {
            before_switch
        };
        self.switch_depth -= 1;
    }

    fn visit_case_clause(&mut self, node: &CaseClause) {
        self.evaluate_expression_type(&node.case_value);
        for statement in &node.statements {
            self.visit_statement(statement);
        }
    }

    fn visit_try_statement(&mut self, node: &TryStatement) {
        let before_try = self.initialized_locals.clone();
        self.visit_block_statement(&node.try_block);
        let try_terminates = block_definitely_returns(&node.try_block);
        let mut merged_try_catch = if try_terminates {
            None
        } else {
            Some(self.initialized_locals.clone())
        };

        let mut caught_symbols: Vec<SymbolId> = Vec::new();
        for catch_clause in &node.catch_clauses {
            let catch_type = resolve_type_annotation(
                self.source_id,
                self.source_text,
                &catch_clause.exception_type,
                self.symbol_table,
            );

            let catch_symbol_id = match &catch_type {
                Type::Class { symbol_name, .. } => self
                    .symbol_table
                    .resolve_symbol(self.source_id, symbol_name),
                _ => None,
            };

            if catch_symbol_id.is_none() || !matches!(catch_type, Type::Class { .. }) {
                self.errors.push(BindingError::TypeMismatch {
                    expected: "catch clause exception class type".to_string(),
                    found: catch_type.to_string(),
                    span: catch_clause.exception_type.span().to_source_span(),
                });
            } else if let Some(resolved_symbol_identifier) = catch_symbol_id {
                let is_exception_subclass = if let Some(root_exception_identifier) = self
                    .symbol_table
                    .resolve_symbol(self.source_id, "Exception")
                    .or_else(|| {
                        self.symbol_table
                            .resolve_symbol(self.source_id, "solix.core.Exception")
                    }) {
                    self.is_subclass_or_same(resolved_symbol_identifier, root_exception_identifier)
                } else if let Some(symbol_entry) =
                    self.symbol_table.get_symbol(resolved_symbol_identifier)
                {
                    symbol_entry.name.ends_with("Exception")
                        || symbol_entry.name.ends_with("Error")
                        || symbol_entry.name.ends_with("Err")
                        || symbol_entry.name.ends_with("Fault")
                } else {
                    false
                };

                if !is_exception_subclass {
                    self.errors.push(BindingError::CatchTypeNotException {
                        catch_type: catch_type.to_string(),
                        span: catch_clause.exception_type.span().to_source_span(),
                    });
                } else if self
                    .symbol_table
                    .get_symbol(resolved_symbol_identifier)
                    .is_some_and(|entry| {
                        entry.fully_qualified_name == "solix::core::ThreadAbortError"
                            || entry.name == "ThreadAbortError"
                    })
                {
                    self.errors.push(BindingError::UncatchableExceptionType {
                        catch_type: catch_type.to_string(),
                        span: catch_clause.exception_type.span().to_source_span(),
                    });
                } else if caught_symbols.contains(&resolved_symbol_identifier) {
                    self.errors.push(BindingError::DuplicateSymbol {
                        symbol_name: format!("duplicate catch clause for type '{catch_type}'"),
                        span: catch_clause.exception_type.span().to_source_span(),
                    });
                } else if caught_symbols.iter().any(|&previous_symbol| {
                    self.is_subclass_or_same(resolved_symbol_identifier, previous_symbol)
                }) {
                    self.errors.push(BindingError::TypeMismatch {
                        expected: "unreachable catch clause: superclass already caught".to_string(),
                        found: catch_type.to_string(),
                        span: catch_clause.exception_type.span().to_source_span(),
                    });
                }
                caught_symbols.push(resolved_symbol_identifier);
            }

            self.initialized_locals = before_try.clone();
            self.visit_catch_clause(catch_clause);
            if !block_definitely_returns(&catch_clause.block) {
                let catch_state = &self.initialized_locals;
                match &mut merged_try_catch {
                    Some(acc) => acc.retain(|sym_id| catch_state.contains(sym_id)),
                    None => merged_try_catch = Some(catch_state.clone()),
                }
            }
        }

        let after_try_catch = merged_try_catch.unwrap_or_else(|| before_try.clone());
        if let Some(finally_block) = &node.finally_block {
            self.initialized_locals = before_try;
            self.visit_block_statement(finally_block);
            self.initialized_locals.extend(after_try_catch);
        } else {
            self.initialized_locals = after_try_catch;
        }
    }

    fn visit_catch_clause(&mut self, node: &CatchClause) {
        let exception_name = self
            .source_text
            .get(node.variable_name.start as usize..node.variable_name.end as usize)
            .unwrap_or("ex");
        let exception_type = resolve_type_annotation(
            self.source_id,
            self.source_text,
            &node.exception_type,
            self.symbol_table,
        );

        self.symbol_table.enter_scope();
        let exception_symbol = SymbolEntry {
            id: SymbolId(0),
            name: exception_name.to_string(),
            fully_qualified_name: exception_name.to_string(),
            source_id: self.source_id,
            span: node.variable_name,
            modifiers: Vec::new(),
            symbol_type: exception_type.clone(),
            parent_symbol: None,
            members: Vec::new(),
            is_static: false,
            is_const: true,
            slot_index: None,
            parameter_names: Vec::new(),
        };
        let exception_id = self.symbol_table.insert_symbol(exception_symbol);
        self.symbol_table
            .declare_local(exception_name, exception_id);
        self.symbol_table.record_local_symbol(LocalSymbolEntry {
            name: exception_name.to_string(),
            symbol_type: exception_type.clone(),
            decl_span: node.variable_name,
            scope_span: node.block.span,
            source_id: self.source_id,
            is_const: true,
            symbol_id: exception_id,
        });
        self.resolved_symbols
            .insert(node.variable_name, exception_id);
        self.node_types.insert(node.variable_name, exception_type);

        for statement in &node.block.statements {
            self.visit_statement(statement);
        }

        self.symbol_table.exit_scope();
    }

    fn visit_break_statement(&mut self, node: &BreakStatement) {
        if self.loop_depth == 0 && self.switch_depth == 0 {
            self.errors.push(BindingError::BreakOrContinueOutsideLoop {
                span: node.span.to_source_span(),
            });
        }
    }

    fn visit_continue_statement(&mut self, node: &ContinueStatement) {
        if self.loop_depth == 0 {
            self.errors.push(BindingError::BreakOrContinueOutsideLoop {
                span: node.span.to_source_span(),
            });
        }
    }

    fn visit_expression_statement(&mut self, node: &ExpressionStatement) {
        let evaluated_type = self.evaluate_expression_type(&node.expression);
        if evaluated_type == Type::Error {
            return;
        }
        if !Self::is_valid_statement_expression(&node.expression) {
            let message = self
                .format_callable_statement_hint(&node.expression, &evaluated_type)
                .unwrap_or_else(|| {
                    "Expression has no side effects and cannot be used as a standalone statement"
                        .to_string()
                });
            self.errors.push(BindingError::InvalidExpressionStatement {
                message,
                span: node.expression.span().to_source_span(),
            });
        }
    }

    fn visit_assert_statement(&mut self, node: &AssertStatement) {
        let condition_type = self.evaluate_expression_type(&node.condition);
        if condition_type != Type::Primitive(PrimitiveKind::Bool) && condition_type != Type::Error {
            self.errors.push(BindingError::TypeMismatch {
                expected: "bool".to_string(),
                found: condition_type.to_string(),
                span: node.condition.span().to_source_span(),
            });
        }
        if let Some(message) = &node.message {
            let message_type = self.evaluate_expression_type(message);
            let is_string = match &message_type {
                Type::Class { symbol_name, .. } => {
                    symbol_name == "std::string"
                        || symbol_name == "std.string"
                        || symbol_name == "string"
                        || symbol_name == "solix.core.String"
                }
                _ => false,
            };
            if !is_string && message_type != Type::Error {
                self.errors.push(BindingError::AssertMessageNotString {
                    found: message_type.to_string(),
                    span: message.span().to_source_span(),
                });
            }
        }
    }

    fn visit_exit_statement(&mut self, node: &ExitStatement) {
        let code_type = self.evaluate_expression_type(&node.code);
        if !code_type.is_signed_integer()
            && !code_type.is_unsigned_integer()
            && code_type != Type::Error
        {
            self.errors.push(BindingError::TypeMismatch {
                expected: "int32".to_string(),
                found: code_type.to_string(),
                span: node.code.span().to_source_span(),
            });
        }
    }

    fn visit_throw_statement(&mut self, node: &ThrowStatement) {
        if matches!(
            &node.expression,
            Expression::Literal {
                value: LiteralValue::Null,
                ..
            }
        ) {
            self.errors.push(BindingError::CannotThrowNull {
                span: node.expression.span().to_source_span(),
            });
            return;
        }

        let expr_type = self.evaluate_expression_type(&node.expression);
        if expr_type == Type::Null {
            self.errors.push(BindingError::CannotThrowNull {
                span: node.expression.span().to_source_span(),
            });
            return;
        }
        if let Expression::Identifier { span } = &node.expression
            && let Some(&sym_id) = self.resolved_symbols.get(span)
            && let Some(sym_entry) = self.symbol_table.get_symbol(sym_id)
            && matches!(sym_entry.symbol_type, Type::Class { .. })
            && sym_entry.parent_symbol.is_none()
            && !self
                .symbol_table
                .scope_stack
                .iter()
                .any(|scope| scope.contains_key(&sym_entry.name))
        {
            self.errors.push(BindingError::TypeMismatch {
                expected: "throw target must be an Exception instance".to_string(),
                found: format!(
                    "Uninstantiated class identifier '{}' in throw",
                    sym_entry.name
                ),
                span: node.expression.span().to_source_span(),
            });
            return;
        }
        if expr_type.is_primitive() {
            self.errors.push(BindingError::TypeMismatch {
                expected: "throw target must be an Exception reference type".to_string(),
                found: format!("primitive {expr_type} in throw"),
                span: node.expression.span().to_source_span(),
            });
            return;
        }
        if let Type::Class { symbol_name, .. } = &expr_type {
            let is_exception_subclass = if let Some(resolved_symbol_identifier) = self
                .symbol_table
                .resolve_symbol(self.source_id, symbol_name)
            {
                if let Some(root_exception_identifier) = self
                    .symbol_table
                    .resolve_symbol(self.source_id, "Exception")
                    .or_else(|| {
                        self.symbol_table
                            .resolve_symbol(self.source_id, "solix.core.Exception")
                    })
                {
                    self.is_subclass_or_same(resolved_symbol_identifier, root_exception_identifier)
                } else if let Some(symbol_entry) =
                    self.symbol_table.get_symbol(resolved_symbol_identifier)
                {
                    symbol_entry.name.ends_with("Exception")
                        || symbol_entry.name.ends_with("Error")
                        || symbol_entry.name.ends_with("Err")
                        || symbol_entry.name.ends_with("Fault")
                } else {
                    false
                }
            } else {
                symbol_name.ends_with("Exception")
                    || symbol_name.ends_with("Error")
                    || symbol_name.ends_with("Err")
                    || symbol_name.ends_with("Fault")
            };

            if !is_exception_subclass {
                self.errors.push(BindingError::ThrowTypeNotException {
                    throw_type: symbol_name.clone(),
                    span: node.expression.span().to_source_span(),
                });
            }
        } else {
            self.errors.push(BindingError::TypeMismatch {
                expected: "throw target must be an Exception class instance".to_string(),
                found: format!("{expr_type} in throw"),
                span: node.expression.span().to_source_span(),
            });
        }
    }
}

/// Coerces a literal or negated literal expression to a compatible target type,
/// recording the updated type in `node_types`.
pub fn coerce_literal_node_type(
    node_types: &mut HashMap<Span, Type>,
    expression: &Expression,
    target_type: &Type,
) -> bool {
    if !is_literal_compatible_with_type(expression, target_type) {
        return false;
    }
    let unwrapped_target = target_type.unwrap_alias();
    match expression {
        Expression::Literal { span, .. } => {
            node_types.insert(*span, unwrapped_target.clone());
            true
        }
        Expression::Unary {
            span,
            operator: TokenKind::OperatorMinus,
            operand,
            ..
        } => {
            node_types.insert(*span, unwrapped_target.clone());
            node_types.insert(operand.span(), unwrapped_target.clone());
            true
        }
        Expression::ArrayLiteral { span, elements } => {
            if let Type::Array {
                element_type,
                depth: 1,
            } = unwrapped_target
            {
                for element in elements {
                    coerce_literal_node_type(node_types, element, element_type);
                }
                node_types.insert(*span, unwrapped_target.clone());
                true
            } else {
                false
            }
        }
        _ => false,
    }
}

fn is_literal_or_negated_literal(expression: &Expression) -> bool {
    match expression {
        Expression::Literal { .. } => true,
        Expression::Unary {
            operator: TokenKind::OperatorMinus,
            operand,
            ..
        } => matches!(**operand, Expression::Literal { .. }),
        _ => false,
    }
}

fn is_literal_compatible_with_type(expression: &Expression, target_type: &Type) -> bool {
    let unwrapped_target = target_type.unwrap_alias();
    match (expression, unwrapped_target) {
        (
            Expression::Literal {
                value: LiteralValue::Int(literal_val),
                ..
            },
            Type::Primitive(primitive_kind),
        ) => match primitive_kind {
            PrimitiveKind::Int8 => *literal_val >= -128 && *literal_val <= 127,
            PrimitiveKind::UInt8 => *literal_val >= 0 && *literal_val <= 255,
            PrimitiveKind::Int16 => *literal_val >= -32768 && *literal_val <= 32767,
            PrimitiveKind::UInt16 => *literal_val >= 0 && *literal_val <= 65535,
            PrimitiveKind::Int32 => {
                *literal_val >= i32::MIN as i64 && *literal_val <= i32::MAX as i64
            }
            PrimitiveKind::UInt32 => *literal_val >= 0 && *literal_val <= u32::MAX as i64,
            PrimitiveKind::Int64 => true,
            PrimitiveKind::UInt64 => *literal_val >= 0,
            PrimitiveKind::Float32 | PrimitiveKind::Float64 => true,
            _ => false,
        },
        (
            Expression::Literal {
                value: LiteralValue::UInt(literal_val),
                ..
            },
            Type::Primitive(primitive_kind),
        ) => match primitive_kind {
            PrimitiveKind::Int8 => *literal_val <= 127,
            PrimitiveKind::UInt8 => *literal_val <= 255,
            PrimitiveKind::Int16 => *literal_val <= 32767,
            PrimitiveKind::UInt16 => *literal_val <= 65535,
            PrimitiveKind::Int32 => *literal_val <= i32::MAX as u64,
            PrimitiveKind::UInt32 => *literal_val <= u32::MAX as u64,
            PrimitiveKind::Int64 => *literal_val <= i64::MAX as u64,
            PrimitiveKind::UInt64 => true,
            PrimitiveKind::Float32 | PrimitiveKind::Float64 => true,
            _ => false,
        },
        (
            Expression::Literal {
                value: LiteralValue::Float(_),
                ..
            },
            Type::Primitive(primitive_kind),
        ) => matches!(
            primitive_kind,
            PrimitiveKind::Float32 | PrimitiveKind::Float64
        ),
        (
            Expression::Literal {
                value: LiteralValue::String(_),
                ..
            },
            Type::Array {
                element_type,
                depth: 1,
            },
        ) if matches!(**element_type, Type::Primitive(PrimitiveKind::Char)) => true,
        (
            Expression::Unary {
                operator: TokenKind::OperatorMinus,
                operand,
                ..
            },
            Type::Primitive(primitive_kind),
        ) => match &**operand {
            Expression::Literal {
                value: LiteralValue::Int(literal_val),
                ..
            } => match primitive_kind {
                PrimitiveKind::Int8 => *literal_val <= 128 && *literal_val >= -127,
                PrimitiveKind::Int16 => *literal_val <= 32768 && *literal_val >= -32767,
                PrimitiveKind::Int32 => *literal_val <= 2147483648 && *literal_val >= -2147483647,
                PrimitiveKind::Int64 => true,
                PrimitiveKind::Float32 | PrimitiveKind::Float64 => true,
                _ => false,
            },
            Expression::Literal {
                value: LiteralValue::UInt(literal_val),
                ..
            } => match primitive_kind {
                PrimitiveKind::Int8 => *literal_val <= 128,
                PrimitiveKind::Int16 => *literal_val <= 32768,
                PrimitiveKind::Int32 => *literal_val <= 2147483648,
                PrimitiveKind::Int64 => *literal_val <= 9223372036854775808,
                PrimitiveKind::Float32 | PrimitiveKind::Float64 => true,
                _ => false,
            },
            Expression::Literal {
                value: LiteralValue::Float(_),
                ..
            } => matches!(
                primitive_kind,
                PrimitiveKind::Float32 | PrimitiveKind::Float64
            ),
            _ => false,
        },
        (
            Expression::Binary {
                left,
                operator:
                    TokenKind::OperatorPlus
                    | TokenKind::OperatorMinus
                    | TokenKind::OperatorMultiply
                    | TokenKind::OperatorDivide
                    | TokenKind::OperatorModulo,
                right,
                ..
            },
            Type::Primitive(PrimitiveKind::Float32 | PrimitiveKind::Float64),
        ) => {
            is_literal_compatible_with_type(left, unwrapped_target)
                && is_literal_compatible_with_type(right, unwrapped_target)
        }
        (
            Expression::ArrayLiteral { elements, .. },
            Type::Array {
                element_type,
                depth: 1,
            },
        ) => elements
            .iter()
            .all(|element_node| is_literal_compatible_with_type(element_node, element_type)),
        _ => false,
    }
}

fn statement_may_break(statement: &Statement) -> bool {
    match statement {
        Statement::Break(_) => true,
        Statement::Block(block) => block.statements.iter().any(statement_may_break),
        Statement::If(if_stmt) => {
            statement_may_break(&if_stmt.then_branch)
                || if_stmt
                    .else_branch
                    .as_deref()
                    .is_some_and(statement_may_break)
        }
        Statement::Try(try_stmt) => {
            try_stmt
                .try_block
                .statements
                .iter()
                .any(statement_may_break)
                || try_stmt
                    .catch_clauses
                    .iter()
                    .any(|clause| clause.block.statements.iter().any(statement_may_break))
                || try_stmt
                    .finally_block
                    .as_ref()
                    .is_some_and(|blk| blk.statements.iter().any(statement_may_break))
        }
        _ => false,
    }
}

fn statements_definitely_return(statements: &[Statement]) -> bool {
    for statement in statements {
        if statement_definitely_returns(statement) {
            return true;
        }
        if statement_may_break(statement) {
            return false;
        }
    }
    false
}

fn block_definitely_returns(body: &BlockStatement) -> bool {
    statements_definitely_return(&body.statements)
}

fn statement_definitely_returns(statement: &Statement) -> bool {
    match statement {
        Statement::Return(_) | Statement::Throw(_) | Statement::Exit(_) => true,
        Statement::Block(block) => block_definitely_returns(block),
        Statement::If(if_stmt) => {
            if let Some(else_branch) = &if_stmt.else_branch {
                statement_definitely_returns(&if_stmt.then_branch)
                    && statement_definitely_returns(else_branch)
            } else {
                false
            }
        }
        Statement::Try(try_stmt) => {
            let try_returns = block_definitely_returns(&try_stmt.try_block);
            let finally_returns = try_stmt
                .finally_block
                .as_ref()
                .map(block_definitely_returns)
                .unwrap_or(false);
            if finally_returns {
                true
            } else if try_stmt.catch_clauses.is_empty() {
                try_returns
            } else {
                try_returns
                    && try_stmt
                        .catch_clauses
                        .iter()
                        .all(|clause| block_definitely_returns(&clause.block))
            }
        }
        Statement::Switch(switch_stmt) => {
            if let Some(default_stmts) = &switch_stmt.default_case {
                let default_returns = statements_definitely_return(default_stmts);
                let mut next_target_returns = default_returns;
                for clause in switch_stmt.cases.iter().rev() {
                    let clause_returns = if clause.statements.is_empty() {
                        next_target_returns
                    } else {
                        statements_definitely_return(&clause.statements)
                    };
                    if !clause_returns {
                        return false;
                    }
                    next_target_returns = clause_returns;
                }
                default_returns
            } else {
                false
            }
        }
        _ => false,
    }
}
