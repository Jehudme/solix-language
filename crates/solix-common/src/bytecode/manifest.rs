//! Export manifest and API reflection models for dynamic linking and self-describing binaries.

#![forbid(unsafe_code)]

use crate::bytecode::binary::BinaryProgram;
use crate::types::Type;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Explicit compilation target kind recorded on profiles, SLXB binaries, and packages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TargetKind {
    /// Standalone runnable executable application (`kind: executable`).
    #[default]
    Executable,
    /// Reusable importable library module (`kind: library`), optionally runnable.
    Library,
}

impl TargetKind {
    /// Canonical lowercase name used in manifests, CLI flags, and diagnostics.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Executable => "executable",
            Self::Library => "library",
        }
    }

    /// Parses a target kind string (`executable` or `library`, case-insensitive).
    #[must_use]
    pub fn parse_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "executable" | "exe" | "bin" => Some(Self::Executable),
            "library" | "lib" => Some(Self::Library),
            _ => None,
        }
    }
}

impl fmt::Display for TargetKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Declaration modifiers attached to exported classes, methods, fields, and static variables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DeclarationModifier {
    Public,
    Protected,
    Private,
    Static,
    Const,
    Virtual,
    Override,
    Abstract,
    Weak,
    Inline,
    Extern,
    Final,
}

impl DeclarationModifier {
    /// Returns the canonical Solix keyword string for this modifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Protected => "protected",
            Self::Private => "private",
            Self::Static => "static",
            Self::Const => "const",
            Self::Virtual => "virtual",
            Self::Override => "override",
            Self::Abstract => "abstract",
            Self::Weak => "weak",
            Self::Inline => "inline",
            Self::Extern => "extern",
            Self::Final => "final",
        }
    }
}

/// Metadata describing a formal parameter of an exported function or method.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedParameter {
    /// Identifier name of the parameter.
    pub name: String,
    /// Canonical semantic type of the parameter.
    pub param_type: Type,
    /// Optional default-argument expression text preserved from the declaration.
    pub default_value: Option<String>,
    /// Serialized attribute annotations attached to this parameter.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attributes: Vec<crate::bytecode::attributes::AttributeRecord>,
}

/// Metadata describing an exported function, method, constructor, or destructor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedFunction {
    /// Fully-qualified mangled symbol (e.g. `"Math::add/2"`, `"Point::constructor/2"`).
    pub symbol: String,
    /// Unmangled simple name (e.g. `"add"`, `"constructor"`, `"destructor"`).
    pub simple_name: String,
    /// Access control and behavior modifiers.
    pub modifiers: Vec<DeclarationModifier>,
    /// Formal parameters in declaration order.
    pub parameters: Vec<ExportedParameter>,
    /// Return type of the function or method.
    pub return_type: Type,
    /// Whether this function is a constructor.
    pub is_constructor: bool,
    /// Whether this function is a destructor.
    pub is_destructor: bool,
    /// Whether this function is an operator overload.
    #[serde(default)]
    pub is_operator: bool,
    /// Serialized attribute annotations attached to this function or method.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attributes: Vec<crate::bytecode::attributes::AttributeRecord>,
}

/// Metadata describing an exported static global variable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedStatic {
    /// Fully qualified global symbol name (e.g. `"Math::PI"`).
    pub symbol: String,
    /// Unmangled identifier name.
    pub name: String,
    /// Semantic type of the static variable.
    pub var_type: Type,
    /// Modifiers applied to the variable declaration.
    pub modifiers: Vec<DeclarationModifier>,
    /// Module-local static memory slot index.
    pub slot: u32,
}

/// Metadata describing an exported instance field of a class.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedField {
    /// Field identifier name.
    pub name: String,
    /// Semantic type of the field.
    pub field_type: Type,
    /// Modifiers applied to the field.
    pub modifiers: Vec<DeclarationModifier>,
    /// Byte offset within the class heap object layout.
    pub offset: usize,
    /// Serialized attribute annotations attached to this field.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attributes: Vec<crate::bytecode::attributes::AttributeRecord>,
}

/// Metadata describing an exported enumeration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedEnum {
    /// Identifier name of the enum.
    pub name: String,
    /// Declaration modifiers applied to the enum.
    pub modifiers: Vec<DeclarationModifier>,
    /// Enumeration variants with optional explicit integer discriminator values.
    pub variants: Vec<(String, Option<i64>)>,
    /// Serialized attribute annotations attached to this enum.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attributes: Vec<crate::bytecode::attributes::AttributeRecord>,
}

/// Metadata describing an exported nominal class or interface.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedClass {
    /// Fully qualified symbol name (e.g. `"std::collections::List"`).
    pub symbol: String,
    /// Unqualified class name.
    pub name: String,
    /// Class-level modifiers.
    pub modifiers: Vec<DeclarationModifier>,
    /// Whether this type is an interface.
    pub is_interface: bool,
    /// Fully qualified base class symbol if inherited.
    pub base_class: Option<String>,
    /// List of implemented interface symbols.
    pub interfaces: Vec<String>,
    /// Generic type parameter names (e.g. `["T", "U"]`).
    pub generic_parameters: Vec<String>,
    /// Exported public/protected instance fields.
    pub fields: Vec<ExportedField>,
    /// Exported member methods, constructors, and destructors.
    pub methods: Vec<ExportedFunction>,
    /// Serialized attribute annotations attached to this class or interface.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attributes: Vec<crate::bytecode::attributes::AttributeRecord>,
}

/// Metadata containing uninstantiated generic template class or function source code.
/// This enables downstream consumers to monomorphize new concrete specializations (e.g., `Box<MyType>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedGenericTemplate {
    /// Template identifier name (e.g. `"Box"`).
    pub name: String,
    /// Generic type parameter names.
    pub parameter_names: Vec<String>,
    /// Raw Solix template source code for monomorphization.
    pub template_source: String,
}

/// Complete export manifest describing all public APIs and generic templates of a compiled binary.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ExportManifest {
    /// Package or library name.
    pub package_name: String,
    /// Package semantic version string.
    pub package_version: String,
    /// Human-readable package description.
    pub package_description: String,
    /// Build profile recorded during compilation ("debug", "release", or "test").
    #[serde(default)]
    pub build_profile: String,
    /// Cryptographic SHA-256 digests of bundled native shared libraries.
    #[serde(default)]
    pub native_library_checksums: std::collections::HashMap<String, String>,
    /// Explicit package dependencies recorded during compilation.
    #[serde(default)]
    pub dependencies: Vec<crate::solver::DependencyRequirement>,
    /// Declared dynamic shared library dependencies required by this binary.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dynamic_libraries: Vec<String>,
    /// Exported nominal classes and interfaces.
    pub exported_classes: Vec<ExportedClass>,
    /// Exported nominal enumerations.
    #[serde(default)]
    pub exported_enums: Vec<ExportedEnum>,
    /// Exported top-level functions.
    pub exported_functions: Vec<ExportedFunction>,
    /// Exported static variables.
    pub exported_statics: Vec<ExportedStatic>,
    /// Uninstantiated generic templates for downstream monomorphization.
    pub generic_templates: Vec<ExportedGenericTemplate>,
    /// Canonical source file paths indexed by `source_id`.
    #[serde(default)]
    pub source_files: Vec<String>,
    /// Versioned compact binary Light-AST (`SLXAPI01`) bytes for zero-lex, zero-parse
    /// dependency ingestion, LSP indexing, and `solix info --api` rendering.
    /// Skipped from JSON serialization in favour of BinaryProgram Section 7.
    #[serde(default, skip_serializing)]
    pub exported_ast_bytes: Vec<u8>,
    /// Optional default entrypoint symbol embedded in the binary manifest.
    #[serde(default)]
    pub entry_point: Option<String>,
    /// Explicit compilation target kind recorded in the export manifest.
    #[serde(default)]
    pub target_kind: TargetKind,
}

impl ExportManifest {
    /// Decodes the embedded binary Light-AST (`PublicApiAst`) from `exported_ast_bytes`,
    /// falling back to `PublicApiAst::from_export_manifest(self)` when empty.
    #[must_use]
    pub fn resolve_public_api_ast(&self) -> crate::bytecode::light_ast::PublicApiAst {
        if let Some(decoded) =
            crate::bytecode::light_ast::PublicApiAst::decode(&self.exported_ast_bytes)
        {
            return decoded;
        }
        crate::bytecode::light_ast::PublicApiAst::from_export_manifest(self)
    }
}

/// Extracts the public API manifest from a compiled binary program as a formatted JSON string.
///
/// # Errors
/// Returns `serde_json::Error` if serialization fails.
pub fn extract_api_manifest(binary: &BinaryProgram) -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(&binary.export_manifest)
}
