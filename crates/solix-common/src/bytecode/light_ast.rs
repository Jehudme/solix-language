//! Versioned compact binary Light-AST representation of a compiled binary's public API.
//!
//! Stored inside `.slxb` Section 7 (`exported_ast_bytes`) with magic `SLXAPI01`,
//! enabling zero-lex, zero-parse dependency ingestion, LSP symbol indexing, and
//! human-readable `solix info --api` rendering with fully-qualified symbol names.

#![forbid(unsafe_code)]

use crate::bytecode::manifest::{
    DeclarationModifier, ExportManifest, ExportedClass, ExportedParameter,
};
use crate::solver::{DependencyRequirement, DependencyVisibility};
use crate::types::{PrimitiveKind, Type};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// Binary magic header identifying a serialized `PublicApiAst` payload.
pub const PUBLIC_API_AST_MAGIC: &[u8; 8] = b"SLXAPI01";

/// Current schema version for `PublicApiAst`.
pub const PUBLIC_API_AST_VERSION: u16 = 1;

/// Structured, fully-qualified type reference used inside `PublicApiAst`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PublicTypeRef {
    /// Void return type.
    Void,
    /// Built-in primitive scalar or string type.
    Primitive(PrimitiveKind),
    /// Nominal class, interface, enum, or type alias using a fully-qualified symbol path.
    Named {
        /// Fully-qualified symbol name (e.g., `raylib::Vector3` or `solix::collections::List`).
        qualified_name: String,
        /// Generic type arguments.
        type_args: Vec<PublicTypeRef>,
    },
    /// Fixed-rank array type.
    Array {
        /// Element type.
        element: Box<PublicTypeRef>,
        /// Number of array dimensions (`1` for `T[]`, `2` for `T[][]`, etc.).
        dimensions: u8,
    },
    /// Tuple type `(T1, T2, ...)`.
    Tuple(Vec<PublicTypeRef>),
    /// Function pointer type `Ret(*)(Param1, Param2)`.
    FunctionPointer {
        /// Parameter types.
        params: Vec<PublicTypeRef>,
        /// Return type.
        return_type: Box<PublicTypeRef>,
    },
    /// Unbound generic type parameter (e.g., `T`).
    GenericParam(String),
    /// Inferred or dynamic placeholder.
    Inferred,
}

impl PublicTypeRef {
    /// Converts a resolved semantic `Type` into a `PublicTypeRef`.
    #[must_use]
    pub fn from_semantic_type(semantic_type: &Type) -> Self {
        match semantic_type {
            Type::Primitive(kind) => {
                if *kind == PrimitiveKind::Void {
                    Self::Void
                } else {
                    Self::Primitive(*kind)
                }
            }
            Type::Class {
                symbol_name,
                type_arguments,
            }
            | Type::Interface {
                symbol_name,
                type_arguments,
            } => Self::Named {
                qualified_name: symbol_name.clone(),
                type_args: type_arguments
                    .iter()
                    .map(Self::from_semantic_type)
                    .collect(),
            },
            Type::Enum { symbol_name } => Self::Named {
                qualified_name: symbol_name.clone(),
                type_args: Vec::new(),
            },
            Type::Alias { alias_name, .. } => Self::Named {
                qualified_name: alias_name.clone(),
                type_args: Vec::new(),
            },
            Type::Array {
                element_type,
                depth,
            } => Self::Array {
                element: Box::new(Self::from_semantic_type(element_type)),
                dimensions: u8::try_from(*depth).unwrap_or(u8::MAX),
            },
            Type::Tuple(elements) => {
                Self::Tuple(elements.iter().map(Self::from_semantic_type).collect())
            }
            Type::FunctionPointer {
                parameter_types,
                return_type,
            } => Self::FunctionPointer {
                params: parameter_types
                    .iter()
                    .map(Self::from_semantic_type)
                    .collect(),
                return_type: Box::new(Self::from_semantic_type(return_type)),
            },
            Type::GenericParameter { name, .. } => Self::GenericParam(name.clone()),
            Type::Unresolved(name) => Self::Named {
                qualified_name: name.clone(),
                type_args: Vec::new(),
            },
            Type::Null | Type::Error => Self::Inferred,
        }
    }

    /// Formats this type reference as Solix source syntax.
    #[must_use]
    pub fn to_solix_syntax(&self) -> String {
        match self {
            Self::Void => "void".to_string(),
            Self::Primitive(kind) => kind.keyword_name().to_string(),
            Self::Named {
                qualified_name,
                type_args,
            } => {
                if type_args.is_empty() {
                    qualified_name.clone()
                } else {
                    let args = type_args
                        .iter()
                        .map(Self::to_solix_syntax)
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!("{qualified_name}<{args}>")
                }
            }
            Self::Array {
                element,
                dimensions,
            } => {
                let mut rendered = element.to_solix_syntax();
                let count = usize::from((*dimensions).max(1));
                for _ in 0..count {
                    rendered.push_str("[]");
                }
                rendered
            }
            Self::Tuple(elements) => {
                let inner = elements
                    .iter()
                    .map(Self::to_solix_syntax)
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("({inner})")
            }
            Self::FunctionPointer {
                params,
                return_type,
            } => {
                let rendered_params = params
                    .iter()
                    .map(Self::to_solix_syntax)
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{}(*)({rendered_params})", return_type.to_solix_syntax())
            }
            Self::GenericParam(name) => name.clone(),
            Self::Inferred => "var".to_string(),
        }
    }

    /// Collects all root package prefixes (`pkg` from `pkg::...`) referenced in this type.
    pub fn collect_referenced_packages(&self, out: &mut Vec<String>) {
        match self {
            Self::Named {
                qualified_name,
                type_args,
            } => {
                if let Some((root_pkg, _)) = qualified_name.split_once("::") {
                    let trimmed = root_pkg.trim();
                    if !trimmed.is_empty() {
                        out.push(trimmed.to_string());
                    }
                }
                for arg in type_args {
                    arg.collect_referenced_packages(out);
                }
            }
            Self::Array { element, .. } => element.collect_referenced_packages(out),
            Self::Tuple(elements) => {
                for elem in elements {
                    elem.collect_referenced_packages(out);
                }
            }
            Self::FunctionPointer {
                params,
                return_type,
            } => {
                for param in params {
                    param.collect_referenced_packages(out);
                }
                return_type.collect_referenced_packages(out);
            }
            Self::Void | Self::Primitive(_) | Self::GenericParam(_) | Self::Inferred => {}
        }
    }
}

/// Generic type parameter declaration inside `PublicApiAst`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicGenericParam {
    /// Generic parameter name (e.g., `T`).
    pub name: String,
    /// Optional interface/class constraint bounds.
    pub bounds: Vec<PublicTypeRef>,
    /// Whether this generic parameter is variadic (`T...`).
    #[serde(default)]
    pub is_variadic: bool,
}

/// Parameter declaration inside `PublicApiAst`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicParam {
    /// Parameter name.
    pub name: String,
    /// Parameter type.
    pub param_type: PublicTypeRef,
    /// Optional default value expression literal (`"0"`, `"true"`, `"null"`, `"\"abc\""`, etc.).
    pub default_value_literal: Option<String>,
    /// Whether this parameter is variadic (`T... args`).
    #[serde(default)]
    pub is_variadic: bool,
}

/// Class field declaration inside `PublicApiAst`.
///
/// Retains private/protected instance fields so downstream consumers compute
/// accurate `sizeof` and field offsets without exposing private methods.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicFieldDecl {
    /// Field identifier.
    pub name: String,
    /// Visibility and storage modifiers.
    pub modifiers: Vec<DeclarationModifier>,
    /// Field type.
    pub field_type: PublicTypeRef,
    /// Whether the field is compile-time constant.
    pub is_const: bool,
    /// Optional literal initializer for `const` fields.
    pub const_literal: Option<String>,
}

/// Pre-parsed AST body payload for generic or inline methods/functions/constructors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicBodyAst {
    /// Original byte offset of `source_slice` in the defining source file.
    pub base_offset: u32,
    /// Exact source substring covering the body (and optional `: super(...)` args).
    pub source_slice: String,
    /// Bincode-serialized `BlockStatement` AST node.
    pub serialized_block: Vec<u8>,
    /// Optional bincode-serialized `Vec<Expression>` for constructor `: super(...)` arguments.
    #[serde(default)]
    pub serialized_super_args: Vec<u8>,
}

/// Class or interface method declaration inside `PublicApiAst`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicMethodDecl {
    /// Method identifier (or operator/ctor/dtor name).
    pub name: String,
    /// Visibility and dispatch modifiers.
    pub modifiers: Vec<DeclarationModifier>,
    /// Generic type parameters on the method.
    pub generic_params: Vec<PublicGenericParam>,
    /// Method parameters.
    pub params: Vec<PublicParam>,
    /// Return type.
    pub return_type: PublicTypeRef,
    /// Whether this is a constructor.
    pub is_constructor: bool,
    /// Whether this is a destructor.
    pub is_destructor: bool,
    /// Whether this is an operator overload.
    pub is_operator: bool,
    /// Optional overloaded operator symbol (e.g., `+`, `==`).
    pub operator_symbol: Option<String>,
    /// Whether this is a native FFI method.
    pub is_native: bool,
    /// Preserved AST body for generic or inline methods/constructors.
    #[serde(default)]
    pub body_ast: Option<PublicBodyAst>,
}

/// Public class declaration inside `PublicApiAst`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicClassDecl {
    /// Fully-qualified class symbol (e.g., `solix::io::Console`).
    pub qualified_name: String,
    /// Unqualified class name (e.g., `Console`).
    pub simple_name: String,
    /// Dot-separated namespace path (e.g., `solix.io`).
    pub namespace: String,
    /// Class modifiers.
    pub modifiers: Vec<DeclarationModifier>,
    /// Generic type parameters.
    pub generic_params: Vec<PublicGenericParam>,
    /// Optional superclass type.
    pub base_class: Option<PublicTypeRef>,
    /// Implemented interfaces.
    pub interfaces: Vec<PublicTypeRef>,
    /// Instance and public static fields.
    pub fields: Vec<PublicFieldDecl>,
    /// Exported public methods, constructors, destructors, and operators.
    pub methods: Vec<PublicMethodDecl>,
    /// Whether this declaration is emitted as an external stub (`extern`).
    pub is_extern: bool,
}

/// Public interface declaration inside `PublicApiAst`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicInterfaceDecl {
    /// Fully-qualified interface symbol.
    pub qualified_name: String,
    /// Unqualified interface name.
    pub simple_name: String,
    /// Dot-separated namespace path.
    pub namespace: String,
    /// Interface modifiers.
    pub modifiers: Vec<DeclarationModifier>,
    /// Generic type parameters.
    pub generic_params: Vec<PublicGenericParam>,
    /// Extended super-interfaces.
    pub super_interfaces: Vec<PublicTypeRef>,
    /// Interface method signatures.
    pub methods: Vec<PublicMethodDecl>,
}

/// Enum variant inside `PublicApiAst`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicEnumVariant {
    /// Variant identifier.
    pub name: String,
    /// Optional explicit integer discriminant.
    pub discriminant: Option<i64>,
}

/// Public enum declaration inside `PublicApiAst`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicEnumDecl {
    /// Fully-qualified enum symbol.
    pub qualified_name: String,
    /// Unqualified enum name.
    pub simple_name: String,
    /// Dot-separated namespace path.
    pub namespace: String,
    /// Enum modifiers.
    pub modifiers: Vec<DeclarationModifier>,
    /// Enum variants.
    pub variants: Vec<PublicEnumVariant>,
}

/// Public top-level function declaration inside `PublicApiAst`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicFunctionDecl {
    /// Fully-qualified function symbol.
    pub qualified_name: String,
    /// Unqualified function name.
    pub simple_name: String,
    /// Dot-separated namespace path.
    pub namespace: String,
    /// Function modifiers.
    pub modifiers: Vec<DeclarationModifier>,
    /// Generic type parameters.
    pub generic_params: Vec<PublicGenericParam>,
    /// Function parameters.
    pub params: Vec<PublicParam>,
    /// Return type.
    pub return_type: PublicTypeRef,
    /// Whether this is a native FFI function.
    pub is_native: bool,
    /// Preserved AST body for generic or inline top-level functions.
    #[serde(default)]
    pub body_ast: Option<PublicBodyAst>,
}

/// Public top-level static/const declaration inside `PublicApiAst`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicStaticDecl {
    /// Fully-qualified static variable symbol.
    pub qualified_name: String,
    /// Unqualified variable name.
    pub simple_name: String,
    /// Dot-separated namespace path.
    pub namespace: String,
    /// Visibility and storage modifiers.
    pub modifiers: Vec<DeclarationModifier>,
    /// Variable type.
    pub var_type: PublicTypeRef,
    /// Whether this is a compile-time `const`.
    pub is_const: bool,
    /// Optional literal initializer for `const`.
    pub const_literal: Option<String>,
}

/// Public type alias declaration inside `PublicApiAst`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicTypeAliasDecl {
    /// Fully-qualified alias symbol.
    pub qualified_name: String,
    /// Unqualified alias name.
    pub simple_name: String,
    /// Dot-separated namespace path.
    pub namespace: String,
    /// Visibility modifiers.
    pub modifiers: Vec<DeclarationModifier>,
    /// Generic type parameters.
    pub generic_params: Vec<PublicGenericParam>,
    /// Underlying aliased type.
    pub target_type: PublicTypeRef,
}

/// Uninstantiated generic template item retained for downstream monomorphization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicGenericTemplateDecl {
    /// Fully-qualified template name.
    pub qualified_name: String,
    /// Unqualified template name.
    pub simple_name: String,
    /// Dot-separated namespace path.
    pub namespace: String,
    /// Generic parameter names.
    pub parameter_names: Vec<String>,
    /// Raw template source code for monomorphization / inspection.
    pub template_source: String,
    /// Bincode-serialized `Declaration` AST node for zero-lex, zero-parse monomorphizer injection.
    #[serde(default)]
    pub serialized_declaration: Vec<u8>,
}

/// Single exported item in a `PublicApiAst`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PublicApiItem {
    /// Exported public class.
    Class(PublicClassDecl),
    /// Exported public interface.
    Interface(PublicInterfaceDecl),
    /// Exported public enum.
    Enum(PublicEnumDecl),
    /// Exported public top-level function.
    Function(PublicFunctionDecl),
    /// Exported public top-level static/const.
    Static(PublicStaticDecl),
    /// Exported public type alias.
    TypeAlias(PublicTypeAliasDecl),
    /// Uninstantiated generic template for downstream monomorphization.
    GenericTemplate(PublicGenericTemplateDecl),
}

impl PublicApiItem {
    /// Returns the `(namespace_dot_path, simple_name, qualified_name)` of this item.
    #[must_use]
    pub fn identity(&self) -> (&str, &str, &str) {
        match self {
            Self::Class(decl) => (&decl.namespace, &decl.simple_name, &decl.qualified_name),
            Self::Interface(decl) => (&decl.namespace, &decl.simple_name, &decl.qualified_name),
            Self::Enum(decl) => (&decl.namespace, &decl.simple_name, &decl.qualified_name),
            Self::Function(decl) => (&decl.namespace, &decl.simple_name, &decl.qualified_name),
            Self::Static(decl) => (&decl.namespace, &decl.simple_name, &decl.qualified_name),
            Self::TypeAlias(decl) => (&decl.namespace, &decl.simple_name, &decl.qualified_name),
            Self::GenericTemplate(decl) => {
                (&decl.namespace, &decl.simple_name, &decl.qualified_name)
            }
        }
    }
}

/// Versioned compact binary Light-AST describing all public APIs of a `.slxb` binary.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PublicApiAst {
    /// Binary schema version (`PUBLIC_API_AST_VERSION`).
    pub version: u16,
    /// Package name.
    pub package_name: String,
    /// Package semantic version.
    pub package_version: String,
    /// Package description.
    pub package_description: String,
    /// Transitive `public` dependencies referenced by exported signatures.
    #[serde(default)]
    pub public_dependencies: Vec<DependencyRequirement>,
    /// Exported public declarations and generic templates.
    pub items: Vec<PublicApiItem>,
}

impl PublicApiAst {
    /// Encodes this `PublicApiAst` with the `SLXAPI01` header into compact binary bytes.
    ///
    /// # Errors
    /// Returns a `bincode::Error` if serialization fails.
    pub fn encode(&self) -> Result<Vec<u8>, bincode::Error> {
        let payload = bincode::serialize(self)?;
        let mut output = Vec::with_capacity(PUBLIC_API_AST_MAGIC.len() + payload.len());
        output.extend_from_slice(PUBLIC_API_AST_MAGIC);
        output.extend_from_slice(&payload);
        Ok(output)
    }

    /// Decodes a `PublicApiAst` from `SLXAPI01` binary bytes.
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let payload = bytes.strip_prefix(PUBLIC_API_AST_MAGIC)?;
        let decoded: Self = bincode::deserialize(payload).ok()?;
        if decoded.version != PUBLIC_API_AST_VERSION {
            return None;
        }
        Some(decoded)
    }

    /// Builds a `PublicApiAst` from an `ExportManifest` when `exported_ast_bytes` is absent
    /// (for example in synthetic test manifests).
    #[must_use]
    pub fn from_export_manifest(manifest: &ExportManifest) -> Self {
        let mut items = Vec::new();
        for exported_class in &manifest.exported_classes {
            if !exported_class
                .modifiers
                .contains(&DeclarationModifier::Public)
            {
                continue;
            }
            items.push(Self::item_from_exported_class(
                exported_class,
                &manifest.package_name,
            ));
        }
        for exported_enum in &manifest.exported_enums {
            if !exported_enum
                .modifiers
                .contains(&DeclarationModifier::Public)
            {
                continue;
            }
            let (namespace, simple_name) =
                split_qualified_identity(&exported_enum.name, &manifest.package_name);
            items.push(PublicApiItem::Enum(PublicEnumDecl {
                qualified_name: exported_enum.name.clone(),
                simple_name,
                namespace,
                modifiers: exported_enum.modifiers.clone(),
                variants: exported_enum
                    .variants
                    .iter()
                    .map(|(variant_name, discriminant)| PublicEnumVariant {
                        name: variant_name.clone(),
                        discriminant: *discriminant,
                    })
                    .collect(),
            }));
        }
        for exported_fn in &manifest.exported_functions {
            if !exported_fn.modifiers.contains(&DeclarationModifier::Public) {
                continue;
            }
            let (namespace, simple_name) =
                split_qualified_identity(&exported_fn.symbol, &manifest.package_name);
            items.push(PublicApiItem::Function(PublicFunctionDecl {
                qualified_name: exported_fn.symbol.clone(),
                simple_name: if exported_fn.simple_name.is_empty() {
                    simple_name
                } else {
                    exported_fn.simple_name.clone()
                },
                namespace,
                modifiers: exported_fn.modifiers.clone(),
                generic_params: Vec::new(),
                params: exported_fn
                    .parameters
                    .iter()
                    .map(public_param_from_exported)
                    .collect(),
                return_type: PublicTypeRef::from_semantic_type(&exported_fn.return_type),
                is_native: false,
                body_ast: None,
            }));
        }
        for exported_static in &manifest.exported_statics {
            if !exported_static
                .modifiers
                .contains(&DeclarationModifier::Public)
            {
                continue;
            }
            let (namespace, simple_name) =
                split_qualified_identity(&exported_static.symbol, &manifest.package_name);
            items.push(PublicApiItem::Static(PublicStaticDecl {
                qualified_name: exported_static.symbol.clone(),
                simple_name,
                namespace,
                modifiers: exported_static.modifiers.clone(),
                var_type: PublicTypeRef::from_semantic_type(&exported_static.var_type),
                is_const: exported_static
                    .modifiers
                    .contains(&DeclarationModifier::Const),
                const_literal: None,
            }));
        }
        for template in &manifest.generic_templates {
            let (namespace, simple_name) =
                split_qualified_identity(&template.name, &manifest.package_name);
            items.push(PublicApiItem::GenericTemplate(PublicGenericTemplateDecl {
                qualified_name: template.name.clone(),
                simple_name,
                namespace,
                parameter_names: template.parameter_names.clone(),
                template_source: template.template_source.clone(),
                serialized_declaration: Vec::new(),
            }));
        }

        Self {
            version: PUBLIC_API_AST_VERSION,
            package_name: manifest.package_name.clone(),
            package_version: manifest.package_version.clone(),
            package_description: manifest.package_description.clone(),
            public_dependencies: manifest
                .dependencies
                .iter()
                .filter(|dep| dep.visibility == DependencyVisibility::Public)
                .cloned()
                .collect(),
            items,
        }
    }

    fn item_from_exported_class(
        exported_class: &ExportedClass,
        package_name: &str,
    ) -> PublicApiItem {
        let (namespace, simple_name) =
            split_qualified_identity(&exported_class.symbol, package_name);
        let resolved_simple = if exported_class.name.is_empty() {
            simple_name
        } else {
            exported_class.name.clone()
        };
        let methods = exported_class
            .methods
            .iter()
            .filter(|method| {
                method.is_constructor
                    || method.is_destructor
                    || method.modifiers.contains(&DeclarationModifier::Public)
            })
            .map(|method| PublicMethodDecl {
                name: method.simple_name.clone(),
                modifiers: method.modifiers.clone(),
                generic_params: Vec::new(),
                params: method
                    .parameters
                    .iter()
                    .map(public_param_from_exported)
                    .collect(),
                return_type: PublicTypeRef::from_semantic_type(&method.return_type),
                is_constructor: method.is_constructor,
                is_destructor: method.is_destructor,
                is_operator: method.is_operator,
                operator_symbol: None,
                is_native: false,
                body_ast: None,
            })
            .collect();

        if exported_class.is_interface {
            PublicApiItem::Interface(PublicInterfaceDecl {
                qualified_name: exported_class.symbol.clone(),
                simple_name: resolved_simple,
                namespace,
                modifiers: exported_class.modifiers.clone(),
                generic_params: Vec::new(),
                super_interfaces: exported_class
                    .interfaces
                    .iter()
                    .map(|iface| PublicTypeRef::Named {
                        qualified_name: iface.clone(),
                        type_args: Vec::new(),
                    })
                    .collect(),
                methods,
            })
        } else {
            let fields = exported_class
                .fields
                .iter()
                .map(|field| PublicFieldDecl {
                    name: field.name.clone(),
                    modifiers: field.modifiers.clone(),
                    field_type: PublicTypeRef::from_semantic_type(&field.field_type),
                    is_const: field.modifiers.contains(&DeclarationModifier::Const),
                    const_literal: None,
                })
                .collect();
            PublicApiItem::Class(PublicClassDecl {
                qualified_name: exported_class.symbol.clone(),
                simple_name: resolved_simple,
                namespace,
                modifiers: exported_class.modifiers.clone(),
                generic_params: Vec::new(),
                base_class: exported_class
                    .base_class
                    .as_ref()
                    .map(|base| PublicTypeRef::Named {
                        qualified_name: base.clone(),
                        type_args: Vec::new(),
                    }),
                interfaces: exported_class
                    .interfaces
                    .iter()
                    .map(|iface| PublicTypeRef::Named {
                        qualified_name: iface.clone(),
                        type_args: Vec::new(),
                    })
                    .collect(),
                fields,
                methods,
                is_extern: true,
            })
        }
    }

    /// Renders a human-readable Solix signature summary from this binary Light-AST
    /// for CLI inspection (`solix info --api`). Not used for compiler ingestion.
    #[must_use]
    pub fn render_api_signature_summary(&self) -> String {
        let mut out = String::new();
        let pkg = if self.package_name.is_empty() {
            "module"
        } else {
            &self.package_name
        };
        let ver = if self.package_version.is_empty() {
            "0.1.0"
        } else {
            &self.package_version
        };
        let _ = writeln!(out, "// Solix Public API ({pkg} v{ver})");
        if !self.package_description.is_empty() {
            let _ = writeln!(out, "// {}", self.package_description);
        }
        if !self.public_dependencies.is_empty() {
            let deps = self
                .public_dependencies
                .iter()
                .map(|dep| format!("{}@{}", dep.name, dep.version))
                .collect::<Vec<_>>()
                .join(", ");
            let _ = writeln!(out, "// Public Re-exports: {deps}");
        }
        out.push('\n');

        for item in &self.items {
            match item {
                PublicApiItem::Class(decl) => {
                    let mods = format_modifiers(&decl.modifiers);
                    let generics = format_generic_params(&decl.generic_params);
                    let _ = write!(out, "{mods}class {}{generics}", decl.qualified_name);
                    if let Some(base) = &decl.base_class {
                        let _ = write!(out, " extends {}", base.to_solix_syntax());
                    }
                    if !decl.interfaces.is_empty() {
                        let ifaces = decl
                            .interfaces
                            .iter()
                            .map(PublicTypeRef::to_solix_syntax)
                            .collect::<Vec<_>>()
                            .join(", ");
                        let _ = write!(out, " implements {ifaces}");
                    }
                    out.push_str(" {\n");
                    for field in &decl.fields {
                        let fmods = format_modifiers(&field.modifiers);
                        let const_kw = if field.is_const
                            && !field.modifiers.contains(&DeclarationModifier::Const)
                        {
                            "const "
                        } else {
                            ""
                        };
                        let _ = writeln!(
                            out,
                            "    {fmods}{const_kw}{} {};",
                            field.field_type.to_solix_syntax(),
                            field.name
                        );
                    }
                    for method in &decl.methods {
                        render_method_line(&mut out, method, &decl.simple_name);
                    }
                    out.push_str("}\n\n");
                }
                PublicApiItem::Interface(decl) => {
                    let mods = format_modifiers(&decl.modifiers);
                    let generics = format_generic_params(&decl.generic_params);
                    let _ = write!(out, "{mods}interface {}{generics}", decl.qualified_name);
                    if !decl.super_interfaces.is_empty() {
                        let supers = decl
                            .super_interfaces
                            .iter()
                            .map(PublicTypeRef::to_solix_syntax)
                            .collect::<Vec<_>>()
                            .join(", ");
                        let _ = write!(out, " extends {supers}");
                    }
                    out.push_str(" {\n");
                    for method in &decl.methods {
                        render_method_line(&mut out, method, &decl.simple_name);
                    }
                    out.push_str("}\n\n");
                }
                PublicApiItem::Enum(decl) => {
                    let mods = format_modifiers(&decl.modifiers);
                    let _ = writeln!(out, "{mods}enum {} {{", decl.qualified_name);
                    for variant in &decl.variants {
                        if let Some(discriminant) = variant.discriminant {
                            let _ = writeln!(out, "    {} = {discriminant},", variant.name);
                        } else {
                            let _ = writeln!(out, "    {},", variant.name);
                        }
                    }
                    out.push_str("}\n\n");
                }
                PublicApiItem::Function(decl) => {
                    let mods = format_modifiers(&decl.modifiers);
                    let generics = format_generic_params(&decl.generic_params);
                    let params = format_params(&decl.params);
                    let _ = writeln!(
                        out,
                        "{mods}{} {}{generics}({params});",
                        decl.return_type.to_solix_syntax(),
                        decl.qualified_name
                    );
                }
                PublicApiItem::Static(decl) => {
                    let mods = format_modifiers(&decl.modifiers);
                    let const_kw =
                        if decl.is_const && !decl.modifiers.contains(&DeclarationModifier::Const) {
                            "const "
                        } else {
                            ""
                        };
                    let _ = writeln!(
                        out,
                        "{mods}{const_kw}{} {};",
                        decl.var_type.to_solix_syntax(),
                        decl.qualified_name
                    );
                }
                PublicApiItem::TypeAlias(decl) => {
                    let mods = format_modifiers(&decl.modifiers);
                    let generics = format_generic_params(&decl.generic_params);
                    let _ = writeln!(
                        out,
                        "{mods}type {}{generics} = {};",
                        decl.qualified_name,
                        decl.target_type.to_solix_syntax()
                    );
                }
                PublicApiItem::GenericTemplate(decl) => {
                    out.push_str(&decl.template_source);
                    if !decl.template_source.ends_with('\n') {
                        out.push('\n');
                    }
                    out.push('\n');
                }
            }
        }
        out
    }
}

fn public_param_from_exported(param: &ExportedParameter) -> PublicParam {
    PublicParam {
        name: param.name.clone(),
        param_type: PublicTypeRef::from_semantic_type(&param.param_type),
        default_value_literal: param.default_value.clone(),
        is_variadic: false,
    }
}

fn split_qualified_identity(symbol: &str, fallback_package: &str) -> (String, String) {
    if let Some((ns_part, simple)) = symbol.rsplit_once("::") {
        (ns_part.replace("::", "."), simple.to_string())
    } else {
        (fallback_package.replace("::", "."), symbol.to_string())
    }
}

fn format_modifiers(modifiers: &[DeclarationModifier]) -> String {
    let parts: Vec<&str> = modifiers.iter().map(|modifier| modifier.as_str()).collect();
    if parts.is_empty() {
        String::new()
    } else {
        format!("{} ", parts.join(" "))
    }
}

fn format_generic_params(params: &[PublicGenericParam]) -> String {
    if params.is_empty() {
        return String::new();
    }
    let rendered = params
        .iter()
        .map(|param| {
            if param.bounds.is_empty() {
                param.name.clone()
            } else {
                let bounds = param
                    .bounds
                    .iter()
                    .map(PublicTypeRef::to_solix_syntax)
                    .collect::<Vec<_>>()
                    .join(" + ");
                format!("{}: {bounds}", param.name)
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!("<{rendered}>")
}

fn format_params(params: &[PublicParam]) -> String {
    params
        .iter()
        .map(|param| {
            let base = format!("{} {}", param.param_type.to_solix_syntax(), param.name);
            if let Some(default_val) = &param.default_value_literal {
                format!("{base} = {default_val}")
            } else {
                base
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn render_method_line(out: &mut String, method: &PublicMethodDecl, class_simple_name: &str) {
    let mods = format_modifiers(&method.modifiers);
    let generics = format_generic_params(&method.generic_params);
    let params = format_params(&method.params);
    if method.is_constructor {
        let _ = writeln!(out, "    {mods}{class_simple_name}({params});");
    } else if method.is_destructor {
        let _ = writeln!(out, "    ~{class_simple_name}();");
    } else if method.is_operator {
        let op_sym = method.operator_symbol.as_deref().unwrap_or(&method.name);
        let _ = writeln!(
            out,
            "    {mods}{} operator {op_sym}({params});",
            method.return_type.to_solix_syntax()
        );
    } else {
        let _ = writeln!(
            out,
            "    {mods}{} {}{generics}({params});",
            method.return_type.to_solix_syntax(),
            method.name
        );
    }
}
