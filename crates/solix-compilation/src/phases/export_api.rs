//! Binary Light-AST (`PublicApiAst` / `SLXAPI01`) extraction from local compilation sources.
//!
//! Eliminates text header generation and re-lexing/re-parsing of external library APIs,
//! emits fully-qualified symbol paths everywhere, and automatically detects transitive
//! `public` dependencies referenced in exported public signatures.

#![forbid(unsafe_code)]

use crate::CompilationContext::{BuildProfile, CompilationContext};
use crate::phases::binder::passes::pass1_symbol_discovery::compute_effective_package;
use crate::phases::binder::symbols::SymbolTable;
use crate::phases::binder::type_resolver::resolve_type_annotation;
use crate::phases::lexing::Span;
use crate::phases::parser::statements::declarations::{
    ClassDeclaration, ClassMember, Declaration, EnumDeclaration, FieldDeclaration,
    GenericParameter, InterfaceDeclaration, MethodDeclaration, Modifier, OperatorDeclaration,
    Parameter,
};
use crate::phases::parser::statements::types::TypeAnnotation;
use solix_common::Type;
use solix_common::bytecode::{
    DeclarationModifier, PUBLIC_API_AST_VERSION, PublicApiAst, PublicApiItem, PublicBodyAst,
    PublicClassDecl, PublicEnumDecl, PublicEnumVariant, PublicFieldDecl, PublicFunctionDecl,
    PublicGenericParam, PublicInterfaceDecl, PublicMethodDecl, PublicParam, PublicStaticDecl,
    PublicTypeAliasDecl, PublicTypeRef,
};
use solix_common::solver::{
    DependencyRequirement, DependencyVisibility, PackageVersion, VersionConstraintKind,
};
use std::collections::HashSet;

fn get_span_text(span: Span, source: &str) -> &str {
    let start_index = span.start as usize;
    let end_index = span.end as usize;
    if start_index <= end_index && end_index <= source.len() {
        &source[start_index..end_index]
    } else {
        ""
    }
}

fn join_spans(spans: &[Span], source_text: &str) -> String {
    spans
        .iter()
        .map(|span| get_span_text(*span, source_text))
        .filter(|segment| !segment.is_empty())
        .collect::<Vec<_>>()
        .join("::")
}

struct ApiExportContext<'a> {
    compilation: &'a CompilationContext,
    symbol_table: Option<&'a SymbolTable>,
    source_id: u16,
    source_text: &'a str,
    is_debug: bool,
}

impl<'a> ApiExportContext<'a> {
    fn is_from_private_dependency(symbol_name: &str, compilation: &CompilationContext) -> bool {
        let Some((root_pkg, _)) = symbol_name.split_once("::") else {
            return false;
        };
        compilation
            .visible_packages
            .get(root_pkg)
            .is_some_and(|entry| !entry.is_public_reexport)
    }

    fn type_references_private_dep(&self, resolved: &Type) -> bool {
        match resolved {
            Type::Class {
                symbol_name,
                type_arguments,
            }
            | Type::Interface {
                symbol_name,
                type_arguments,
            } => {
                Self::is_from_private_dependency(symbol_name, self.compilation)
                    || type_arguments
                        .iter()
                        .any(|arg| self.type_references_private_dep(arg))
            }
            Type::Enum { symbol_name } => {
                Self::is_from_private_dependency(symbol_name, self.compilation)
            }
            Type::Alias {
                alias_name,
                target_type,
            } => {
                Self::is_from_private_dependency(alias_name, self.compilation)
                    || self.type_references_private_dep(target_type)
            }
            Type::Array { element_type, .. } => self.type_references_private_dep(element_type),
            Type::Tuple(elements) => elements
                .iter()
                .any(|elem| self.type_references_private_dep(elem)),
            Type::FunctionPointer {
                parameter_types,
                return_type,
            } => {
                self.type_references_private_dep(return_type)
                    || parameter_types
                        .iter()
                        .any(|param| self.type_references_private_dep(param))
            }
            _ => false,
        }
    }

    fn resolve_public_type(
        &self,
        annotation: &TypeAnnotation,
        erase_private_refs: bool,
    ) -> PublicTypeRef {
        let Some(sym_table) = self.symbol_table else {
            return self.fallback_public_type(annotation);
        };

        if erase_private_refs {
            let resolved_full =
                resolve_type_annotation(self.source_id, self.source_text, annotation, sym_table);
            if self.type_references_private_dep(&resolved_full) {
                return if resolved_full.is_reference_type() {
                    PublicTypeRef::Named {
                        qualified_name: "string".to_string(),
                        type_args: Vec::new(),
                    }
                } else {
                    PublicTypeRef::Primitive(solix_common::PrimitiveKind::Int32)
                };
            }
        }

        match annotation {
            TypeAnnotation::Primitive { .. } => {
                let resolved = resolve_type_annotation(
                    self.source_id,
                    self.source_text,
                    annotation,
                    sym_table,
                );
                PublicTypeRef::from_semantic_type(&resolved)
            }
            TypeAnnotation::Named { .. } => {
                match resolve_type_annotation(
                    self.source_id,
                    self.source_text,
                    annotation,
                    sym_table,
                ) {
                    Type::Class { symbol_name, .. } => {
                        let name = if symbol_name == "std.string" {
                            "string".to_string()
                        } else {
                            symbol_name
                        };
                        PublicTypeRef::Named {
                            qualified_name: name,
                            type_args: Vec::new(),
                        }
                    }
                    Type::Interface { symbol_name, .. } | Type::Enum { symbol_name } => {
                        PublicTypeRef::Named {
                            qualified_name: symbol_name,
                            type_args: Vec::new(),
                        }
                    }
                    Type::Alias { alias_name, .. } => PublicTypeRef::Named {
                        qualified_name: alias_name,
                        type_args: Vec::new(),
                    },
                    Type::GenericParameter { name, .. } => PublicTypeRef::GenericParam(name),
                    _ => self.fallback_public_type(annotation),
                }
            }
            TypeAnnotation::Generic {
                base, arguments, ..
            } => {
                let base_ref = self.resolve_public_type(base, erase_private_refs);
                let args_ref: Vec<PublicTypeRef> = arguments
                    .iter()
                    .map(|arg| self.resolve_public_type(arg, erase_private_refs))
                    .collect();
                match base_ref {
                    PublicTypeRef::Named { qualified_name, .. } => PublicTypeRef::Named {
                        qualified_name,
                        type_args: args_ref,
                    },
                    other => other,
                }
            }
            TypeAnnotation::Array {
                element_type,
                depth,
                ..
            } => PublicTypeRef::Array {
                element: Box::new(self.resolve_public_type(element_type, erase_private_refs)),
                dimensions: u8::try_from(*depth).unwrap_or(u8::MAX),
            },
            TypeAnnotation::Tuple { elements, .. } => PublicTypeRef::Tuple(
                elements
                    .iter()
                    .map(|elem| self.resolve_public_type(elem, erase_private_refs))
                    .collect(),
            ),
            TypeAnnotation::FunctionPointer {
                return_type,
                parameters,
                ..
            } => PublicTypeRef::FunctionPointer {
                params: parameters
                    .iter()
                    .map(|param| self.resolve_public_type(param, erase_private_refs))
                    .collect(),
                return_type: Box::new(self.resolve_public_type(return_type, erase_private_refs)),
            },
        }
    }

    fn fallback_public_type(&self, annotation: &TypeAnnotation) -> PublicTypeRef {
        match annotation {
            TypeAnnotation::Primitive { .. } => {
                let name = get_span_text(annotation.span(), self.source_text);
                match name {
                    "void" => PublicTypeRef::Void,
                    "bool" => PublicTypeRef::Primitive(solix_common::PrimitiveKind::Bool),
                    "char" => PublicTypeRef::Primitive(solix_common::PrimitiveKind::Char),
                    "int8" => PublicTypeRef::Primitive(solix_common::PrimitiveKind::Int8),
                    "int16" => PublicTypeRef::Primitive(solix_common::PrimitiveKind::Int16),
                    "int32" => PublicTypeRef::Primitive(solix_common::PrimitiveKind::Int32),
                    "int64" => PublicTypeRef::Primitive(solix_common::PrimitiveKind::Int64),
                    "uint8" => PublicTypeRef::Primitive(solix_common::PrimitiveKind::UInt8),
                    "uint16" => PublicTypeRef::Primitive(solix_common::PrimitiveKind::UInt16),
                    "uint32" => PublicTypeRef::Primitive(solix_common::PrimitiveKind::UInt32),
                    "uint64" => PublicTypeRef::Primitive(solix_common::PrimitiveKind::UInt64),
                    "float32" => PublicTypeRef::Primitive(solix_common::PrimitiveKind::Float32),
                    "float64" => PublicTypeRef::Primitive(solix_common::PrimitiveKind::Float64),
                    _ => PublicTypeRef::Named {
                        qualified_name: name.to_string(),
                        type_args: Vec::new(),
                    },
                }
            }
            TypeAnnotation::Named { path, .. } => PublicTypeRef::Named {
                qualified_name: join_spans(path, self.source_text),
                type_args: Vec::new(),
            },
            TypeAnnotation::Generic {
                base, arguments, ..
            } => {
                let base_ref = self.fallback_public_type(base);
                let args = arguments
                    .iter()
                    .map(|arg| self.fallback_public_type(arg))
                    .collect();
                match base_ref {
                    PublicTypeRef::Named { qualified_name, .. } => PublicTypeRef::Named {
                        qualified_name,
                        type_args: args,
                    },
                    other => other,
                }
            }
            TypeAnnotation::Array {
                element_type,
                depth,
                ..
            } => PublicTypeRef::Array {
                element: Box::new(self.fallback_public_type(element_type)),
                dimensions: u8::try_from(*depth).unwrap_or(u8::MAX),
            },
            TypeAnnotation::Tuple { elements, .. } => PublicTypeRef::Tuple(
                elements
                    .iter()
                    .map(|elem| self.fallback_public_type(elem))
                    .collect(),
            ),
            TypeAnnotation::FunctionPointer {
                return_type,
                parameters,
                ..
            } => PublicTypeRef::FunctionPointer {
                params: parameters
                    .iter()
                    .map(|param| self.fallback_public_type(param))
                    .collect(),
                return_type: Box::new(self.fallback_public_type(return_type)),
            },
        }
    }

    fn convert_generic_params(&self, params: &[GenericParameter]) -> Vec<PublicGenericParam> {
        params
            .iter()
            .map(|param| PublicGenericParam {
                name: get_span_text(param.name_span, self.source_text).to_string(),
                bounds: param
                    .bounds
                    .iter()
                    .map(|bound| self.resolve_public_type(bound, false))
                    .collect(),
                is_variadic: param.is_variadic,
            })
            .collect()
    }

    fn convert_params(&self, params: &[Parameter]) -> Vec<PublicParam> {
        params
            .iter()
            .map(|param| PublicParam {
                name: get_span_text(param.name_span, self.source_text).to_string(),
                param_type: self.resolve_public_type(&param.param_type, false),
                default_value_literal: param
                    .default_value
                    .as_ref()
                    .map(|expr| get_span_text(expr.span(), self.source_text).to_string())
                    .filter(|text| !text.is_empty()),
                is_variadic: param.is_variadic,
            })
            .collect()
    }
}

fn convert_modifiers(modifiers: &[Modifier], allowed: &[Modifier]) -> Vec<DeclarationModifier> {
    let mut converted = Vec::new();
    for modifier in allowed {
        if !modifiers.contains(modifier) {
            continue;
        }
        let mapped = match modifier {
            Modifier::Public => Some(DeclarationModifier::Public),
            Modifier::Protected => Some(DeclarationModifier::Protected),
            Modifier::Private => Some(DeclarationModifier::Private),
            Modifier::Static => Some(DeclarationModifier::Static),
            Modifier::Const => Some(DeclarationModifier::Const),
            Modifier::Virtual => Some(DeclarationModifier::Virtual),
            Modifier::Override => Some(DeclarationModifier::Override),
            Modifier::Abstract => Some(DeclarationModifier::Abstract),
            Modifier::Weak => Some(DeclarationModifier::Weak),
            Modifier::Inline => Some(DeclarationModifier::Inline),
            Modifier::Extern => Some(DeclarationModifier::Extern),
            Modifier::Final => Some(DeclarationModifier::Final),
            Modifier::Internal | Modifier::Native => None,
        };
        if let Some(decl_mod) = mapped {
            converted.push(decl_mod);
        }
    }
    converted
}

fn serialize_body_ast(
    block: &crate::phases::parser::statements::BlockStatement,
    super_args: Option<&Vec<crate::phases::parser::statements::Expression>>,
    source_text: &str,
) -> Option<PublicBodyAst> {
    let mut min_start = block.span.start;
    if let Some(args) = super_args {
        for arg in args {
            min_start = min_start.min(arg.span().start);
        }
    }
    let start_idx = min_start as usize;
    let end_idx = block.span.end as usize;
    if start_idx > end_idx || end_idx > source_text.len() {
        return None;
    }
    let serialized_block = bincode::serialize(block).ok()?;
    let serialized_super_args = match super_args {
        Some(args) => bincode::serialize(args).ok()?,
        None => Vec::new(),
    };
    Some(PublicBodyAst {
        base_offset: min_start,
        source_slice: source_text[start_idx..end_idx].to_string(),
        serialized_block,
        serialized_super_args,
    })
}

fn build_class_item(
    class_decl: &ClassDeclaration,
    file_package: &str,
    export_ctx: &ApiExportContext<'_>,
) -> Option<PublicApiItem> {
    if class_decl.modifiers.contains(&Modifier::Extern) {
        return None;
    }
    if !export_ctx.is_debug {
        if class_decl.modifiers.contains(&Modifier::Private)
            || class_decl.modifiers.contains(&Modifier::Internal)
        {
            return None;
        }
        if !class_decl.modifiers.contains(&Modifier::Public) && class_decl.generic_params.is_empty()
        {
            return None;
        }
    }

    let source_code = export_ctx.source_text;
    let decl_namespace = join_spans(&class_decl.namespace_path, source_code);
    let effective_package = compute_effective_package(file_package, &decl_namespace);
    let class_name = get_span_text(class_decl.name_span, source_code);
    let qualified_name = if effective_package.is_empty() {
        class_name.to_string()
    } else {
        format!("{effective_package}::{class_name}")
    };

    let is_generic_class = !class_decl.generic_params.is_empty();
    let has_generic_or_inline_method = class_decl.members.iter().any(|member| {
        matches!(
            member,
            ClassMember::Method(method_decl)
                if !method_decl.generic_params.is_empty()
                    || method_decl.modifiers.contains(&Modifier::Inline)
                    || method_decl.parameters.iter().any(|param| param.is_variadic)
        )
    });

    let mut fields = Vec::new();
    let mut methods = Vec::new();

    for member in &class_decl.members {
        match member {
            ClassMember::Field(field_decl) => {
                let is_static = field_decl.modifiers.contains(&Modifier::Static);
                let is_private_field = field_decl.modifiers.contains(&Modifier::Private);
                if is_static
                    && !field_decl.modifiers.contains(&Modifier::Public)
                    && !field_decl.modifiers.contains(&Modifier::Protected)
                {
                    continue;
                }
                let is_const = field_decl.modifiers.contains(&Modifier::Const);
                // Preserve default constant initializers on abstract classes (including Attribute
                // subclasses, whose field defaults are required when consumers omit arguments).
                let is_abstract_class = class_decl.modifiers.contains(&Modifier::Abstract);
                let const_literal = if is_const || is_abstract_class {
                    field_decl
                        .initializer
                        .as_ref()
                        .map(|expr| get_span_text(expr.span(), source_code).to_string())
                        .filter(|text| !text.is_empty())
                } else {
                    None
                };
                fields.push(PublicFieldDecl {
                    name: get_span_text(field_decl.name_span, source_code).to_string(),
                    modifiers: convert_modifiers(
                        &field_decl.modifiers,
                        &[
                            Modifier::Public,
                            Modifier::Protected,
                            Modifier::Private,
                            Modifier::Static,
                            Modifier::Const,
                        ],
                    ),
                    field_type: export_ctx
                        .resolve_public_type(&field_decl.field_type, is_private_field),
                    is_const,
                    const_literal,
                });
            }
            ClassMember::Method(method_decl) => {
                let is_private_native_helper = (is_generic_class || has_generic_or_inline_method)
                    && method_decl.modifiers.contains(&Modifier::Native);
                if !export_ctx.is_debug
                    && method_decl.modifiers.contains(&Modifier::Private)
                    && !is_generic_class
                    && !is_private_native_helper
                    && !method_decl.modifiers.contains(&Modifier::Inline)
                {
                    continue;
                }
                let method_name = get_span_text(method_decl.name_span, source_code);
                if method_name.starts_with('~') {
                    continue;
                }
                let has_variadic_param =
                    method_decl.parameters.iter().any(|param| param.is_variadic);
                let is_generic_method =
                    !method_decl.generic_params.is_empty() || has_variadic_param;
                let should_preserve_body = is_generic_class
                    || is_generic_method
                    || method_decl.modifiers.contains(&Modifier::Inline);

                let body_ast = if should_preserve_body {
                    method_decl
                        .body
                        .as_ref()
                        .and_then(|block| serialize_body_ast(block, None, source_code))
                } else {
                    None
                };

                methods.push(PublicMethodDecl {
                    name: method_name.to_string(),
                    modifiers: convert_modifiers(
                        &method_decl.modifiers,
                        &[
                            Modifier::Public,
                            Modifier::Private,
                            Modifier::Protected,
                            Modifier::Static,
                            Modifier::Virtual,
                            Modifier::Override,
                            Modifier::Abstract,
                            Modifier::Inline,
                            Modifier::Final,
                        ],
                    ),
                    generic_params: export_ctx.convert_generic_params(&method_decl.generic_params),
                    params: export_ctx.convert_params(&method_decl.parameters),
                    return_type: export_ctx.resolve_public_type(&method_decl.return_type, false),
                    is_constructor: false,
                    is_destructor: false,
                    is_operator: false,
                    operator_symbol: None,
                    is_native: method_decl.modifiers.contains(&Modifier::Native),
                    body_ast,
                });
            }
            ClassMember::Constructor(ctor_decl) => {
                if ctor_decl.modifiers.contains(&Modifier::Private) {
                    continue;
                }
                let body_ast = if is_generic_class {
                    serialize_body_ast(
                        &ctor_decl.body,
                        ctor_decl.super_call_args.as_ref(),
                        source_code,
                    )
                } else {
                    None
                };
                methods.push(PublicMethodDecl {
                    name: class_name.to_string(),
                    modifiers: convert_modifiers(
                        &ctor_decl.modifiers,
                        &[Modifier::Public, Modifier::Protected, Modifier::Inline],
                    ),
                    generic_params: Vec::new(),
                    params: export_ctx.convert_params(&ctor_decl.parameters),
                    return_type: PublicTypeRef::Void,
                    is_constructor: true,
                    is_destructor: false,
                    is_operator: false,
                    operator_symbol: None,
                    is_native: false,
                    body_ast,
                });
            }
            ClassMember::Destructor(dtor_decl) => {
                if !is_generic_class {
                    continue;
                }
                let body_ast = serialize_body_ast(&dtor_decl.body, None, source_code);
                methods.push(PublicMethodDecl {
                    name: format!("~{class_name}"),
                    modifiers: vec![],
                    generic_params: Vec::new(),
                    params: Vec::new(),
                    return_type: PublicTypeRef::Void,
                    is_constructor: false,
                    is_destructor: true,
                    is_operator: false,
                    operator_symbol: None,
                    is_native: false,
                    body_ast,
                });
            }
            ClassMember::Operator(op_decl) => {
                methods.push(build_operator_method(op_decl, is_generic_class, export_ctx));
            }
            ClassMember::Enum(_) | ClassMember::Class(_) | ClassMember::Interface(_) => {}
        }
    }

    Some(PublicApiItem::Class(PublicClassDecl {
        qualified_name,
        simple_name: class_name.to_string(),
        namespace: effective_package.replace("::", "."),
        modifiers: convert_modifiers(
            &class_decl.modifiers,
            &[Modifier::Public, Modifier::Abstract, Modifier::Final],
        ),
        generic_params: export_ctx.convert_generic_params(&class_decl.generic_params),
        base_class: class_decl
            .super_class
            .as_ref()
            .map(|super_ty| export_ctx.resolve_public_type(super_ty, false)),
        interfaces: class_decl
            .interfaces
            .iter()
            .map(|iface| export_ctx.resolve_public_type(iface, false))
            .collect(),
        fields,
        methods,
        is_extern: !is_generic_class,
    }))
}

fn build_operator_method(
    op_decl: &OperatorDeclaration,
    is_generic_class: bool,
    export_ctx: &ApiExportContext<'_>,
) -> PublicMethodDecl {
    let op_symbol = get_span_text(op_decl.operator_span, export_ctx.source_text).to_string();
    let body_ast = if is_generic_class || op_decl.modifiers.contains(&Modifier::Inline) {
        serialize_body_ast(&op_decl.body, None, export_ctx.source_text)
    } else {
        None
    };
    PublicMethodDecl {
        name: op_symbol.clone(),
        modifiers: convert_modifiers(
            &op_decl.modifiers,
            &[
                Modifier::Public,
                Modifier::Virtual,
                Modifier::Override,
                Modifier::Inline,
            ],
        ),
        generic_params: Vec::new(),
        params: export_ctx.convert_params(&op_decl.parameters),
        return_type: export_ctx.resolve_public_type(&op_decl.return_type, false),
        is_constructor: false,
        is_destructor: false,
        is_operator: true,
        operator_symbol: Some(op_symbol),
        is_native: false,
        body_ast,
    }
}

fn build_interface_item(
    iface_decl: &InterfaceDeclaration,
    file_package: &str,
    export_ctx: &ApiExportContext<'_>,
) -> Option<PublicApiItem> {
    if !export_ctx.is_debug && !iface_decl.modifiers.contains(&Modifier::Public) {
        return None;
    }
    let source_code = export_ctx.source_text;
    let decl_namespace = join_spans(&iface_decl.namespace_path, source_code);
    let effective_package = compute_effective_package(file_package, &decl_namespace);
    let iface_name = get_span_text(iface_decl.name_span, source_code);
    let qualified_name = if effective_package.is_empty() {
        iface_name.to_string()
    } else {
        format!("{effective_package}::{iface_name}")
    };

    let methods = iface_decl
        .methods
        .iter()
        .map(|method_decl| PublicMethodDecl {
            name: get_span_text(method_decl.name_span, source_code).to_string(),
            modifiers: convert_modifiers(
                &method_decl.modifiers,
                &[Modifier::Public, Modifier::Abstract],
            ),
            generic_params: export_ctx.convert_generic_params(&method_decl.generic_params),
            params: export_ctx.convert_params(&method_decl.parameters),
            return_type: export_ctx.resolve_public_type(&method_decl.return_type, false),
            is_constructor: false,
            is_destructor: false,
            is_operator: false,
            operator_symbol: None,
            is_native: false,
            body_ast: None,
        })
        .collect();

    Some(PublicApiItem::Interface(PublicInterfaceDecl {
        qualified_name,
        simple_name: iface_name.to_string(),
        namespace: effective_package.replace("::", "."),
        modifiers: convert_modifiers(&iface_decl.modifiers, &[Modifier::Public]),
        generic_params: export_ctx.convert_generic_params(&iface_decl.generic_params),
        super_interfaces: iface_decl
            .super_interfaces
            .iter()
            .map(|super_iface| export_ctx.resolve_public_type(super_iface, false))
            .collect(),
        methods,
    }))
}

fn build_enum_item(
    enum_decl: &EnumDeclaration,
    file_package: &str,
    source_code: &str,
    is_debug: bool,
) -> Option<PublicApiItem> {
    if !is_debug && !enum_decl.modifiers.contains(&Modifier::Public) {
        return None;
    }
    let decl_namespace = join_spans(&enum_decl.namespace_path, source_code);
    let effective_package = compute_effective_package(file_package, &decl_namespace);
    let enum_name = get_span_text(enum_decl.name_span, source_code);
    let qualified_name = if effective_package.is_empty() {
        enum_name.to_string()
    } else {
        format!("{effective_package}::{enum_name}")
    };
    let variants = enum_decl
        .variants
        .iter()
        .map(|variant| {
            let discriminant = variant.explicit_value.as_ref().and_then(|expr| {
                get_span_text(expr.span(), source_code)
                    .trim()
                    .trim_end_matches(['l', 'L'])
                    .parse::<i64>()
                    .ok()
            });
            PublicEnumVariant {
                name: get_span_text(variant.name_span, source_code).to_string(),
                discriminant,
            }
        })
        .collect();

    Some(PublicApiItem::Enum(PublicEnumDecl {
        qualified_name,
        simple_name: enum_name.to_string(),
        namespace: effective_package.replace("::", "."),
        modifiers: convert_modifiers(&enum_decl.modifiers, &[Modifier::Public]),
        variants,
    }))
}

fn build_function_item(
    method_decl: &MethodDeclaration,
    file_package: &str,
    export_ctx: &ApiExportContext<'_>,
) -> Option<PublicApiItem> {
    if method_decl.modifiers.contains(&Modifier::Extern) {
        return None;
    }
    if !export_ctx.is_debug
        && !method_decl.modifiers.contains(&Modifier::Public)
        && method_decl.generic_params.is_empty()
    {
        return None;
    }
    let source_code = export_ctx.source_text;
    let decl_namespace = join_spans(&method_decl.namespace_path, source_code);
    let effective_package = compute_effective_package(file_package, &decl_namespace);
    let method_name = get_span_text(method_decl.name_span, source_code);
    if method_name == "main" {
        return None;
    }
    let qualified_name = if effective_package.is_empty() {
        method_name.to_string()
    } else {
        format!("{effective_package}::{method_name}")
    };
    let has_variadic_param = method_decl.parameters.iter().any(|param| param.is_variadic);
    let should_preserve_body = !method_decl.generic_params.is_empty()
        || has_variadic_param
        || method_decl.modifiers.contains(&Modifier::Inline);
    let body_ast = if should_preserve_body {
        method_decl
            .body
            .as_ref()
            .and_then(|block| serialize_body_ast(block, None, source_code))
    } else {
        None
    };

    Some(PublicApiItem::Function(PublicFunctionDecl {
        qualified_name,
        simple_name: method_name.to_string(),
        namespace: effective_package.replace("::", "."),
        modifiers: convert_modifiers(
            &method_decl.modifiers,
            &[Modifier::Public, Modifier::Static, Modifier::Inline],
        ),
        generic_params: export_ctx.convert_generic_params(&method_decl.generic_params),
        params: export_ctx.convert_params(&method_decl.parameters),
        return_type: export_ctx.resolve_public_type(&method_decl.return_type, false),
        is_native: method_decl.modifiers.contains(&Modifier::Native),
        body_ast,
    }))
}

fn build_static_item(
    field_decl: &FieldDeclaration,
    file_package: &str,
    export_ctx: &ApiExportContext<'_>,
) -> Option<PublicApiItem> {
    if !export_ctx.is_debug {
        if field_decl.modifiers.contains(&Modifier::Private)
            || field_decl.modifiers.contains(&Modifier::Internal)
        {
            return None;
        }
        if !field_decl.modifiers.contains(&Modifier::Public)
            && !field_decl.modifiers.contains(&Modifier::Const)
        {
            return None;
        }
    }
    let source_code = export_ctx.source_text;
    let decl_namespace = join_spans(&field_decl.namespace_path, source_code);
    let effective_package = compute_effective_package(file_package, &decl_namespace);
    let field_name = get_span_text(field_decl.name_span, source_code);
    let qualified_name = if effective_package.is_empty() {
        field_name.to_string()
    } else {
        format!("{effective_package}::{field_name}")
    };
    let is_const = field_decl.modifiers.contains(&Modifier::Const);
    let const_literal = if is_const {
        field_decl
            .initializer
            .as_ref()
            .map(|expr| get_span_text(expr.span(), source_code).to_string())
            .filter(|text| !text.is_empty())
    } else {
        None
    };

    Some(PublicApiItem::Static(PublicStaticDecl {
        qualified_name,
        simple_name: field_name.to_string(),
        namespace: effective_package.replace("::", "."),
        modifiers: convert_modifiers(
            &field_decl.modifiers,
            &[Modifier::Public, Modifier::Static, Modifier::Const],
        ),
        var_type: export_ctx.resolve_public_type(&field_decl.field_type, false),
        is_const,
        const_literal,
    }))
}

fn collect_item_type_packages(item: &PublicApiItem, out: &mut Vec<String>) {
    match item {
        PublicApiItem::Class(decl) => {
            for param in &decl.generic_params {
                for bound in &param.bounds {
                    bound.collect_referenced_packages(out);
                }
            }
            if let Some(base) = &decl.base_class {
                base.collect_referenced_packages(out);
            }
            for iface in &decl.interfaces {
                iface.collect_referenced_packages(out);
            }
            for field in &decl.fields {
                field.field_type.collect_referenced_packages(out);
            }
            for method in &decl.methods {
                for param in &method.generic_params {
                    for bound in &param.bounds {
                        bound.collect_referenced_packages(out);
                    }
                }
                for param in &method.params {
                    param.param_type.collect_referenced_packages(out);
                }
                method.return_type.collect_referenced_packages(out);
            }
        }
        PublicApiItem::Interface(decl) => {
            for param in &decl.generic_params {
                for bound in &param.bounds {
                    bound.collect_referenced_packages(out);
                }
            }
            for iface in &decl.super_interfaces {
                iface.collect_referenced_packages(out);
            }
            for method in &decl.methods {
                for param in &method.params {
                    param.param_type.collect_referenced_packages(out);
                }
                method.return_type.collect_referenced_packages(out);
            }
        }
        PublicApiItem::Function(decl) => {
            for param in &decl.generic_params {
                for bound in &param.bounds {
                    bound.collect_referenced_packages(out);
                }
            }
            for param in &decl.params {
                param.param_type.collect_referenced_packages(out);
            }
            decl.return_type.collect_referenced_packages(out);
        }
        PublicApiItem::Static(decl) => {
            decl.var_type.collect_referenced_packages(out);
        }
        PublicApiItem::TypeAlias(decl) => {
            decl.target_type.collect_referenced_packages(out);
        }
        PublicApiItem::Enum(_) | PublicApiItem::GenericTemplate(_) => {}
    }
}

/// Automatically detects transitive `public` dependencies referenced in exported signatures.
fn collect_transitive_public_dependencies(
    context: &CompilationContext,
    current_package: &str,
    items: &[PublicApiItem],
) -> Vec<DependencyRequirement> {
    let mut referenced_packages = Vec::new();
    for item in items {
        collect_item_type_packages(item, &mut referenced_packages);
    }

    let mut seen: HashSet<String> = HashSet::new();
    let mut public_deps = Vec::new();
    let current_root = current_package.split(['.', ':']).next().unwrap_or("");

    for pkg_name in referenced_packages {
        if pkg_name == current_root || !seen.insert(pkg_name.clone()) {
            continue;
        }
        let Some(visible_entry) = context.visible_packages.get(&pkg_name) else {
            continue;
        };
        if !visible_entry.is_public_reexport {
            continue;
        }
        if let Some(req) = context.dependencies_map.get(&pkg_name) {
            let mut public_req = req.clone();
            public_req.visibility = DependencyVisibility::Public;
            public_deps.push(public_req);
        } else {
            let mut fallback_req =
                DependencyRequirement::new(pkg_name, PackageVersion::new(0, 0, 0));
            fallback_req.profile = Some(context.options.profile.to_string());
            fallback_req.visibility = DependencyVisibility::Public;
            fallback_req.constraint_kind = VersionConstraintKind::Any;
            public_deps.push(fallback_req);
        }
    }

    public_deps.sort_by(|left, right| left.name.cmp(&right.name));
    public_deps
}

/// Generates the versioned binary Light-AST (`PublicApiAst`) and encodes it as `SLXAPI01` bytes
/// directly from `context.ast` without synthesizing or re-parsing text headers.
#[must_use]
pub fn generate_public_api_ast(context: &CompilationContext) -> (PublicApiAst, Vec<u8>) {
    let package_name = if !context.options.package_name.is_empty() {
        context.options.package_name.clone()
    } else {
        "module".to_string()
    };
    let package_version = if !context.options.package_version.is_empty() {
        context.options.package_version.clone()
    } else {
        "0.1.0".to_string()
    };
    let is_debug = context.options.profile == BuildProfile::Debug;
    let symbol_table = context
        .binding_artifacts
        .as_ref()
        .map(|artifacts| &artifacts.symbol_table);

    let mut items = Vec::new();

    for (source_index, ast_option) in context.ast.iter().enumerate() {
        let Ok(source_id) = u16::try_from(source_index) else {
            break;
        };
        if context.is_external_source(source_id) {
            continue;
        }
        if context.options.package_name != "solix"
            && context
                .source_names
                .get(source_index)
                .is_some_and(|name| name == crate::phases::standard::BUILTIN_PRELUDE_NAME)
        {
            continue;
        }
        let Some(program_ast) = ast_option else {
            continue;
        };
        let Some(source_code) = context.sources.get(source_index).map(String::as_str) else {
            continue;
        };
        let export_ctx = ApiExportContext {
            compilation: context,
            symbol_table,
            source_id,
            source_text: source_code,
            is_debug,
        };

        let file_package = if let Some(package_stmt) = &program_ast.package {
            join_spans(&package_stmt.path, source_code)
        } else if !context.options.package_name.is_empty() {
            context.options.package_name.replace('.', "::")
        } else {
            String::new()
        };

        for alias_stmt in &program_ast.aliases {
            let decl_namespace = join_spans(&alias_stmt.namespace_path, source_code);
            let effective_package = compute_effective_package(&file_package, &decl_namespace);
            let alias_name = get_span_text(alias_stmt.name_span, source_code);
            let qualified_name = if effective_package.is_empty() {
                alias_name.to_string()
            } else {
                format!("{effective_package}::{alias_name}")
            };
            items.push(PublicApiItem::TypeAlias(PublicTypeAliasDecl {
                qualified_name,
                simple_name: alias_name.to_string(),
                namespace: effective_package.replace("::", "."),
                modifiers: vec![DeclarationModifier::Public],
                generic_params: alias_stmt
                    .generic_params
                    .iter()
                    .map(|span| PublicGenericParam {
                        name: get_span_text(*span, source_code).to_string(),
                        bounds: Vec::new(),
                        is_variadic: false,
                    })
                    .collect(),
                target_type: export_ctx.resolve_public_type(&alias_stmt.target_type, false),
            }));
        }

        for declaration in &program_ast.declarations {
            let maybe_item = match declaration {
                Declaration::Class(class_decl) => {
                    build_class_item(class_decl, &file_package, &export_ctx)
                }
                Declaration::Interface(iface_decl) => {
                    build_interface_item(iface_decl, &file_package, &export_ctx)
                }
                Declaration::Enum(enum_decl) => {
                    build_enum_item(enum_decl, &file_package, source_code, is_debug)
                }
                Declaration::Method(method_decl) => {
                    build_function_item(method_decl, &file_package, &export_ctx)
                }
                Declaration::Field(field_decl) => {
                    build_static_item(field_decl, &file_package, &export_ctx)
                }
                _ => None,
            };
            if let Some(item) = maybe_item {
                items.push(item);
            }
        }
    }

    let public_dependencies =
        collect_transitive_public_dependencies(context, &package_name, &items);

    let api_ast = PublicApiAst {
        version: PUBLIC_API_AST_VERSION,
        package_name,
        package_version,
        package_description: context.options.package_description.clone(),
        public_dependencies,
        items,
    };

    let encoded_bytes = if api_ast.items.is_empty() {
        Vec::new()
    } else {
        api_ast.encode().unwrap_or_default()
    };

    (api_ast, encoded_bytes)
}
