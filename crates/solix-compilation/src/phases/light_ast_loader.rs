//! Direct `PublicApiAst` -> `ProgramAst` loader for zero-lex, zero-parse dependency ingestion.

#![forbid(unsafe_code)]

use crate::phases::lexing::{Span, TokenKind};
use crate::phases::parser::statements::control_flow::BlockStatement;
use crate::phases::parser::statements::declarations::{
    ClassDeclaration, ClassMember, ConstructorDeclaration, Declaration, DestructorDeclaration,
    EnumDeclaration, EnumVariant, FieldDeclaration, GenericParameter, InterfaceDeclaration,
    MethodDeclaration, Modifier, OperatorDeclaration, Parameter,
};
use crate::phases::parser::statements::expressions::{Expression, LiteralValue};
use crate::phases::parser::statements::types::TypeAnnotation;
use crate::phases::parser::statements::{
    AliasStatement, ProgramAst, SpanTransform, remap_block_spans, remap_expression_spans,
};
use rustc_hash::FxHashSet as HashSet;
use solix_common::PrimitiveKind;
use solix_common::bytecode::{
    DeclarationModifier, PublicApiAst, PublicApiItem, PublicBodyAst, PublicClassDecl,
    PublicEnumDecl, PublicFunctionDecl, PublicGenericParam, PublicInterfaceDecl, PublicMethodDecl,
    PublicParam, PublicStaticDecl, PublicTypeAliasDecl, PublicTypeRef,
};

/// Converts a `PublicApiAst` directly into a `ProgramAst` + backing `span_arena` string
/// without generating text headers, lexing, or parsing.
#[must_use]
pub fn build_program_ast_from_public_api(
    public_api: &PublicApiAst,
    package_name: &str,
    source_id: u16,
    needed_seed: Option<HashSet<String>>,
) -> (ProgramAst, String) {
    let selected = select_needed_items(public_api, package_name, needed_seed);
    let mut builder = LightAstBuilder {
        source_id,
        arena: String::new(),
    };

    let mut aliases = Vec::new();
    let mut declarations = Vec::new();

    for (idx, item) in public_api.items.iter().enumerate() {
        if !selected[idx] {
            continue;
        }
        match item {
            PublicApiItem::TypeAlias(alias_decl) => {
                aliases.push(builder.build_alias(alias_decl));
            }
            PublicApiItem::Class(class_decl) => {
                declarations.push(Declaration::Class(builder.build_class(class_decl)));
            }
            PublicApiItem::Interface(iface_decl) => {
                declarations.push(Declaration::Interface(builder.build_interface(iface_decl)));
            }
            PublicApiItem::Enum(enum_decl) => {
                declarations.push(Declaration::Enum(builder.build_enum(enum_decl)));
            }
            PublicApiItem::Function(fn_decl) => {
                declarations.push(Declaration::Method(builder.build_function(fn_decl)));
            }
            PublicApiItem::Static(static_decl) => {
                declarations.push(Declaration::Field(builder.build_static(static_decl)));
            }
            PublicApiItem::GenericTemplate(_) => {}
        }
    }

    let full_span = Span::new(
        source_id,
        0,
        u32::try_from(builder.arena.len()).unwrap_or(0),
    );
    let program = ProgramAst {
        source_id,
        span: full_span,
        package: None,
        imports: Vec::new(),
        aliases,
        declarations,
    };

    (program, builder.arena)
}

fn select_needed_items(
    public_api: &PublicApiAst,
    package_name: &str,
    needed_seed: Option<HashSet<String>>,
) -> Vec<bool> {
    let total = public_api.items.len();
    let mut selected = vec![false; total];
    let Some(mut needed) = needed_seed else {
        selected.fill(true);
        return selected;
    };

    let core_ns_dot = format!("{package_name}.core");
    loop {
        let size_before = needed.len();
        for (idx, item) in public_api.items.iter().enumerate() {
            if selected[idx] {
                continue;
            }
            let (ns_dot, simple_name, qualified_name) = item.identity();
            let ns_colons = ns_dot.replace('.', "::");
            let always_keep = matches!(item, PublicApiItem::TypeAlias(_));
            let is_needed = always_keep
                || needed.contains(simple_name)
                || needed.contains(qualified_name)
                || (!ns_colons.is_empty()
                    && ns_colons != package_name
                    && needed.contains(&ns_colons))
                || ns_dot.starts_with(&core_ns_dot);
            if is_needed {
                selected[idx] = true;
                collect_item_referenced_names(item, &mut needed);
            }
        }
        if needed.len() == size_before {
            break;
        }
    }

    selected
}

fn collect_type_ref_names(type_ref: &PublicTypeRef, out: &mut HashSet<String>) {
    match type_ref {
        PublicTypeRef::Named {
            qualified_name,
            type_args,
        } => {
            out.insert(qualified_name.clone());
            if let Some((_, simple)) = qualified_name.rsplit_once("::") {
                out.insert(simple.to_string());
            }
            for arg in type_args {
                collect_type_ref_names(arg, out);
            }
        }
        PublicTypeRef::Array { element, .. } => collect_type_ref_names(element, out),
        PublicTypeRef::Tuple(elements) => {
            for elem in elements {
                collect_type_ref_names(elem, out);
            }
        }
        PublicTypeRef::FunctionPointer {
            params,
            return_type,
        } => {
            for param in params {
                collect_type_ref_names(param, out);
            }
            collect_type_ref_names(return_type, out);
        }
        PublicTypeRef::Void
        | PublicTypeRef::Primitive(_)
        | PublicTypeRef::GenericParam(_)
        | PublicTypeRef::Inferred => {}
    }
}

fn collect_item_referenced_names(item: &PublicApiItem, out: &mut HashSet<String>) {
    match item {
        PublicApiItem::Class(decl) => {
            for param in &decl.generic_params {
                for bound in &param.bounds {
                    collect_type_ref_names(bound, out);
                }
            }
            if let Some(base) = &decl.base_class {
                collect_type_ref_names(base, out);
            }
            for iface in &decl.interfaces {
                collect_type_ref_names(iface, out);
            }
            for field in &decl.fields {
                collect_type_ref_names(&field.field_type, out);
            }
            for method in &decl.methods {
                for param in &method.params {
                    collect_type_ref_names(&param.param_type, out);
                }
                collect_type_ref_names(&method.return_type, out);
            }
        }
        PublicApiItem::Interface(decl) => {
            for iface in &decl.super_interfaces {
                collect_type_ref_names(iface, out);
            }
            for method in &decl.methods {
                for param in &method.params {
                    collect_type_ref_names(&param.param_type, out);
                }
                collect_type_ref_names(&method.return_type, out);
            }
        }
        PublicApiItem::Function(decl) => {
            for param in &decl.params {
                collect_type_ref_names(&param.param_type, out);
            }
            collect_type_ref_names(&decl.return_type, out);
        }
        PublicApiItem::Static(decl) => {
            collect_type_ref_names(&decl.var_type, out);
        }
        PublicApiItem::TypeAlias(decl) => {
            collect_type_ref_names(&decl.target_type, out);
        }
        PublicApiItem::Enum(_) | PublicApiItem::GenericTemplate(_) => {}
    }
}

struct LightAstBuilder {
    source_id: u16,
    arena: String,
}

impl LightAstBuilder {
    fn push_span(&mut self, text: &str) -> Span {
        let start = u32::try_from(self.arena.len()).unwrap_or(0);
        self.arena.push_str(text);
        let end = u32::try_from(self.arena.len()).unwrap_or(start);
        Span::new(self.source_id, start, end)
    }

    fn push_namespace(&mut self, dot_namespace: &str) -> Vec<Span> {
        if dot_namespace.is_empty() {
            return Vec::new();
        }
        dot_namespace
            .split(['.', ':'])
            .filter(|segment| !segment.is_empty())
            .map(|segment| self.push_span(segment))
            .collect()
    }

    fn convert_modifiers(modifiers: &[DeclarationModifier], is_native: bool) -> Vec<Modifier> {
        let mut out = Vec::with_capacity(modifiers.len() + usize::from(is_native));
        for modifier in modifiers {
            let mapped = match modifier {
                DeclarationModifier::Public => Modifier::Public,
                DeclarationModifier::Protected => Modifier::Protected,
                DeclarationModifier::Private => Modifier::Private,
                DeclarationModifier::Static => Modifier::Static,
                DeclarationModifier::Const => Modifier::Const,
                DeclarationModifier::Virtual => Modifier::Virtual,
                DeclarationModifier::Override => Modifier::Override,
                DeclarationModifier::Abstract => Modifier::Abstract,
                DeclarationModifier::Weak => Modifier::Weak,
                DeclarationModifier::Inline => Modifier::Inline,
                DeclarationModifier::Extern => Modifier::Extern,
                DeclarationModifier::Final => Modifier::Final,
            };
            out.push(mapped);
        }
        if is_native {
            out.push(Modifier::Native);
        }
        out
    }

    fn build_type_annotation(&mut self, type_ref: &PublicTypeRef) -> TypeAnnotation {
        match type_ref {
            PublicTypeRef::Void => TypeAnnotation::Primitive {
                span: self.push_span("void"),
                kind: TokenKind::PrimitiveVoid,
            },
            PublicTypeRef::Primitive(kind) => {
                let token_kind = match kind {
                    PrimitiveKind::Void => TokenKind::PrimitiveVoid,
                    PrimitiveKind::Bool => TokenKind::PrimitiveBool,
                    PrimitiveKind::Char => TokenKind::PrimitiveChar,
                    PrimitiveKind::Int8 => TokenKind::PrimitiveInt8,
                    PrimitiveKind::Int16 => TokenKind::PrimitiveInt16,
                    PrimitiveKind::Int32 => TokenKind::PrimitiveInt32,
                    PrimitiveKind::Int64 => TokenKind::PrimitiveInt64,
                    PrimitiveKind::UInt8 => TokenKind::PrimitiveUint8,
                    PrimitiveKind::UInt16 => TokenKind::PrimitiveUint16,
                    PrimitiveKind::UInt32 => TokenKind::PrimitiveUint32,
                    PrimitiveKind::UInt64 => TokenKind::PrimitiveUint64,
                    PrimitiveKind::Float32 => TokenKind::PrimitiveFloat32,
                    PrimitiveKind::Float64 => TokenKind::PrimitiveFloat64,
                    PrimitiveKind::TuplePrimitive => TokenKind::PrimitiveTuple,
                };
                TypeAnnotation::Primitive {
                    span: self.push_span(kind.keyword_name()),
                    kind: token_kind,
                }
            }
            PublicTypeRef::Named {
                qualified_name,
                type_args,
            } => {
                let path: Vec<Span> = qualified_name
                    .split("::")
                    .filter(|segment| !segment.is_empty())
                    .map(|segment| self.push_span(segment))
                    .collect();
                let base_span = match (path.first(), path.last()) {
                    (Some(first), Some(last)) => Span::new(self.source_id, first.start, last.end),
                    _ => self.push_span(qualified_name),
                };
                let named = TypeAnnotation::Named {
                    span: base_span,
                    path,
                };
                if type_args.is_empty() {
                    named
                } else {
                    let args = type_args
                        .iter()
                        .map(|arg| self.build_type_annotation(arg))
                        .collect();
                    TypeAnnotation::Generic {
                        span: base_span,
                        base: Box::new(named),
                        arguments: args,
                    }
                }
            }
            PublicTypeRef::Array {
                element,
                dimensions,
            } => {
                let inner = self.build_type_annotation(element);
                let span = inner.span();
                TypeAnnotation::Array {
                    span,
                    element_type: Box::new(inner),
                    depth: usize::from((*dimensions).max(1)),
                }
            }
            PublicTypeRef::Tuple(elements) => {
                let elems: Vec<TypeAnnotation> = elements
                    .iter()
                    .map(|elem| self.build_type_annotation(elem))
                    .collect();
                let span = self.push_span("tuple");
                TypeAnnotation::Tuple {
                    span,
                    elements: elems,
                }
            }
            PublicTypeRef::FunctionPointer {
                params,
                return_type,
            } => {
                let ret = self.build_type_annotation(return_type);
                let param_types: Vec<TypeAnnotation> = params
                    .iter()
                    .map(|param| self.build_type_annotation(param))
                    .collect();
                let span = ret.span();
                TypeAnnotation::FunctionPointer {
                    span,
                    return_type: Box::new(ret),
                    parameters: param_types,
                }
            }
            PublicTypeRef::GenericParam(name) => {
                let span = self.push_span(name);
                TypeAnnotation::Named {
                    span,
                    path: vec![span],
                }
            }
            PublicTypeRef::Inferred => {
                let span = self.push_span("var");
                TypeAnnotation::Named {
                    span,
                    path: vec![span],
                }
            }
        }
    }

    fn build_generic_params(&mut self, params: &[PublicGenericParam]) -> Vec<GenericParameter> {
        params
            .iter()
            .map(|param| {
                let name_span = self.push_span(&param.name);
                let bounds = param
                    .bounds
                    .iter()
                    .map(|bound| self.build_type_annotation(bound))
                    .collect();
                GenericParameter {
                    span: name_span,
                    name_span,
                    bounds,
                    is_variadic: param.is_variadic,
                }
            })
            .collect()
    }

    fn build_literal_expression(&mut self, literal_text: &str) -> Option<Expression> {
        let trimmed = literal_text.trim();
        let span = self.push_span(trimmed);
        let value = if trimmed == "null" {
            LiteralValue::Null
        } else if trimmed == "true" {
            LiteralValue::Bool(true)
        } else if trimmed == "false" {
            LiteralValue::Bool(false)
        } else if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
            LiteralValue::String(trimmed[1..trimmed.len() - 1].to_string())
        } else if trimmed.starts_with('\'') && trimmed.ends_with('\'') && trimmed.len() >= 3 {
            let ch = trimmed[1..trimmed.len() - 1].chars().next()?;
            LiteralValue::Char(ch)
        } else if let Ok(int_val) = trimmed.trim_end_matches(['l', 'L']).parse::<i64>() {
            LiteralValue::Int(int_val)
        } else if let Ok(float_val) = trimmed.trim_end_matches(['f', 'F']).parse::<f64>() {
            LiteralValue::Float(float_val)
        } else {
            return None;
        };
        Some(Expression::Literal { span, value })
    }

    fn build_params(&mut self, params: &[PublicParam]) -> Vec<Parameter> {
        params
            .iter()
            .map(|param| {
                let param_type = self.build_type_annotation(&param.param_type);
                let name_span = self.push_span(&param.name);
                let default_value = param
                    .default_value_literal
                    .as_deref()
                    .and_then(|lit| self.build_literal_expression(lit));
                Parameter {
                    span: name_span,
                    name_span,
                    param_type,
                    default_value,
                    is_variadic: param.is_variadic,
                    attributes: Vec::new(),
                }
            })
            .collect()
    }

    fn decode_body_ast(
        &mut self,
        body_ast: &PublicBodyAst,
    ) -> (Option<BlockStatement>, Option<Vec<Expression>>) {
        let arena_offset = u32::try_from(self.arena.len()).unwrap_or(0);
        self.arena.push_str(&body_ast.source_slice);
        let transform = SpanTransform {
            target_source_id: self.source_id,
            sub_offset: body_ast.base_offset,
            add_offset: arena_offset,
        };
        let needs_super_args = !body_ast.serialized_super_args.is_empty();
        let bincode_block = bincode::deserialize::<BlockStatement>(&body_ast.serialized_block)
            .ok()
            .map(|mut parsed_block| {
                remap_block_spans(&mut parsed_block, transform);
                parsed_block
            });
        let bincode_super_args = if needs_super_args {
            bincode::deserialize::<Vec<Expression>>(&body_ast.serialized_super_args)
                .ok()
                .map(|mut parsed_args| {
                    for arg in &mut parsed_args {
                        remap_expression_spans(arg, transform);
                    }
                    parsed_args
                })
        } else {
            None
        };

        if bincode_block.is_some() && (!needs_super_args || bincode_super_args.is_some()) {
            return (bincode_block, bincode_super_args);
        }

        // Backward-compatibility fallback: older `.slxp` archives embed non-self-describing
        // `bincode` AST bytes that fail to decode when AST structs gain `#[serde(default)]` fields.
        // Re-parse the exact preserved `source_slice` so legacy packages keep working verbatim.
        if let Some((reparsed_block, reparsed_super)) = reparse_body_from_source_slice(
            &body_ast.source_slice,
            needs_super_args,
            self.source_id,
            arena_offset,
        ) {
            return (
                bincode_block.or(Some(reparsed_block)),
                if needs_super_args {
                    bincode_super_args.or(reparsed_super)
                } else {
                    None
                },
            );
        }

        tracing::warn!(
            source_id = self.source_id,
            base_offset = body_ast.base_offset,
            "Failed to deserialize PublicBodyAst via both bincode and source_slice fallback"
        );
        (bincode_block, bincode_super_args)
    }

    fn build_alias(&mut self, alias_decl: &PublicTypeAliasDecl) -> AliasStatement {
        let namespace_path = self.push_namespace(&alias_decl.namespace);
        let name_span = self.push_span(&alias_decl.simple_name);
        let generic_params = alias_decl
            .generic_params
            .iter()
            .map(|param| self.push_span(&param.name))
            .collect();
        let target_type = self.build_type_annotation(&alias_decl.target_type);
        AliasStatement {
            span: name_span,
            namespace_path,
            name_span,
            generic_params,
            target_type,
        }
    }

    fn build_class(&mut self, class_decl: &PublicClassDecl) -> ClassDeclaration {
        let namespace_path = self.push_namespace(&class_decl.namespace);
        let name_span = self.push_span(&class_decl.simple_name);
        let mut modifiers = Self::convert_modifiers(&class_decl.modifiers, false);
        if class_decl.is_extern && !modifiers.contains(&Modifier::Extern) {
            modifiers.push(Modifier::Extern);
        }
        let generic_params = self.build_generic_params(&class_decl.generic_params);
        let super_class = class_decl
            .base_class
            .as_ref()
            .map(|base| self.build_type_annotation(base));
        let interfaces = class_decl
            .interfaces
            .iter()
            .map(|iface| self.build_type_annotation(iface))
            .collect();

        let mut members = Vec::new();
        for field in &class_decl.fields {
            let field_name_span = self.push_span(&field.name);
            let field_type = self.build_type_annotation(&field.field_type);
            let initializer = field
                .const_literal
                .as_deref()
                .and_then(|lit| self.build_literal_expression(lit));
            members.push(ClassMember::Field(FieldDeclaration {
                span: field_name_span,
                namespace_path: Vec::new(),
                name_span: field_name_span,
                modifiers: Self::convert_modifiers(&field.modifiers, false),
                field_type,
                initializer,
                resolved_symbol_id: None,
                attributes: Vec::new(),
            }));
        }

        for method in &class_decl.methods {
            members.push(self.build_class_member_method(method, &class_decl.simple_name));
        }

        ClassDeclaration {
            span: name_span,
            namespace_path,
            name_span,
            modifiers,
            generic_params,
            super_class,
            interfaces,
            members,
            resolved_symbol_id: None,
            attributes: Vec::new(),
        }
    }

    fn build_class_member_method(
        &mut self,
        method: &PublicMethodDecl,
        class_name: &str,
    ) -> ClassMember {
        if method.is_constructor {
            let ctor_name_span = self.push_span(class_name);
            let parameters = self.build_params(&method.params);
            let (body_opt, super_call_args) = method
                .body_ast
                .as_ref()
                .map(|body_ast| self.decode_body_ast(body_ast))
                .unwrap_or((None, None));
            let body = body_opt.unwrap_or(BlockStatement {
                span: ctor_name_span,
                statements: Vec::new(),
                attributes: Vec::new(),
            });
            return ClassMember::Constructor(ConstructorDeclaration {
                span: ctor_name_span,
                name_span: ctor_name_span,
                modifiers: Self::convert_modifiers(&method.modifiers, false),
                parameters,
                super_call_args,
                is_this_delegation: false,
                body,
                attributes: Vec::new(),
            });
        }
        if method.is_destructor {
            let dtor_name_span = self.push_span(&method.name);
            let (body_opt, _) = method
                .body_ast
                .as_ref()
                .map(|body_ast| self.decode_body_ast(body_ast))
                .unwrap_or((None, None));
            let body = body_opt.unwrap_or(BlockStatement {
                span: dtor_name_span,
                statements: Vec::new(),
                attributes: Vec::new(),
            });
            return ClassMember::Destructor(DestructorDeclaration {
                span: dtor_name_span,
                name_span: dtor_name_span,
                body,
                attributes: Vec::new(),
            });
        }
        if method.is_operator {
            let op_text = method.operator_symbol.as_deref().unwrap_or(&method.name);
            let op_span = self.push_span(op_text);
            let operator_token = match op_text {
                "+" => TokenKind::OperatorPlus,
                "-" => TokenKind::OperatorMinus,
                "*" => TokenKind::OperatorMultiply,
                "/" => TokenKind::OperatorDivide,
                "%" => TokenKind::OperatorModulo,
                "==" => TokenKind::OperatorEqual,
                "!=" => TokenKind::OperatorNotEqual,
                "<" => TokenKind::OperatorLessThan,
                "<=" => TokenKind::OperatorLessEqual,
                ">" => TokenKind::OperatorGreaterThan,
                ">=" => TokenKind::OperatorGreaterEqual,
                "[]" => TokenKind::PunctuationArrayBrackets,
                "~" => TokenKind::OperatorBitwiseNot,
                "!" => TokenKind::OperatorLogicalNot,
                "++" => TokenKind::OperatorIncrement,
                "--" => TokenKind::OperatorDecrement,
                "|" => TokenKind::OperatorBitwiseOr,
                "^" => TokenKind::OperatorBitwiseXor,
                _ => TokenKind::OperatorPlus,
            };
            let parameters = self.build_params(&method.params);
            let return_type = self.build_type_annotation(&method.return_type);
            let (body_opt, _) = method
                .body_ast
                .as_ref()
                .map(|body_ast| self.decode_body_ast(body_ast))
                .unwrap_or((None, None));
            let body = body_opt.unwrap_or(BlockStatement {
                span: op_span,
                statements: Vec::new(),
                attributes: Vec::new(),
            });
            return ClassMember::Operator(OperatorDeclaration {
                span: op_span,
                operator_span: op_span,
                operator_token,
                modifiers: Self::convert_modifiers(&method.modifiers, false),
                parameters,
                return_type,
                body,
                attributes: Vec::new(),
            });
        }

        let name_span = self.push_span(&method.name);
        let generic_params = self.build_generic_params(&method.generic_params);
        let parameters = self.build_params(&method.params);
        let return_type = self.build_type_annotation(&method.return_type);
        let body = method
            .body_ast
            .as_ref()
            .and_then(|body_ast| self.decode_body_ast(body_ast).0);
        ClassMember::Method(MethodDeclaration {
            span: name_span,
            namespace_path: Vec::new(),
            name_span,
            modifiers: Self::convert_modifiers(&method.modifiers, method.is_native),
            return_type,
            generic_params,
            parameters,
            body,
            resolved_symbol_id: None,
            has_syntax_errors: false,
            attributes: Vec::new(),
        })
    }

    fn build_interface(&mut self, iface_decl: &PublicInterfaceDecl) -> InterfaceDeclaration {
        let namespace_path = self.push_namespace(&iface_decl.namespace);
        let name_span = self.push_span(&iface_decl.simple_name);
        let generic_params = self.build_generic_params(&iface_decl.generic_params);
        let super_interfaces = iface_decl
            .super_interfaces
            .iter()
            .map(|super_iface| self.build_type_annotation(super_iface))
            .collect();
        let methods = iface_decl
            .methods
            .iter()
            .map(|method| {
                let m_span = self.push_span(&method.name);
                let m_generics = self.build_generic_params(&method.generic_params);
                let m_params = self.build_params(&method.params);
                let m_ret = self.build_type_annotation(&method.return_type);
                MethodDeclaration {
                    span: m_span,
                    namespace_path: Vec::new(),
                    name_span: m_span,
                    modifiers: Self::convert_modifiers(&method.modifiers, false),
                    return_type: m_ret,
                    generic_params: m_generics,
                    parameters: m_params,
                    body: None,
                    resolved_symbol_id: None,
                    has_syntax_errors: false,
                    attributes: Vec::new(),
                }
            })
            .collect();

        InterfaceDeclaration {
            span: name_span,
            namespace_path,
            name_span,
            modifiers: Self::convert_modifiers(&iface_decl.modifiers, false),
            generic_params,
            super_interfaces,
            methods,
            resolved_symbol_id: None,
            attributes: Vec::new(),
        }
    }

    fn build_enum(&mut self, enum_decl: &PublicEnumDecl) -> EnumDeclaration {
        let namespace_path = self.push_namespace(&enum_decl.namespace);
        let name_span = self.push_span(&enum_decl.simple_name);
        let variants = enum_decl
            .variants
            .iter()
            .map(|variant| {
                let v_span = self.push_span(&variant.name);
                let explicit_value = variant.discriminant.map(|val| {
                    let lit_span = self.push_span(&val.to_string());
                    Expression::Literal {
                        span: lit_span,
                        value: LiteralValue::Int(val),
                    }
                });
                EnumVariant {
                    span: v_span,
                    name_span: v_span,
                    explicit_value,
                    attributes: Vec::new(),
                }
            })
            .collect();
        EnumDeclaration {
            span: name_span,
            namespace_path,
            name_span,
            modifiers: Self::convert_modifiers(&enum_decl.modifiers, false),
            variants,
            resolved_symbol_id: None,
            attributes: Vec::new(),
        }
    }

    fn build_function(&mut self, fn_decl: &PublicFunctionDecl) -> MethodDeclaration {
        let namespace_path = self.push_namespace(&fn_decl.namespace);
        let name_span = self.push_span(&fn_decl.simple_name);
        let generic_params = self.build_generic_params(&fn_decl.generic_params);
        let parameters = self.build_params(&fn_decl.params);
        let return_type = self.build_type_annotation(&fn_decl.return_type);
        let body = fn_decl
            .body_ast
            .as_ref()
            .and_then(|body_ast| self.decode_body_ast(body_ast).0);
        let mut modifiers = Self::convert_modifiers(&fn_decl.modifiers, fn_decl.is_native);
        if !modifiers.contains(&Modifier::Extern) {
            modifiers.push(Modifier::Extern);
        }
        MethodDeclaration {
            span: name_span,
            namespace_path,
            name_span,
            modifiers,
            return_type,
            generic_params,
            parameters,
            body,
            resolved_symbol_id: None,
            has_syntax_errors: false,
            attributes: Vec::new(),
        }
    }

    fn build_static(&mut self, static_decl: &PublicStaticDecl) -> FieldDeclaration {
        let namespace_path = self.push_namespace(&static_decl.namespace);
        let name_span = self.push_span(&static_decl.simple_name);
        let field_type = self.build_type_annotation(&static_decl.var_type);
        let initializer = static_decl
            .const_literal
            .as_deref()
            .and_then(|lit| self.build_literal_expression(lit));
        let mut modifiers = Self::convert_modifiers(&static_decl.modifiers, false);
        if !modifiers.contains(&Modifier::Extern) {
            modifiers.push(Modifier::Extern);
        }
        FieldDeclaration {
            span: name_span,
            namespace_path,
            name_span,
            modifiers,
            field_type,
            initializer,
            resolved_symbol_id: None,
            attributes: Vec::new(),
        }
    }
}

fn reparse_body_from_source_slice(
    source_slice: &str,
    needs_super_args: bool,
    target_source_id: u16,
    arena_offset: u32,
) -> Option<(BlockStatement, Option<Vec<Expression>>)> {
    let trimmed = source_slice.trim_start();
    if trimmed.is_empty() {
        return None;
    }

    if needs_super_args && !trimmed.starts_with('{') {
        let prefix = "class __SolixReparse { public __SolixReparse() : super(";
        let prefix_len = u32::try_from(prefix.len()).ok()?;
        let synthetic = format!("{prefix}{source_slice} }}");
        let tokens = crate::phases::lexing::lex_source(target_source_id, &synthetic).ok()?;
        let ast =
            crate::phases::parser::parse_source(target_source_id, &tokens, &synthetic).ok()?;
        let Declaration::Class(cls) = ast.declarations.into_iter().next()? else {
            return None;
        };
        let ClassMember::Constructor(mut ctor) = cls.members.into_iter().next()? else {
            return None;
        };
        let transform = SpanTransform {
            target_source_id,
            sub_offset: prefix_len,
            add_offset: arena_offset,
        };
        remap_block_spans(&mut ctor.body, transform);
        if let Some(args) = &mut ctor.super_call_args {
            for arg in args {
                remap_expression_spans(arg, transform);
            }
        }
        return Some((ctor.body, ctor.super_call_args));
    }

    let prefix = "void __solix_reparse() ";
    let prefix_len = u32::try_from(prefix.len()).ok()?;
    let synthetic = format!("{prefix}{source_slice}");
    let tokens = crate::phases::lexing::lex_source(target_source_id, &synthetic).ok()?;
    let ast = crate::phases::parser::parse_source(target_source_id, &tokens, &synthetic).ok()?;
    let Declaration::Method(method) = ast.declarations.into_iter().next()? else {
        return None;
    };
    let mut block = method.body?;
    let transform = SpanTransform {
        target_source_id,
        sub_offset: prefix_len,
        add_offset: arena_offset,
    };
    remap_block_spans(&mut block, transform);
    Some((block, None))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decode_body_ast_falls_back_to_source_slice_on_stale_bincode() {
        let mut builder = LightAstBuilder {
            source_id: 0,
            arena: String::new(),
        };
        let body = PublicBodyAst {
            base_offset: 100,
            source_slice: "{ return this.count; }".to_string(),
            serialized_block: vec![0xFF, 0x00, 0x01],
            serialized_super_args: Vec::new(),
        };
        let (block_opt, super_opt) = builder.decode_body_ast(&body);
        assert!(super_opt.is_none());
        let block = block_opt.expect("fallback should reparse method block");
        assert_eq!(block.statements.len(), 1);

        let ctor_body = PublicBodyAst {
            base_offset: 200,
            source_slice: "message) { this.code = 1; }".to_string(),
            serialized_block: vec![0xFF],
            serialized_super_args: vec![0xFF],
        };
        let (ctor_block_opt, ctor_super_opt) = builder.decode_body_ast(&ctor_body);
        let ctor_block = ctor_block_opt.expect("fallback should reparse ctor block");
        let ctor_super = ctor_super_opt.expect("fallback should reparse super args");
        assert_eq!(ctor_block.statements.len(), 1);
        assert_eq!(ctor_super.len(), 1);
    }
}
