//! Attribute annotation resolution, constant expression evaluation, and semantic validation.

#![forbid(unsafe_code)]

use crate::BindingError;
use crate::phases::binder::layout::ClassLayout;
use crate::phases::binder::monomorphizer::satisfies_builtin_marker_bound;
use crate::phases::binder::symbols::{SymbolId, SymbolTable};
use crate::phases::binder::type_resolver::resolve_type_annotation;
use crate::phases::lexing::{Span, TokenKind};
use crate::phases::parser::statements::ProgramAst;
use crate::phases::parser::statements::declarations::{
    AttributeAnnotation, ClassDeclaration, ClassMember, Declaration, EnumDeclaration, Modifier,
    Parameter,
};
use crate::phases::parser::statements::expressions::{Expression, LiteralValue};
use crate::phases::parser::statements::types::TypeAnnotation;
use solix_common::bytecode::{AttributeRecord, AttributeRetention, AttributeValue};
use solix_common::{PrimitiveKind, Type};
use std::collections::{HashMap, HashSet};

/// Fully qualified symbol name of the core marker base class.
pub const ATTRIBUTE_BASE_FQN: &str = "solix::core::Attribute";
/// Fully qualified symbol name of the `@Retention` meta-attribute.
pub const RETENTION_ATTR_FQN: &str = "solix::core::Retention";
/// Fully qualified symbol name of the `@Target` meta-attribute.
pub const TARGET_ATTR_FQN: &str = "solix::core::Target";
/// Fully qualified symbol name of the `@Repeatable` meta-attribute.
pub const REPEATABLE_ATTR_FQN: &str = "solix::core::Repeatable";
/// Fully qualified symbol name of the `@Requires` meta-attribute.
pub const REQUIRES_ATTR_FQN: &str = "solix::core::Requires";
/// Fully qualified symbol name of the `@ConflictsWith` meta-attribute.
pub const CONFLICTS_WITH_ATTR_FQN: &str = "solix::core::ConflictsWith";
/// Fully qualified symbol name of the `@Keep` attribute.
pub const KEEP_ATTR_FQN: &str = "solix::core::Keep";
/// Fully qualified symbol name of the `@Inline` attribute.
pub const INLINE_ATTR_FQN: &str = "solix::core::Inline";
/// Fully qualified symbol name of the `@Jit` attribute.
pub const JIT_ATTR_FQN: &str = "solix::core::Jit";
/// Fully qualified symbol name of the `@EntryPoint` attribute.
pub const ENTRY_POINT_ATTR_FQN: &str = "solix::core::EntryPoint";

/// Extracts the `priority` value if `records` contains `@EntryPoint`.
#[must_use]
pub fn extract_entry_point_priority(records: &[AttributeRecord]) -> Option<i32> {
    records
        .iter()
        .find(|rec| rec.attr_symbol == ENTRY_POINT_ATTR_FQN)
        .map(|rec| match rec.field("priority") {
            Some(AttributeValue::Int(val)) => i32::try_from(*val).unwrap_or(0),
            _ => 0,
        })
}

/// Validates that an entry-point method/function matches the CLI runtime contract (`E0353`).
pub fn validate_entry_point_method(
    method: &crate::phases::parser::statements::declarations::MethodDeclaration,
    is_class_member: bool,
    symbol: &str,
    source_id: u16,
    source_text: &str,
    symbol_table: &SymbolTable,
    errors: &mut Vec<(u16, BindingError)>,
) {
    if !method.modifiers.contains(&Modifier::Public) {
        errors.push((
            source_id,
            BindingError::InvalidEntryPointSignature {
                symbol: symbol.to_string(),
                reason: "entry point must have 'public' visibility".to_string(),
                span: method.name_span.to_source_span(),
            },
        ));
        return;
    }
    if is_class_member && !method.modifiers.contains(&Modifier::Static) {
        errors.push((
            source_id,
            BindingError::InvalidEntryPointSignature {
                symbol: symbol.to_string(),
                reason: "class method entry point must be 'static'".to_string(),
                span: method.name_span.to_source_span(),
            },
        ));
        return;
    }
    let ret_ty = resolve_type_annotation(source_id, source_text, &method.return_type, symbol_table);
    let ret_ok = matches!(
        ret_ty.unwrap_alias(),
        Type::Primitive(PrimitiveKind::Int32 | PrimitiveKind::Void)
    );
    if !ret_ok {
        errors.push((
            source_id,
            BindingError::InvalidEntryPointSignature {
                symbol: symbol.to_string(),
                reason: format!("return type must be 'int32' or 'void', found '{ret_ty}'"),
                span: method.return_type.span().to_source_span(),
            },
        ));
        return;
    }
    if method.parameters.len() > 1 {
        errors.push((
            source_id,
            BindingError::InvalidEntryPointSignature {
                symbol: symbol.to_string(),
                reason: "entry point must accept () or a single 'string[]' / 'char[]' / 'char[][]' parameter".to_string(),
                span: method.name_span.to_source_span(),
            },
        ));
        return;
    }
    if let Some(param) = method.parameters.first() {
        let param_ty =
            resolve_type_annotation(source_id, source_text, &param.param_type, symbol_table);
        let unwrapped = param_ty.unwrap_alias();
        let param_ok = match unwrapped {
            Type::Array {
                element_type,
                depth: 1,
            } => match element_type.unwrap_alias() {
                Type::Primitive(PrimitiveKind::Char) => true,
                Type::Class { symbol_name, .. } => {
                    symbol_name == "string"
                        || symbol_name == "std.string"
                        || symbol_name == "std::string"
                }
                _ => false,
            },
            Type::Array {
                element_type,
                depth: 2,
            } => matches!(
                element_type.unwrap_alias(),
                Type::Primitive(PrimitiveKind::Char)
            ),
            _ => false,
        };
        if !param_ok {
            errors.push((
                source_id,
                BindingError::InvalidEntryPointSignature {
                    symbol: symbol.to_string(),
                    reason: format!(
                        "parameter type must be 'string[]', 'char[]', or 'char[][]', found '{param_ty}'"
                    ),
                    span: param.param_type.span().to_source_span(),
                },
            ));
        }
    }
}

/// Computes `.slxb` `ATTR_FLAG_*` bits from resolved attribute records (method/decl overrides class).
#[must_use]
pub fn compute_attr_flags(records: &[AttributeRecord]) -> u32 {
    use solix_common::bytecode::{
        ATTR_FLAG_FORCE_JIT, ATTR_FLAG_INLINE, ATTR_FLAG_KEEP, ATTR_FLAG_NO_INLINE,
        ATTR_FLAG_NO_JIT,
    };
    let mut flags = 0u32;
    for rec in records {
        match rec.attr_symbol.as_str() {
            KEEP_ATTR_FQN => flags |= ATTR_FLAG_KEEP,
            INLINE_ATTR_FQN => {
                flags &= !(ATTR_FLAG_INLINE | ATTR_FLAG_NO_INLINE);
                if let Some(AttributeValue::Enum { value: 2, .. }) = rec.field("mode") {
                    flags |= ATTR_FLAG_NO_INLINE;
                } else {
                    flags |= ATTR_FLAG_INLINE;
                }
            }
            JIT_ATTR_FQN => {
                flags &= !(ATTR_FLAG_FORCE_JIT | ATTR_FLAG_NO_JIT);
                match rec.field("mode") {
                    Some(AttributeValue::Enum { value: 0, .. }) => flags |= ATTR_FLAG_NO_JIT,
                    Some(AttributeValue::Enum { value: 2, .. }) => flags |= ATTR_FLAG_FORCE_JIT,
                    _ => {}
                }
            }
            _ => {}
        }
    }
    flags
}

/// Extracts an optional compile-time `JitMode` recommendation from resolved attribute records.
#[must_use]
pub fn extract_jit_mode_hint(records: &[AttributeRecord]) -> Option<solix_common::JitMode> {
    let mut hint = None;
    for rec in records {
        if rec.attr_symbol == JIT_ATTR_FQN {
            hint = match rec.field("mode") {
                Some(AttributeValue::Enum { value: 0, .. }) => Some(solix_common::JitMode::Off),
                Some(AttributeValue::Enum { value: 2, .. }) => Some(solix_common::JitMode::Eager),
                Some(AttributeValue::Enum { value: 1, .. }) => Some(solix_common::JitMode::Tiered),
                _ => None,
            };
        }
    }
    hint
}

/// Extracts an optional `@Inline` override (`Some(true)` = force on, `Some(false)` = force off).
#[must_use]
pub fn extract_inline_hint(records: &[AttributeRecord]) -> Option<bool> {
    let mut hint = None;
    for rec in records {
        if rec.attr_symbol == INLINE_ATTR_FQN {
            hint = match rec.field("mode") {
                Some(AttributeValue::Enum { value: 2, .. }) => Some(false),
                _ => Some(true),
            };
        }
    }
    hint
}

/// Target declaration kind matching `solix.core.AttributeTarget`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeclTargetKind {
    Any = 0,
    Class = 1,
    Interface = 2,
    Enum = 3,
    EnumVariant = 4,
    Field = 5,
    Method = 6,
    Constructor = 7,
    Destructor = 8,
    Operator = 9,
    Parameter = 10,
    Block = 11,
}

impl DeclTargetKind {
    /// Parses a target kind from the `solix.core.AttributeTarget` enum discriminant.
    #[must_use]
    pub const fn from_discriminant(value: i64) -> Option<Self> {
        match value {
            0 => Some(Self::Any),
            1 => Some(Self::Class),
            2 => Some(Self::Interface),
            3 => Some(Self::Enum),
            4 => Some(Self::EnumVariant),
            5 => Some(Self::Field),
            6 => Some(Self::Method),
            7 => Some(Self::Constructor),
            8 => Some(Self::Destructor),
            9 => Some(Self::Operator),
            10 => Some(Self::Parameter),
            11 => Some(Self::Block),
            _ => None,
        }
    }

    /// Returns a human-readable lowercase label for diagnostics.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Any => "ANY",
            Self::Class => "CLASS",
            Self::Interface => "INTERFACE",
            Self::Enum => "ENUM",
            Self::EnumVariant => "ENUM_VARIANT",
            Self::Field => "FIELD",
            Self::Method => "METHOD",
            Self::Constructor => "CONSTRUCTOR",
            Self::Destructor => "DESTRUCTOR",
            Self::Operator => "OPERATOR",
            Self::Parameter => "PARAMETER",
            Self::Block => "BLOCK",
        }
    }
}

/// Resolved attribute records produced during semantic binding.
#[derive(Debug, Clone, Default)]
pub struct ResolvedAttributeMap {
    /// Resolved attributes keyed by declaration [`SymbolId`].
    pub by_symbol: HashMap<SymbolId, Vec<AttributeRecord>>,
    /// Resolved built-in attribute flags keyed by declaration [`SymbolId`].
    pub flags_by_symbol: HashMap<SymbolId, u32>,
    /// Resolved attributes attached to enum variants keyed by `(enum_fqn, variant_name)`.
    pub by_enum_variant: HashMap<(String, String), Vec<AttributeRecord>>,
    /// Resolved attributes attached to parameters keyed by `(callable_symbol_id, param_index)`.
    pub by_parameter: HashMap<(SymbolId, u32), Vec<AttributeRecord>>,
    /// Resolved attributes keyed by `(source_id, declaration_span)` for emitter/export lookup.
    pub by_decl_span: HashMap<(u16, Span), Vec<AttributeRecord>>,
    /// Resolved attributes keyed by `(source_id, declaration_span)` for target declarations by FQN.
    pub by_class_fqn: HashMap<String, Vec<AttributeRecord>>,
    /// Resolved attributes keyed by `(class_or_pkg_fqn, field_name)` for class fields.
    pub by_field_fqn: HashMap<(String, String), Vec<AttributeRecord>>,
    /// Resolved attributes keyed by `enum_fqn` for enums.
    pub by_enum_fqn: HashMap<String, Vec<AttributeRecord>>,
    /// Resolved attributes keyed by `interface_fqn` for interfaces.
    pub by_interface_fqn: HashMap<String, Vec<AttributeRecord>>,
    /// Resolved attributes keyed by `(callable_fqn, param_index)` for parameters.
    pub by_param_fqn: HashMap<(String, u32), Vec<AttributeRecord>>,
    /// Resolved attributes keyed by callable FQN (methods, free functions, constructors, operators).
    pub by_method_fqn: HashMap<String, Vec<AttributeRecord>>,
    /// Resolved block attributes keyed by enclosing callable FQN as `(block_index, records)`.
    pub by_block_fqn: HashMap<String, Vec<(u32, Vec<AttributeRecord>)>>,
    /// Per-function block ordinal lookup keyed by `(source_id, block.span)` for bytecode emission.
    pub block_index_by_span: HashMap<(u16, Span), u32>,
}

/// Lookup context for constant enum resolution during attribute evaluation.
#[derive(Debug, Default)]
struct EnumConstIndex {
    /// `enum_fqn -> (variant_name -> discriminant)`
    by_fqn: HashMap<String, HashMap<String, i64>>,
    /// `short_name -> list of enum_fqns`
    by_short: HashMap<String, Vec<String>>,
}

impl EnumConstIndex {
    fn resolve(
        &self,
        enum_name: &str,
        variant_name: &str,
        file_package: &str,
    ) -> Option<AttributeValue> {
        let normalized = enum_name.replace('.', "::");
        if let Some(variants) = self.by_fqn.get(&normalized)
            && let Some(&disc) = variants.get(variant_name)
        {
            return Some(AttributeValue::Enum {
                type_symbol: normalized,
                variant_name: variant_name.to_string(),
                value: disc,
            });
        }
        if !file_package.is_empty() {
            let candidate = format!("{file_package}::{normalized}");
            if let Some(variants) = self.by_fqn.get(&candidate)
                && let Some(&disc) = variants.get(variant_name)
            {
                return Some(AttributeValue::Enum {
                    type_symbol: candidate,
                    variant_name: variant_name.to_string(),
                    value: disc,
                });
            }
        }
        let prelude_candidate = format!("solix::core::{normalized}");
        if let Some(variants) = self.by_fqn.get(&prelude_candidate)
            && let Some(&disc) = variants.get(variant_name)
        {
            return Some(AttributeValue::Enum {
                type_symbol: prelude_candidate,
                variant_name: variant_name.to_string(),
                value: disc,
            });
        }
        if let Some(fqns) = self.by_short.get(&normalized)
            && fqns.len() == 1
        {
            let fqn = &fqns[0];
            if let Some(variants) = self.by_fqn.get(fqn)
                && let Some(&disc) = variants.get(variant_name)
            {
                return Some(AttributeValue::Enum {
                    type_symbol: fqn.clone(),
                    variant_name: variant_name.to_string(),
                    value: disc,
                });
            }
        }
        None
    }
}

#[derive(Debug, Clone)]
struct AttrGenericParam {
    name: String,
    bounds: Vec<TypeAnnotation>,
}

#[derive(Debug, Clone)]
struct AttrFieldInfo {
    name: String,
    span: Span,
    field_type: Type,
    default_value: Option<AttributeValue>,
}

#[derive(Debug, Clone)]
struct AttrClassInfo {
    symbol_id: Option<SymbolId>,
    source_id: u16,
    file_package: String,
    fqn: String,
    short_name: String,
    decl_span: Span,
    is_abstract: bool,
    super_class_name: Option<String>,
    generic_params: Vec<AttrGenericParam>,
    fields: Vec<AttrFieldInfo>,
    raw_meta_attrs: Vec<AttributeAnnotation>,
}

#[derive(Debug, Clone)]
struct AttrClassMeta {
    retention: AttributeRetention,
    allowed_targets: Vec<DeclTargetKind>,
    repeat_min: i32,
    repeat_max: i32,
    requires: Vec<String>,
    conflicts_with: Vec<String>,
    flattened_meta_attrs: Vec<AttributeRecord>,
}

impl Default for AttrClassMeta {
    fn default() -> Self {
        Self {
            retention: AttributeRetention::Runtime,
            allowed_targets: vec![DeclTargetKind::Any],
            repeat_min: 0,
            repeat_max: 1,
            requires: Vec::new(),
            conflicts_with: Vec::new(),
            flattened_meta_attrs: Vec::new(),
        }
    }
}

fn span_text(source: &str, span: Span) -> &str {
    source
        .get(span.start as usize..span.end as usize)
        .unwrap_or("")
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

fn join_qualified(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_string()
    } else {
        format!("{prefix}::{name}")
    }
}

fn is_meta_attribute_fqn(fqn: &str) -> bool {
    matches!(
        fqn,
        RETENTION_ATTR_FQN
            | TARGET_ATTR_FQN
            | REPEATABLE_ATTR_FQN
            | REQUIRES_ATTR_FQN
            | CONFLICTS_WITH_ATTR_FQN
    )
}

fn is_int_primitive(kind: PrimitiveKind) -> bool {
    matches!(
        kind,
        PrimitiveKind::Int8
            | PrimitiveKind::Int16
            | PrimitiveKind::Int32
            | PrimitiveKind::Int64
            | PrimitiveKind::UInt8
            | PrimitiveKind::UInt16
            | PrimitiveKind::UInt32
            | PrimitiveKind::UInt64
    )
}

fn is_float_primitive(kind: PrimitiveKind) -> bool {
    matches!(kind, PrimitiveKind::Float32 | PrimitiveKind::Float64)
}

fn is_valid_attribute_scalar_type(ty: &Type, symbol_table: &SymbolTable) -> bool {
    match ty.unwrap_alias() {
        Type::Primitive(kind) => {
            *kind == PrimitiveKind::Bool
                || *kind == PrimitiveKind::Char
                || is_int_primitive(*kind)
                || is_float_primitive(*kind)
        }
        Type::Class { symbol_name, .. } => {
            symbol_name == "string"
                || symbol_name == "std.string"
                || symbol_name == "std::string"
                || is_enum_symbol_name(symbol_name, symbol_table)
        }
        Type::Enum { .. } => true,
        _ => false,
    }
}

fn is_valid_attribute_field_type(ty: &Type, symbol_table: &SymbolTable) -> bool {
    match ty.unwrap_alias() {
        Type::Array {
            element_type,
            depth,
        } => *depth == 1 && is_valid_attribute_scalar_type(element_type, symbol_table),
        other => is_valid_attribute_scalar_type(other, symbol_table),
    }
}

fn is_enum_symbol_name(name: &str, symbol_table: &SymbolTable) -> bool {
    let normalized = name.replace('.', "::");
    symbol_table
        .global_names
        .get(&normalized)
        .and_then(|sym_id| symbol_table.get_symbol(*sym_id))
        .is_some_and(|entry| matches!(entry.symbol_type, Type::Enum { .. }))
}

fn value_type_label(value: &AttributeValue) -> String {
    match value {
        AttributeValue::Bool(_) => "bool".to_string(),
        AttributeValue::Int(_) => "int64".to_string(),
        AttributeValue::UInt(_) => "uint64".to_string(),
        AttributeValue::FloatBits(_) => "float64".to_string(),
        AttributeValue::Char(_) => "char".to_string(),
        AttributeValue::String(_) => "string".to_string(),
        AttributeValue::Enum { type_symbol, .. } => type_symbol.clone(),
        AttributeValue::Array(_) => "array".to_string(),
    }
}

fn normalize_enum_name(name: &str) -> String {
    name.replace('.', "::")
}

fn int_fits_primitive(val: i64, kind: PrimitiveKind) -> bool {
    match kind {
        PrimitiveKind::Int8 => i8::try_from(val).is_ok(),
        PrimitiveKind::Int16 => i16::try_from(val).is_ok(),
        PrimitiveKind::Int32 => i32::try_from(val).is_ok(),
        PrimitiveKind::Int64 => true,
        PrimitiveKind::UInt8 => u8::try_from(val).is_ok(),
        PrimitiveKind::UInt16 => u16::try_from(val).is_ok(),
        PrimitiveKind::UInt32 => u32::try_from(val).is_ok(),
        PrimitiveKind::UInt64 => val >= 0,
        _ => false,
    }
}

fn uint_fits_primitive(val: u64, kind: PrimitiveKind) -> bool {
    match kind {
        PrimitiveKind::Int8 => i8::try_from(val).is_ok(),
        PrimitiveKind::Int16 => i16::try_from(val).is_ok(),
        PrimitiveKind::Int32 => i32::try_from(val).is_ok(),
        PrimitiveKind::Int64 => i64::try_from(val).is_ok(),
        PrimitiveKind::UInt8 => u8::try_from(val).is_ok(),
        PrimitiveKind::UInt16 => u16::try_from(val).is_ok(),
        PrimitiveKind::UInt32 => u32::try_from(val).is_ok(),
        PrimitiveKind::UInt64 => true,
        _ => false,
    }
}

fn value_matches_type(value: &AttributeValue, expected: &Type) -> bool {
    match (value, expected.unwrap_alias()) {
        (AttributeValue::Bool(_), Type::Primitive(PrimitiveKind::Bool)) => true,
        (AttributeValue::Char(_), Type::Primitive(PrimitiveKind::Char)) => true,
        (AttributeValue::Int(val), Type::Primitive(kind)) => {
            int_fits_primitive(*val, *kind) || is_float_primitive(*kind)
        }
        (AttributeValue::UInt(val), Type::Primitive(kind)) => {
            uint_fits_primitive(*val, *kind) || is_float_primitive(*kind)
        }
        (AttributeValue::FloatBits(_), Type::Primitive(kind)) => is_float_primitive(*kind),
        (AttributeValue::String(_), Type::Class { symbol_name, .. }) => {
            symbol_name == "string" || symbol_name == "std.string" || symbol_name == "std::string"
        }
        (
            AttributeValue::Enum { type_symbol, .. },
            Type::Enum {
                symbol_name: expected_name,
                ..
            },
        )
        | (
            AttributeValue::Enum { type_symbol, .. },
            Type::Class {
                symbol_name: expected_name,
                ..
            },
        ) => {
            let norm_actual = normalize_enum_name(type_symbol);
            let norm_expected = normalize_enum_name(expected_name);
            norm_actual == norm_expected
                || norm_actual.ends_with(&format!("::{norm_expected}"))
                || norm_expected.ends_with(&format!("::{norm_actual}"))
        }
        (
            AttributeValue::Array(items),
            Type::Array {
                element_type,
                depth: 1,
            },
        ) => items
            .iter()
            .all(|item| value_matches_type(item, element_type)),
        _ => false,
    }
}

/// Evaluates a compile-time constant expression into an [`AttributeValue`].
fn eval_const_expr(
    expr: &Expression,
    source_text: &str,
    file_package: &str,
    enum_index: &EnumConstIndex,
) -> Option<AttributeValue> {
    match expr {
        Expression::Literal { value, .. } => match value {
            LiteralValue::Bool(flag) => Some(AttributeValue::Bool(*flag)),
            LiteralValue::Int(num) => Some(AttributeValue::Int(*num)),
            LiteralValue::UInt(num) => {
                Some(i64::try_from(*num).map_or(AttributeValue::UInt(*num), AttributeValue::Int))
            }
            LiteralValue::Float(num) => Some(AttributeValue::float(*num)),
            LiteralValue::Char(ch) => Some(AttributeValue::Char(*ch)),
            LiteralValue::String(text) => Some(AttributeValue::String(text.clone())),
            LiteralValue::Null => None,
        },
        Expression::Unary {
            operator, operand, ..
        } => {
            let inner = eval_const_expr(operand, source_text, file_package, enum_index)?;
            match (operator, inner) {
                (TokenKind::OperatorMinus, AttributeValue::Int(num)) => {
                    num.checked_neg().map(AttributeValue::Int)
                }
                (TokenKind::OperatorMinus, AttributeValue::FloatBits(bits)) => {
                    Some(AttributeValue::float(-f64::from_bits(bits)))
                }
                (TokenKind::OperatorLogicalNot, AttributeValue::Bool(flag)) => {
                    Some(AttributeValue::Bool(!flag))
                }
                (TokenKind::OperatorBitwiseNot, AttributeValue::Int(num)) => {
                    Some(AttributeValue::Int(!num))
                }
                (TokenKind::OperatorBitwiseNot, AttributeValue::UInt(num)) => {
                    Some(AttributeValue::UInt(!num))
                }
                _ => None,
            }
        }
        Expression::Binary {
            left,
            operator,
            right,
            ..
        } => {
            let lhs = eval_const_expr(left, source_text, file_package, enum_index)?;
            let rhs = eval_const_expr(right, source_text, file_package, enum_index)?;
            match (lhs, operator, rhs) {
                (AttributeValue::UInt(left_u), op, AttributeValue::Int(right_i)) => {
                    let right_u = u64::try_from(right_i).ok()?;
                    match op {
                        TokenKind::OperatorPlus => {
                            left_u.checked_add(right_u).map(AttributeValue::UInt)
                        }
                        TokenKind::OperatorMinus => left_u.checked_sub(right_u).map(|val| {
                            i64::try_from(val)
                                .map_or(AttributeValue::UInt(val), AttributeValue::Int)
                        }),
                        TokenKind::OperatorMultiply => {
                            left_u.checked_mul(right_u).map(AttributeValue::UInt)
                        }
                        TokenKind::OperatorDivide if right_u != 0 => {
                            left_u.checked_div(right_u).map(|val| {
                                i64::try_from(val)
                                    .map_or(AttributeValue::UInt(val), AttributeValue::Int)
                            })
                        }
                        TokenKind::OperatorModulo if right_u != 0 => {
                            left_u.checked_rem(right_u).map(|val| {
                                i64::try_from(val)
                                    .map_or(AttributeValue::UInt(val), AttributeValue::Int)
                            })
                        }
                        TokenKind::PunctuationAmpersand => {
                            let val = left_u & right_u;
                            Some(
                                i64::try_from(val)
                                    .map_or(AttributeValue::UInt(val), AttributeValue::Int),
                            )
                        }
                        TokenKind::OperatorBitwiseOr => {
                            Some(AttributeValue::UInt(left_u | right_u))
                        }
                        TokenKind::OperatorBitwiseXor => {
                            Some(AttributeValue::UInt(left_u ^ right_u))
                        }
                        TokenKind::OperatorShiftLeft => u32::try_from(right_u)
                            .ok()
                            .and_then(|shift| left_u.checked_shl(shift))
                            .map(AttributeValue::UInt),
                        TokenKind::OperatorShiftRight => u32::try_from(right_u)
                            .ok()
                            .and_then(|shift| left_u.checked_shr(shift))
                            .map(|val| {
                                i64::try_from(val)
                                    .map_or(AttributeValue::UInt(val), AttributeValue::Int)
                            }),
                        _ => None,
                    }
                }
                (AttributeValue::Int(left_i), op, AttributeValue::UInt(right_u)) => {
                    let left_u = u64::try_from(left_i).ok()?;
                    match op {
                        TokenKind::OperatorPlus => {
                            left_u.checked_add(right_u).map(AttributeValue::UInt)
                        }
                        TokenKind::OperatorMinus => left_u.checked_sub(right_u).map(|val| {
                            i64::try_from(val)
                                .map_or(AttributeValue::UInt(val), AttributeValue::Int)
                        }),
                        TokenKind::OperatorMultiply => {
                            left_u.checked_mul(right_u).map(AttributeValue::UInt)
                        }
                        TokenKind::OperatorDivide if right_u != 0 => {
                            left_u.checked_div(right_u).map(|val| {
                                i64::try_from(val)
                                    .map_or(AttributeValue::UInt(val), AttributeValue::Int)
                            })
                        }
                        TokenKind::OperatorModulo if right_u != 0 => {
                            left_u.checked_rem(right_u).map(|val| {
                                i64::try_from(val)
                                    .map_or(AttributeValue::UInt(val), AttributeValue::Int)
                            })
                        }
                        TokenKind::PunctuationAmpersand => {
                            let val = left_u & right_u;
                            Some(
                                i64::try_from(val)
                                    .map_or(AttributeValue::UInt(val), AttributeValue::Int),
                            )
                        }
                        TokenKind::OperatorBitwiseOr => {
                            Some(AttributeValue::UInt(left_u | right_u))
                        }
                        TokenKind::OperatorBitwiseXor => {
                            Some(AttributeValue::UInt(left_u ^ right_u))
                        }
                        TokenKind::OperatorShiftLeft => u32::try_from(right_u)
                            .ok()
                            .and_then(|shift| left_u.checked_shl(shift))
                            .map(AttributeValue::UInt),
                        TokenKind::OperatorShiftRight => u32::try_from(right_u)
                            .ok()
                            .and_then(|shift| left_u.checked_shr(shift))
                            .map(|val| {
                                i64::try_from(val)
                                    .map_or(AttributeValue::UInt(val), AttributeValue::Int)
                            }),
                        _ => None,
                    }
                }
                (AttributeValue::UInt(left_u), op, AttributeValue::UInt(right_u)) => match op {
                    TokenKind::OperatorPlus => {
                        left_u.checked_add(right_u).map(AttributeValue::UInt)
                    }
                    TokenKind::OperatorMinus => {
                        left_u.checked_sub(right_u).map(AttributeValue::UInt)
                    }
                    TokenKind::OperatorMultiply => {
                        left_u.checked_mul(right_u).map(AttributeValue::UInt)
                    }
                    TokenKind::OperatorDivide if right_u != 0 => {
                        left_u.checked_div(right_u).map(AttributeValue::UInt)
                    }
                    TokenKind::OperatorModulo if right_u != 0 => {
                        left_u.checked_rem(right_u).map(AttributeValue::UInt)
                    }
                    TokenKind::PunctuationAmpersand => Some(AttributeValue::UInt(left_u & right_u)),
                    TokenKind::OperatorBitwiseOr => Some(AttributeValue::UInt(left_u | right_u)),
                    TokenKind::OperatorBitwiseXor => Some(AttributeValue::UInt(left_u ^ right_u)),
                    TokenKind::OperatorShiftLeft => u32::try_from(right_u)
                        .ok()
                        .and_then(|shift| left_u.checked_shl(shift))
                        .map(AttributeValue::UInt),
                    TokenKind::OperatorShiftRight => u32::try_from(right_u)
                        .ok()
                        .and_then(|shift| left_u.checked_shr(shift))
                        .map(AttributeValue::UInt),
                    _ => None,
                },
                (AttributeValue::Int(left_int), op, AttributeValue::Int(right_int)) => match op {
                    TokenKind::OperatorPlus => {
                        left_int.checked_add(right_int).map(AttributeValue::Int)
                    }
                    TokenKind::OperatorMinus => {
                        left_int.checked_sub(right_int).map(AttributeValue::Int)
                    }
                    TokenKind::OperatorMultiply => {
                        left_int.checked_mul(right_int).map(AttributeValue::Int)
                    }
                    TokenKind::OperatorDivide if right_int != 0 => {
                        left_int.checked_div(right_int).map(AttributeValue::Int)
                    }
                    TokenKind::OperatorModulo if right_int != 0 => {
                        left_int.checked_rem(right_int).map(AttributeValue::Int)
                    }
                    TokenKind::PunctuationAmpersand => {
                        Some(AttributeValue::Int(left_int & right_int))
                    }
                    TokenKind::OperatorBitwiseOr => Some(AttributeValue::Int(left_int | right_int)),
                    TokenKind::OperatorBitwiseXor => {
                        Some(AttributeValue::Int(left_int ^ right_int))
                    }
                    TokenKind::OperatorShiftLeft => u32::try_from(right_int)
                        .ok()
                        .and_then(|shift| left_int.checked_shl(shift))
                        .map(AttributeValue::Int),
                    TokenKind::OperatorShiftRight => u32::try_from(right_int)
                        .ok()
                        .and_then(|shift| left_int.checked_shr(shift))
                        .map(AttributeValue::Int),
                    _ => None,
                },
                (
                    AttributeValue::String(left_str),
                    TokenKind::OperatorPlus,
                    AttributeValue::String(right_str),
                ) => Some(AttributeValue::String(format!("{left_str}{right_str}"))),
                (
                    AttributeValue::Bool(left_bool),
                    TokenKind::OperatorLogicalAnd,
                    AttributeValue::Bool(right_bool),
                ) => Some(AttributeValue::Bool(left_bool && right_bool)),
                (
                    AttributeValue::Bool(left_bool),
                    TokenKind::OperatorLogicalOr,
                    AttributeValue::Bool(right_bool),
                ) => Some(AttributeValue::Bool(left_bool || right_bool)),
                (
                    AttributeValue::FloatBits(left_bits),
                    op,
                    AttributeValue::FloatBits(right_bits),
                ) => {
                    let left_flt = f64::from_bits(left_bits);
                    let right_flt = f64::from_bits(right_bits);
                    match op {
                        TokenKind::OperatorPlus => {
                            Some(AttributeValue::float(left_flt + right_flt))
                        }
                        TokenKind::OperatorMinus => {
                            Some(AttributeValue::float(left_flt - right_flt))
                        }
                        TokenKind::OperatorMultiply => {
                            Some(AttributeValue::float(left_flt * right_flt))
                        }
                        TokenKind::OperatorDivide if right_flt != 0.0 => {
                            Some(AttributeValue::float(left_flt / right_flt))
                        }
                        _ => None,
                    }
                }
                _ => None,
            }
        }
        Expression::MemberAccess {
            object,
            member_span,
            ..
        } => {
            let variant_name = span_text(source_text, *member_span);
            let enum_path = extract_dotted_path(object, source_text)?;
            enum_index.resolve(&enum_path, variant_name, file_package)
        }
        Expression::Cast {
            expression: inner, ..
        } => eval_const_expr(inner, source_text, file_package, enum_index),
        Expression::ArrayLiteral { elements, .. } => {
            let mut values = Vec::with_capacity(elements.len());
            for elem in elements {
                values.push(eval_const_expr(
                    elem,
                    source_text,
                    file_package,
                    enum_index,
                )?);
            }
            Some(AttributeValue::Array(values))
        }
        _ => None,
    }
}

fn extract_dotted_path(expr: &Expression, source_text: &str) -> Option<String> {
    match expr {
        Expression::Identifier { span } => Some(span_text(source_text, *span).to_string()),
        Expression::MemberAccess {
            object,
            member_span,
            ..
        } => {
            let prefix = extract_dotted_path(object, source_text)?;
            let seg = span_text(source_text, *member_span);
            Some(format!("{prefix}::{seg}"))
        }
        _ => None,
    }
}

fn extract_type_name(
    ty: &crate::phases::parser::statements::types::TypeAnnotation,
    source_text: &str,
) -> Option<String> {
    let raw = span_text(source_text, ty.span()).trim();
    if raw.is_empty() {
        return None;
    }
    let base = raw.split('<').next().unwrap_or(raw).trim();
    Some(base.replace('.', "::"))
}

fn build_enum_index(asts: &[Option<ProgramAst>], sources: &[String]) -> EnumConstIndex {
    let mut index = EnumConstIndex::default();
    for (source_idx, ast_opt) in asts.iter().enumerate() {
        let Some(program_ast) = ast_opt else {
            continue;
        };
        let source_text = sources.get(source_idx).map_or("", String::as_str);
        let file_pkg = package_prefix(program_ast, source_text);
        for decl in &program_ast.declarations {
            if let Declaration::Enum(enum_decl) = decl {
                register_enum_variants(enum_decl, source_text, &file_pkg, &mut index);
            }
        }
    }
    index
}

fn register_enum_variants(
    enum_decl: &EnumDeclaration,
    source_text: &str,
    file_pkg: &str,
    index: &mut EnumConstIndex,
) {
    let short_name = span_text(source_text, enum_decl.name_span).to_string();
    let ns_prefix = enum_decl
        .namespace_path
        .iter()
        .map(|seg| span_text(source_text, *seg))
        .filter(|seg| !seg.is_empty())
        .collect::<Vec<_>>()
        .join("::");
    let pkg = if ns_prefix.is_empty() {
        file_pkg
    } else {
        ns_prefix.as_str()
    };
    let fqn = join_qualified(pkg, &short_name);
    let mut variants = HashMap::new();
    let mut next_val = 0i64;
    for variant in &enum_decl.variants {
        let vname = span_text(source_text, variant.name_span).to_string();
        let val = variant
            .explicit_value
            .as_ref()
            .and_then(|expr| match expr {
                Expression::Literal {
                    value: LiteralValue::Int(num),
                    ..
                } => Some(*num),
                Expression::Unary {
                    operator: TokenKind::OperatorMinus,
                    operand,
                    ..
                } => match operand.as_ref() {
                    Expression::Literal {
                        value: LiteralValue::Int(num),
                        ..
                    } => num.checked_neg(),
                    _ => None,
                },
                _ => None,
            })
            .unwrap_or(next_val);
        variants.insert(vname, val);
        next_val = val.saturating_add(1);
    }
    index.by_fqn.insert(fqn.clone(), variants);
    index.by_short.entry(short_name).or_default().push(fqn);
}

fn resolve_attr_class_fqn(
    attr: &AttributeAnnotation,
    source_id: u16,
    file_package: &str,
    symbol_table: &SymbolTable,
    classes_by_fqn: &HashMap<String, AttrClassInfo>,
    classes_by_short: &HashMap<String, Vec<String>>,
) -> Option<String> {
    let joined = attr.path.join("::");
    if classes_by_fqn.contains_key(&joined) {
        return Some(joined);
    }
    if !file_package.is_empty() {
        let same_pkg = format!("{file_package}::{joined}");
        if classes_by_fqn.contains_key(&same_pkg) {
            return Some(same_pkg);
        }
    }
    if attr.path.len() == 1 {
        let simple = &attr.path[0];
        let prelude_fqn = format!("solix::core::{simple}");
        if classes_by_fqn.contains_key(&prelude_fqn) {
            return Some(prelude_fqn);
        }
        // Check explicit imports in the current source file
        if let Some(imports) = symbol_table.file_imports.get(source_id as usize) {
            for import_entry in imports {
                let norm_path = import_entry.path.replace('.', "::");
                if import_entry.alias.as_deref() == Some(simple.as_str())
                    || (!import_entry.is_wildcard && import_entry.symbol_name == *simple)
                {
                    if classes_by_fqn.contains_key(&norm_path) {
                        return Some(norm_path);
                    }
                } else if import_entry.is_wildcard {
                    let candidate = format!("{norm_path}::{simple}");
                    if classes_by_fqn.contains_key(&candidate) {
                        return Some(candidate);
                    }
                }
            }
        }
        if let Some(sym_id) = symbol_table.resolve_symbol(source_id, simple)
            && let Some(entry) = symbol_table.get_symbol(sym_id)
            && classes_by_fqn.contains_key(&entry.fully_qualified_name)
        {
            return Some(entry.fully_qualified_name.clone());
        }
        if let Some(matches) = classes_by_short.get(simple)
            && matches.len() == 1
        {
            return Some(matches[0].clone());
        }
    }
    None
}

fn is_attribute_subclass_fqn(
    start_fqn: &str,
    classes_by_fqn: &HashMap<String, AttrClassInfo>,
    classes_by_short: &HashMap<String, Vec<String>>,
    symbol_table: &SymbolTable,
    layouts: &HashMap<SymbolId, ClassLayout>,
) -> bool {
    let mut visited = HashSet::new();
    let mut current = start_fqn.to_string();
    loop {
        if current == ATTRIBUTE_BASE_FQN {
            return true;
        }
        if !visited.insert(current.clone()) {
            return false;
        }
        let Some(info) = classes_by_fqn.get(&current) else {
            return false;
        };
        // Prefer layout inheritance if available.
        if let Some(sym_id) = info.symbol_id
            && let Some(layout) = layouts.get(&sym_id)
            && let Some(base_vt) = layout.base_vtable_id
            && let Some((base_sym, _)) = layouts.iter().find(|(_, lay)| lay.vtable_id == base_vt)
            && let Some(base_entry) = symbol_table.get_symbol(*base_sym)
            && classes_by_fqn.contains_key(&base_entry.fully_qualified_name)
        {
            current = base_entry.fully_qualified_name.clone();
            continue;
        }
        // Fallback to raw superclass name resolution.
        let Some(super_name) = info.super_class_name.as_deref() else {
            return false;
        };
        let norm_super = super_name.replace('.', "::");
        if classes_by_fqn.contains_key(&norm_super) {
            current = norm_super;
            continue;
        }
        let same_pkg = join_qualified(&info.file_package, &norm_super);
        if classes_by_fqn.contains_key(&same_pkg) {
            current = same_pkg;
            continue;
        }
        let prelude_candidate = format!("solix::core::{norm_super}");
        if classes_by_fqn.contains_key(&prelude_candidate) {
            current = prelude_candidate;
            continue;
        }
        if let Some(matches) = classes_by_short.get(&norm_super)
            && matches.len() == 1
        {
            current = matches[0].clone();
            continue;
        }
        return false;
    }
}

fn generic_param_match<'params>(
    ty: &Type,
    params: &'params [AttrGenericParam],
) -> Option<(&'params str, bool)> {
    let matches_param = |candidate: &Type| -> Option<&'params str> {
        let name = match candidate {
            Type::GenericParameter { name, .. } | Type::Unresolved(name) => name.as_str(),
            Type::Class {
                symbol_name,
                type_arguments,
            } if type_arguments.is_empty() => symbol_name.as_str(),
            _ => return None,
        };
        params
            .iter()
            .find(|param| param.name == name)
            .map(|param| param.name.as_str())
    };
    if let Some(name) = matches_param(ty) {
        return Some((name, false));
    }
    if let Type::Array {
        element_type,
        depth: 1,
    } = ty
        && let Some(name) = matches_param(element_type)
    {
        return Some((name, true));
    }
    None
}

fn substitute_generic_field_type(ty: &Type, bindings: &HashMap<String, Type>) -> Type {
    match ty {
        Type::GenericParameter { name, .. } | Type::Unresolved(name) => {
            bindings.get(name).cloned().unwrap_or_else(|| ty.clone())
        }
        Type::Class {
            symbol_name,
            type_arguments,
        } if type_arguments.is_empty() => bindings
            .get(symbol_name)
            .cloned()
            .unwrap_or_else(|| ty.clone()),
        Type::Array {
            element_type,
            depth,
        } => Type::Array {
            element_type: Box::new(substitute_generic_field_type(element_type, bindings)),
            depth: *depth,
        },
        _ => ty.clone(),
    }
}

fn canonical_type_arg_name(
    ty: &Type,
    symbol_table: &SymbolTable,
    source_id: u16,
    file_package: &str,
    classes_by_fqn: &HashMap<String, AttrClassInfo>,
    classes_by_short: &HashMap<String, Vec<String>>,
) -> String {
    match ty {
        Type::Class {
            symbol_name,
            type_arguments,
        } if type_arguments.is_empty() => {
            if symbol_name == "std.string" || symbol_name == "std::string" {
                return "string".to_string();
            }
            let normalized = symbol_name.replace('.', "::");
            if classes_by_fqn.contains_key(&normalized) {
                return normalized;
            }
            let same_pkg = join_qualified(file_package, &normalized);
            if classes_by_fqn.contains_key(&same_pkg) {
                return same_pkg;
            }
            let prelude = format!("solix::core::{normalized}");
            if classes_by_fqn.contains_key(&prelude) {
                return prelude;
            }
            if let Some(sym_id) = symbol_table.resolve_symbol(source_id, symbol_name)
                && let Some(entry) = symbol_table.get_symbol(sym_id)
            {
                return entry.fully_qualified_name.clone();
            }
            if let Some(matches) = classes_by_short.get(&normalized)
                && matches.len() == 1
            {
                return matches[0].clone();
            }
            normalized
        }
        Type::Enum { symbol_name } => symbol_name.replace('.', "::"),
        other => other.to_string(),
    }
}

fn infer_type_from_expr_and_value(
    expr: &Expression,
    value: &AttributeValue,
    source_id: u16,
    source_text: &str,
    symbol_table: &SymbolTable,
) -> Option<Type> {
    if let Expression::Cast { target_type, .. } = expr {
        return Some(resolve_type_annotation(
            source_id,
            source_text,
            target_type,
            symbol_table,
        ));
    }
    match value {
        AttributeValue::Bool(_) => Some(Type::Primitive(PrimitiveKind::Bool)),
        AttributeValue::Char(_) => Some(Type::Primitive(PrimitiveKind::Char)),
        AttributeValue::Int(num) => {
            if i32::try_from(*num).is_ok() {
                Some(Type::Primitive(PrimitiveKind::Int32))
            } else {
                Some(Type::Primitive(PrimitiveKind::Int64))
            }
        }
        AttributeValue::UInt(_) => Some(Type::Primitive(PrimitiveKind::UInt64)),
        AttributeValue::FloatBits(_) => Some(Type::Primitive(PrimitiveKind::Float64)),
        AttributeValue::String(_) => Some(Type::Class {
            symbol_name: "std.string".to_string(),
            type_arguments: Vec::new(),
        }),
        AttributeValue::Enum { type_symbol, .. } => Some(Type::Enum {
            symbol_name: type_symbol.clone(),
        }),
        AttributeValue::Array(items) => {
            let first = items.first()?;
            let elem_ty = infer_type_from_value(first)?;
            Some(Type::Array {
                element_type: Box::new(elem_ty),
                depth: 1,
            })
        }
    }
}

fn infer_type_from_value(value: &AttributeValue) -> Option<Type> {
    match value {
        AttributeValue::Bool(_) => Some(Type::Primitive(PrimitiveKind::Bool)),
        AttributeValue::Char(_) => Some(Type::Primitive(PrimitiveKind::Char)),
        AttributeValue::Int(num) => {
            if i32::try_from(*num).is_ok() {
                Some(Type::Primitive(PrimitiveKind::Int32))
            } else {
                Some(Type::Primitive(PrimitiveKind::Int64))
            }
        }
        AttributeValue::UInt(_) => Some(Type::Primitive(PrimitiveKind::UInt64)),
        AttributeValue::FloatBits(_) => Some(Type::Primitive(PrimitiveKind::Float64)),
        AttributeValue::String(_) => Some(Type::Class {
            symbol_name: "std.string".to_string(),
            type_arguments: Vec::new(),
        }),
        AttributeValue::Enum { type_symbol, .. } => Some(Type::Enum {
            symbol_name: type_symbol.clone(),
        }),
        AttributeValue::Array(items) => {
            let elem_ty = infer_type_from_value(items.first()?)?;
            Some(Type::Array {
                element_type: Box::new(elem_ty),
                depth: 1,
            })
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn check_attr_type_param_bound(
    concrete_ty: &Type,
    concrete_fqn: &str,
    bound_annot: &TypeAnnotation,
    attr_info: &AttrClassInfo,
    sources: &[String],
    symbol_table: &SymbolTable,
    layouts: &HashMap<SymbolId, ClassLayout>,
    classes_by_fqn: &HashMap<String, AttrClassInfo>,
    classes_by_short: &HashMap<String, Vec<String>>,
) -> bool {
    let decl_source = sources
        .get(attr_info.source_id as usize)
        .map_or("", String::as_str);
    let bound_type =
        resolve_type_annotation(attr_info.source_id, decl_source, bound_annot, symbol_table);
    if satisfies_builtin_marker_bound(concrete_ty, &bound_type) || concrete_ty == &bound_type {
        return true;
    }
    let bound_fqn = canonical_type_arg_name(
        &bound_type,
        symbol_table,
        attr_info.source_id,
        &attr_info.file_package,
        classes_by_fqn,
        classes_by_short,
    );
    if bound_fqn == ATTRIBUTE_BASE_FQN {
        return is_attribute_subclass_fqn(
            concrete_fqn,
            classes_by_fqn,
            classes_by_short,
            symbol_table,
            layouts,
        );
    }
    concrete_ty.is_assignable_to(&bound_type, &|src_name, tgt_name| {
        let find_layout = |name: &str| {
            let normalized = name.replace('.', "::");
            layouts.values().find(|layout| {
                layout.class_name == name
                    || layout.class_name == normalized
                    || layout.class_name.rsplit("::").next() == Some(name)
            })
        };
        let Some(src_layout) = find_layout(src_name) else {
            return false;
        };
        if src_layout.itable_methods.contains_key(tgt_name) {
            return true;
        }
        let Some(tgt_layout) = find_layout(tgt_name) else {
            return false;
        };
        let mut current = Some(src_layout.vtable_id);
        let mut steps = 0usize;
        while let Some(vtable_id) = current {
            if vtable_id == tgt_layout.vtable_id {
                return true;
            }
            steps += 1;
            if steps > layouts.len() {
                break;
            }
            current = layouts
                .values()
                .find(|candidate| candidate.vtable_id == vtable_id)
                .and_then(|candidate| candidate.base_vtable_id);
        }
        false
    })
}

#[allow(clippy::too_many_arguments)]
fn build_attr_record_from_annotation(
    attr: &AttributeAnnotation,
    attr_info: &AttrClassInfo,
    attr_meta: &AttrClassMeta,
    source_id: u16,
    source_text: &str,
    sources: &[String],
    file_package: &str,
    symbol_table: &SymbolTable,
    layouts: &HashMap<SymbolId, ClassLayout>,
    classes_by_fqn: &HashMap<String, AttrClassInfo>,
    classes_by_short: &HashMap<String, Vec<String>>,
    enum_index: &EnumConstIndex,
    errors: &mut Vec<(u16, BindingError)>,
) -> Option<AttributeRecord> {
    let mut assigned: HashMap<String, AttributeValue> = HashMap::new();
    let mut evaluated_args: Vec<(
        &crate::phases::parser::statements::declarations::AttributeArg,
        &AttrFieldInfo,
        AttributeValue,
    )> = Vec::new();
    let mut positional_index = 0usize;
    let mut seen_named = false;
    let single_field_shorthand =
        attr.args.len() == 1 && attr.args[0].name.is_none() && attr_info.fields.len() == 1;

    let mut had_error = false;
    for arg in &attr.args {
        let Some(evaluated) = eval_const_expr(&arg.value, source_text, file_package, enum_index)
        else {
            errors.push((
                source_id,
                BindingError::NonConstantAttributeArg {
                    attr_name: attr_info.short_name.clone(),
                    span: arg.value.span().to_source_span(),
                },
            ));
            had_error = true;
            continue;
        };

        let target_field: Option<&AttrFieldInfo> = if single_field_shorthand {
            attr_info.fields.first()
        } else if let Some(arg_name) = &arg.name {
            seen_named = true;
            attr_info
                .fields
                .iter()
                .find(|field| &field.name == arg_name)
        } else if seen_named {
            None
        } else {
            let field = attr_info.fields.get(positional_index);
            positional_index += 1;
            field
        };

        let Some(field) = target_field else {
            let unknown_label = arg
                .name
                .clone()
                .unwrap_or_else(|| format!("arg[{positional_index}]"));
            errors.push((
                source_id,
                BindingError::UnknownAttributeArgument {
                    attr_name: attr_info.short_name.clone(),
                    arg_name: unknown_label,
                    span: arg.span.to_source_span(),
                },
            ));
            had_error = true;
            continue;
        };

        if assigned.contains_key(&field.name) {
            errors.push((
                source_id,
                BindingError::UnknownAttributeArgument {
                    attr_name: attr_info.short_name.clone(),
                    arg_name: field.name.clone(),
                    span: arg.span.to_source_span(),
                },
            ));
            had_error = true;
            continue;
        }

        assigned.insert(field.name.clone(), evaluated.clone());
        evaluated_args.push((arg, field, evaluated));
    }

    // Resolve explicit generic type arguments or deduce them from constant field arguments.
    let mut type_bindings: HashMap<String, Type> = HashMap::new();
    let mut resolved_type_arg_names: Vec<String> = Vec::new();
    if !attr_info.generic_params.is_empty() {
        if !attr.type_args.is_empty() {
            if attr.type_args.len() != attr_info.generic_params.len() {
                errors.push((
                    source_id,
                    BindingError::InvalidAttributeTypeArg {
                        attr_name: attr_info.short_name.clone(),
                        reason: format!(
                            "expected {} type argument(s), found {}",
                            attr_info.generic_params.len(),
                            attr.type_args.len()
                        ),
                        span: attr.span.to_source_span(),
                    },
                ));
                return None;
            }
            for (generic_param, type_annot) in attr_info.generic_params.iter().zip(&attr.type_args)
            {
                let concrete_ty =
                    resolve_type_annotation(source_id, source_text, type_annot, symbol_table);
                if matches!(concrete_ty, Type::Error) {
                    errors.push((
                        source_id,
                        BindingError::InvalidAttributeTypeArg {
                            attr_name: attr_info.short_name.clone(),
                            reason: format!(
                                "could not resolve type argument for '{}'",
                                generic_param.name
                            ),
                            span: type_annot.span().to_source_span(),
                        },
                    ));
                    had_error = true;
                    continue;
                }
                type_bindings.insert(generic_param.name.clone(), concrete_ty);
            }
        } else {
            for (arg, field, evaluated) in &evaluated_args {
                let Some((param_name, is_array)) =
                    generic_param_match(&field.field_type, &attr_info.generic_params)
                else {
                    continue;
                };
                let Some(inferred_full) = infer_type_from_expr_and_value(
                    &arg.value,
                    evaluated,
                    source_id,
                    source_text,
                    symbol_table,
                ) else {
                    continue;
                };
                let inferred = if is_array {
                    match inferred_full {
                        Type::Array { element_type, .. } => *element_type,
                        other => other,
                    }
                } else {
                    inferred_full
                };
                if let Some(existing) = type_bindings.get(param_name) {
                    if existing != &inferred {
                        errors.push((
                            source_id,
                            BindingError::InvalidAttributeTypeArg {
                                attr_name: attr_info.short_name.clone(),
                                reason: format!(
                                    "conflicting deduced types for '{param_name}': '{existing}' and '{inferred}'"
                                ),
                                span: arg.value.span().to_source_span(),
                            },
                        ));
                        had_error = true;
                    }
                } else {
                    type_bindings.insert(param_name.to_string(), inferred);
                }
            }
        }

        for generic_param in &attr_info.generic_params {
            let Some(concrete_ty) = type_bindings.get(&generic_param.name) else {
                errors.push((
                    source_id,
                    BindingError::InvalidAttributeTypeArg {
                        attr_name: attr_info.short_name.clone(),
                        reason: format!(
                            "could not deduce type parameter '{}'; specify it explicitly",
                            generic_param.name
                        ),
                        span: attr.span.to_source_span(),
                    },
                ));
                had_error = true;
                continue;
            };
            let concrete_fqn = canonical_type_arg_name(
                concrete_ty,
                symbol_table,
                source_id,
                file_package,
                classes_by_fqn,
                classes_by_short,
            );
            for bound_annot in &generic_param.bounds {
                if !check_attr_type_param_bound(
                    concrete_ty,
                    &concrete_fqn,
                    bound_annot,
                    attr_info,
                    sources,
                    symbol_table,
                    layouts,
                    classes_by_fqn,
                    classes_by_short,
                ) {
                    errors.push((
                        source_id,
                        BindingError::InvalidAttributeTypeArg {
                            attr_name: attr_info.short_name.clone(),
                            reason: format!(
                                "type '{concrete_fqn}' does not satisfy bound on '{}'",
                                generic_param.name
                            ),
                            span: attr.span.to_source_span(),
                        },
                    ));
                    had_error = true;
                }
            }
            resolved_type_arg_names.push(concrete_fqn);
        }

        // Validate substituted generic field types are constant-compatible at use site.
        for field in &attr_info.fields {
            if generic_param_match(&field.field_type, &attr_info.generic_params).is_some() {
                let substituted = substitute_generic_field_type(&field.field_type, &type_bindings);
                if !is_valid_attribute_field_type(&substituted, symbol_table) {
                    errors.push((
                        source_id,
                        BindingError::InvalidAttributeFieldType {
                            class_name: attr_info.short_name.clone(),
                            field_name: field.name.clone(),
                            found: substituted.to_string(),
                            span: attr.span.to_source_span(),
                        },
                    ));
                    had_error = true;
                }
            }
        }
    } else if !attr.type_args.is_empty() {
        errors.push((
            source_id,
            BindingError::InvalidAttributeTypeArg {
                attr_name: attr_info.short_name.clone(),
                reason: format!("expected 0 type arguments, found {}", attr.type_args.len()),
                span: attr.span.to_source_span(),
            },
        ));
        return None;
    }

    // Type-check evaluated arguments against substituted field types.
    for (arg, field, evaluated) in &evaluated_args {
        let expected_type = substitute_generic_field_type(&field.field_type, &type_bindings);
        if !value_matches_type(evaluated, &expected_type) {
            errors.push((
                source_id,
                BindingError::TypeMismatch {
                    expected: expected_type.to_string(),
                    found: value_type_label(evaluated),
                    span: arg.value.span().to_source_span(),
                },
            ));
            had_error = true;
        }
    }

    let mut fields = Vec::with_capacity(attr_info.fields.len());
    for field in &attr_info.fields {
        if let Some(value) = assigned.remove(&field.name) {
            fields.push((field.name.clone(), value));
        } else if let Some(default_val) = &field.default_value {
            fields.push((field.name.clone(), default_val.clone()));
        } else {
            errors.push((
                source_id,
                BindingError::MissingAttributeArgument {
                    attr_name: attr_info.short_name.clone(),
                    field_name: field.name.clone(),
                    span: attr.span.to_source_span(),
                },
            ));
            had_error = true;
        }
    }

    if had_error {
        return None;
    }

    Some(AttributeRecord {
        attr_symbol: attr_info.fqn.clone(),
        attr_short_name: attr_info.short_name.clone(),
        retention: attr_meta.retention,
        inherited: false,
        type_args: resolved_type_arg_names,
        fields,
    })
}

fn check_meta_attribute_cycle(
    current_fqn: &str,
    deps_by_fqn: &HashMap<String, Vec<(String, u16, Span)>>,
    visiting: &mut HashSet<String>,
    visited: &mut HashSet<String>,
    reported: &mut HashSet<String>,
    errors: &mut Vec<(u16, BindingError)>,
) {
    if visited.contains(current_fqn) {
        return;
    }
    visiting.insert(current_fqn.to_string());
    if let Some(deps) = deps_by_fqn.get(current_fqn) {
        for (dep_fqn, src_id, span) in deps {
            if visiting.contains(dep_fqn) {
                if reported.insert(dep_fqn.clone()) {
                    let short = dep_fqn.rsplit("::").next().unwrap_or(dep_fqn);
                    errors.push((
                        *src_id,
                        BindingError::CyclicMetaAttribute {
                            attr_name: short.to_string(),
                            span: span.to_source_span(),
                        },
                    ));
                }
            } else if !visited.contains(dep_fqn) {
                check_meta_attribute_cycle(
                    dep_fqn,
                    deps_by_fqn,
                    visiting,
                    visited,
                    reported,
                    errors,
                );
            }
        }
    }
    visiting.remove(current_fqn);
    visited.insert(current_fqn.to_string());
}

#[allow(clippy::too_many_arguments)]
fn resolve_decl_attributes(
    attrs: &[AttributeAnnotation],
    target_kind: DeclTargetKind,
    is_attr_class_decl: bool,
    source_id: u16,
    source_text: &str,
    sources: &[String],
    file_package: &str,
    symbol_table: &SymbolTable,
    layouts: &HashMap<SymbolId, ClassLayout>,
    enum_index: &EnumConstIndex,
    classes_by_fqn: &HashMap<String, AttrClassInfo>,
    classes_by_short: &HashMap<String, Vec<String>>,
    attr_class_set: &HashSet<String>,
    attr_metas: &HashMap<String, AttrClassMeta>,
    errors: &mut Vec<(u16, BindingError)>,
) -> Vec<AttributeRecord> {
    let mut records = Vec::new();
    let mut seen_counts: HashMap<String, (usize, Span, String)> = HashMap::new();
    let mut first_attr_span: HashMap<String, Span> = HashMap::new();

    for attr in attrs {
        let Some(target_fqn) = resolve_attr_class_fqn(
            attr,
            source_id,
            file_package,
            symbol_table,
            classes_by_fqn,
            classes_by_short,
        ) else {
            errors.push((
                source_id,
                BindingError::UndefinedSymbol {
                    symbol_name: attr.path.join("::"),
                    span: attr.path_span.to_source_span(),
                },
            ));
            continue;
        };

        if !attr_class_set.contains(&target_fqn)
            && !is_attribute_subclass_fqn(
                &target_fqn,
                classes_by_fqn,
                classes_by_short,
                symbol_table,
                layouts,
            )
        {
            errors.push((
                source_id,
                BindingError::NotAnAttribute {
                    attr_name: attr.path.join("::"),
                    span: attr.path_span.to_source_span(),
                },
            ));
            continue;
        }

        let Some(attr_info) = classes_by_fqn.get(&target_fqn) else {
            continue;
        };
        let meta = attr_metas.get(&target_fqn).cloned().unwrap_or_default();

        // Check @Target
        let target_allowed = meta.allowed_targets.contains(&DeclTargetKind::Any)
            || meta.allowed_targets.contains(&target_kind);
        if !target_allowed {
            let allowed = meta
                .allowed_targets
                .iter()
                .map(|kind| kind.label())
                .collect::<Vec<_>>()
                .join(", ");
            errors.push((
                source_id,
                BindingError::InvalidAttributeTarget {
                    attr_name: attr_info.short_name.clone(),
                    actual_target: target_kind.label().to_string(),
                    allowed,
                    span: attr.span.to_source_span(),
                },
            ));
            continue;
        }

        // Track occurrence count for @Repeatable(min, max).
        let entry = seen_counts
            .entry(target_fqn.clone())
            .or_insert_with(|| (0, attr.span, attr_info.short_name.clone()));
        entry.0 += 1;
        entry.1 = attr.span;
        first_attr_span
            .entry(target_fqn.clone())
            .or_insert(attr.span);
        if meta.repeat_max == 1 && entry.0 > 1 {
            errors.push((
                source_id,
                BindingError::DuplicateAttribute {
                    attr_name: attr_info.short_name.clone(),
                    span: attr.span.to_source_span(),
                },
            ));
            continue;
        }

        if let Some(record) = build_attr_record_from_annotation(
            attr,
            attr_info,
            &meta,
            source_id,
            source_text,
            sources,
            file_package,
            symbol_table,
            layouts,
            classes_by_fqn,
            classes_by_short,
            enum_index,
            errors,
        ) {
            records.push(record);
            // Flatten non-meta meta-attributes composed on this attribute class.
            for flattened in &meta.flattened_meta_attrs {
                let flat_meta = attr_metas
                    .get(&flattened.attr_symbol)
                    .cloned()
                    .unwrap_or_default();
                let flat_count = seen_counts
                    .entry(flattened.attr_symbol.clone())
                    .or_insert_with(|| (0, attr.span, flattened.attr_short_name.clone()));
                if flat_meta.repeat_max == -1 || (flat_count.0 as i32) < flat_meta.repeat_max {
                    flat_count.0 += 1;
                    first_attr_span
                        .entry(flattened.attr_symbol.clone())
                        .or_insert(attr.span);
                    records.push(flattened.clone());
                }
            }
        }
    }

    // Enforce @Repeatable(min, max) bounds (max == 1 already reported as E0343 above).
    for (fqn, (count, last_span, short_name)) in &seen_counts {
        let Some(meta) = attr_metas.get(fqn) else {
            continue;
        };
        let too_few = meta.repeat_min > 0 && (*count as i32) < meta.repeat_min;
        let too_many = meta.repeat_max > 1 && (*count as i32) > meta.repeat_max;
        if too_few || too_many {
            let max_label = if meta.repeat_max == -1 {
                "unlimited".to_string()
            } else {
                meta.repeat_max.to_string()
            };
            errors.push((
                source_id,
                BindingError::AttributeCountOutOfRange {
                    attr_name: short_name.clone(),
                    actual_count: *count,
                    min_label: meta.repeat_min.to_string(),
                    max_label,
                    span: last_span.to_source_span(),
                },
            ));
        }
    }

    // Enforce @Requires<T> and symmetric @ConflictsWith<T> across all present (including flattened) attributes.
    let present_fqns: HashSet<String> = records.iter().map(|rec| rec.attr_symbol.clone()).collect();
    let mut reported_conflicts: HashSet<(String, String)> = HashSet::new();
    let mut reported_missing: HashSet<(String, String)> = HashSet::new();
    for rec in &records {
        let Some(meta) = attr_metas.get(&rec.attr_symbol) else {
            continue;
        };
        let span = first_attr_span
            .get(&rec.attr_symbol)
            .copied()
            .unwrap_or_default();
        if !is_attr_class_decl {
            for req_fqn in &meta.requires {
                if !present_fqns.contains(req_fqn)
                    && reported_missing.insert((rec.attr_symbol.clone(), req_fqn.clone()))
                {
                    let req_short = classes_by_fqn.get(req_fqn).map_or_else(
                        || req_fqn.rsplit("::").next().unwrap_or(req_fqn),
                        |info| info.short_name.as_str(),
                    );
                    errors.push((
                        source_id,
                        BindingError::MissingRequiredAttribute {
                            attr_name: rec.attr_short_name.clone(),
                            required_attr: req_short.to_string(),
                            span: span.to_source_span(),
                        },
                    ));
                }
            }
        }
        for conflict_fqn in &meta.conflicts_with {
            if present_fqns.contains(conflict_fqn) && conflict_fqn != &rec.attr_symbol {
                let pair = if rec.attr_symbol < *conflict_fqn {
                    (rec.attr_symbol.clone(), conflict_fqn.clone())
                } else {
                    (conflict_fqn.clone(), rec.attr_symbol.clone())
                };
                if reported_conflicts.insert(pair) {
                    let conflict_short = classes_by_fqn.get(conflict_fqn).map_or_else(
                        || conflict_fqn.rsplit("::").next().unwrap_or(conflict_fqn),
                        |info| info.short_name.as_str(),
                    );
                    errors.push((
                        source_id,
                        BindingError::ConflictingAttributes {
                            attr_name: rec.attr_short_name.clone(),
                            conflicts_with: conflict_short.to_string(),
                            span: span.to_source_span(),
                        },
                    ));
                }
            }
        }
    }

    records
}

fn collect_class_info(
    class_decl: &ClassDeclaration,
    source_id: u16,
    source_text: &str,
    file_pkg: &str,
    symbol_table: &SymbolTable,
    enum_index: &EnumConstIndex,
) -> AttrClassInfo {
    let short_name = span_text(source_text, class_decl.name_span).to_string();
    let ns_prefix = class_decl
        .namespace_path
        .iter()
        .map(|seg| span_text(source_text, *seg))
        .filter(|seg| !seg.is_empty())
        .collect::<Vec<_>>()
        .join("::");
    let effective_pkg = if ns_prefix.is_empty() {
        file_pkg.to_string()
    } else {
        ns_prefix
    };
    let fqn = join_qualified(&effective_pkg, &short_name);
    let symbol_id = class_decl
        .resolved_symbol_id
        .map(SymbolId)
        .or_else(|| symbol_table.global_names.get(&fqn).copied());
    let is_abstract = class_decl.modifiers.contains(&Modifier::Abstract);
    let super_class_name = class_decl
        .super_class
        .as_ref()
        .and_then(|ty| extract_type_name(ty, source_text));

    let mut fields = Vec::new();
    for member in &class_decl.members {
        if let ClassMember::Field(field_decl) = member {
            if field_decl.modifiers.contains(&Modifier::Static) {
                continue;
            }
            let field_name = span_text(source_text, field_decl.name_span).to_string();
            let field_type = resolve_type_annotation(
                source_id,
                source_text,
                &field_decl.field_type,
                symbol_table,
            );
            let default_value = field_decl
                .initializer
                .as_ref()
                .and_then(|expr| eval_const_expr(expr, source_text, &effective_pkg, enum_index));
            fields.push(AttrFieldInfo {
                name: field_name,
                span: field_decl.span,
                field_type,
                default_value,
            });
        }
    }

    let generic_params = class_decl
        .generic_params
        .iter()
        .map(|param| AttrGenericParam {
            name: span_text(source_text, param.name_span).to_string(),
            bounds: param.bounds.clone(),
        })
        .collect();

    AttrClassInfo {
        symbol_id,
        source_id,
        file_package: effective_pkg,
        fqn,
        short_name,
        decl_span: class_decl.span,
        is_abstract,
        super_class_name,
        generic_params,
        fields,
        raw_meta_attrs: class_decl.attributes.clone(),
    }
}

/// Validates all `Attribute` subclass declarations and resolves every `@Attr(...)` annotation
/// across all non-external ASTs in the compilation context.
pub fn resolve_and_validate_attributes(
    asts: &[Option<ProgramAst>],
    sources: &[String],
    external_source_ids: &HashSet<u16>,
    symbol_table: &SymbolTable,
    layouts: &HashMap<SymbolId, ClassLayout>,
    errors: &mut Vec<(u16, BindingError)>,
) -> ResolvedAttributeMap {
    let enum_index = build_enum_index(asts, sources);
    let mut classes_by_fqn: HashMap<String, AttrClassInfo> = HashMap::new();
    let mut classes_by_short: HashMap<String, Vec<String>> = HashMap::new();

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
            if let Declaration::Class(class_decl) = decl {
                let info = collect_class_info(
                    class_decl,
                    source_id,
                    source_text,
                    &file_pkg,
                    symbol_table,
                    &enum_index,
                );
                classes_by_short
                    .entry(info.short_name.clone())
                    .or_default()
                    .push(info.fqn.clone());
                classes_by_fqn.insert(info.fqn.clone(), info);
            }
        }
    }

    // Identify all Attribute subclasses.
    let mut attr_class_set: HashSet<String> = HashSet::new();
    for fqn in classes_by_fqn.keys() {
        if is_attribute_subclass_fqn(
            fqn,
            &classes_by_fqn,
            &classes_by_short,
            symbol_table,
            layouts,
        ) {
            attr_class_set.insert(fqn.clone());
        }
    }

    // Validate Attribute subclass declarations (must be abstract, constant-compatible field types/defaults).
    for fqn in &attr_class_set {
        let Some(info) = classes_by_fqn.get(fqn) else {
            continue;
        };
        if external_source_ids.contains(&info.source_id) {
            continue;
        }
        if !info.is_abstract {
            errors.push((
                info.source_id,
                BindingError::AttributeMustBeAbstract {
                    class_name: info.short_name.clone(),
                    span: info.decl_span.to_source_span(),
                },
            ));
        }
        if fqn != ATTRIBUTE_BASE_FQN {
            let source_text = sources
                .get(info.source_id as usize)
                .map_or("", String::as_str);
            let Some(program_ast) = asts.get(info.source_id as usize).and_then(Option::as_ref)
            else {
                continue;
            };
            let class_decl = program_ast.declarations.iter().find_map(|decl| match decl {
                Declaration::Class(cls) if cls.span == info.decl_span => Some(cls),
                _ => None,
            });
            for field in &info.fields {
                if generic_param_match(&field.field_type, &info.generic_params).is_some() {
                    continue;
                }
                if !is_valid_attribute_field_type(&field.field_type, symbol_table) {
                    errors.push((
                        info.source_id,
                        BindingError::InvalidAttributeFieldType {
                            class_name: info.short_name.clone(),
                            field_name: field.name.clone(),
                            found: field.field_type.to_string(),
                            span: field.span.to_source_span(),
                        },
                    ));
                } else if let Some(cls) = class_decl
                    && let Some(field_decl) = cls.members.iter().find_map(|member| match member {
                        ClassMember::Field(fld) if fld.span == field.span => Some(fld),
                        _ => None,
                    })
                    && let Some(init_expr) = &field_decl.initializer
                {
                    match eval_const_expr(init_expr, source_text, &info.file_package, &enum_index) {
                        None => errors.push((
                            info.source_id,
                            BindingError::NonConstantAttributeArg {
                                attr_name: info.short_name.clone(),
                                span: init_expr.span().to_source_span(),
                            },
                        )),
                        Some(val) if !value_matches_type(&val, &field.field_type) => {
                            errors.push((
                                info.source_id,
                                BindingError::TypeMismatch {
                                    expected: field.field_type.to_string(),
                                    found: value_type_label(&val),
                                    span: init_expr.span().to_source_span(),
                                },
                            ));
                        }
                        Some(_) => {}
                    }
                }
            }
        }
    }

    // Build meta-attribute dependency graph for cycle detection.
    let mut meta_deps: HashMap<String, Vec<(String, u16, Span)>> = HashMap::new();
    for fqn in &attr_class_set {
        let Some(info) = classes_by_fqn.get(fqn) else {
            continue;
        };
        let mut deps = Vec::new();
        for attr in &info.raw_meta_attrs {
            if let Some(target_fqn) = resolve_attr_class_fqn(
                attr,
                info.source_id,
                &info.file_package,
                symbol_table,
                &classes_by_fqn,
                &classes_by_short,
            ) && attr_class_set.contains(&target_fqn)
                && !is_meta_attribute_fqn(&target_fqn)
            {
                deps.push((target_fqn, info.source_id, attr.span));
            }
        }
        meta_deps.insert(fqn.clone(), deps);
    }

    let mut visiting = HashSet::new();
    let mut visited = HashSet::new();
    let mut reported_cycles = HashSet::new();
    let mut sorted_attr_fqns: Vec<String> = attr_class_set.iter().cloned().collect();
    sorted_attr_fqns.sort();
    for fqn in &sorted_attr_fqns {
        check_meta_attribute_cycle(
            fqn,
            &meta_deps,
            &mut visiting,
            &mut visited,
            &mut reported_cycles,
            errors,
        );
    }

    // First pass: extract @Retention, @Target, @Repeatable, @Requires, @ConflictsWith and direct meta-attributes.
    let mut attr_metas: HashMap<String, AttrClassMeta> = HashMap::new();
    for fqn in &sorted_attr_fqns {
        let Some(info) = classes_by_fqn.get(fqn) else {
            continue;
        };
        let source_text = sources
            .get(info.source_id as usize)
            .map_or("", String::as_str);
        let mut meta = AttrClassMeta::default();
        let mut explicit_targets = Vec::new();
        let is_external = external_source_ids.contains(&info.source_id);

        for attr in &info.raw_meta_attrs {
            let Some(target_fqn) = resolve_attr_class_fqn(
                attr,
                info.source_id,
                &info.file_package,
                symbol_table,
                &classes_by_fqn,
                &classes_by_short,
            ) else {
                continue;
            };
            let Some(target_info) = classes_by_fqn.get(&target_fqn) else {
                continue;
            };
            let mut scratch_errors = Vec::new();
            let temp_meta = AttrClassMeta::default();
            let rec_opt = if !is_external && is_meta_attribute_fqn(&target_fqn) {
                build_attr_record_from_annotation(
                    attr,
                    target_info,
                    &temp_meta,
                    info.source_id,
                    source_text,
                    sources,
                    &info.file_package,
                    symbol_table,
                    layouts,
                    &classes_by_fqn,
                    &classes_by_short,
                    &enum_index,
                    errors,
                )
            } else {
                build_attr_record_from_annotation(
                    attr,
                    target_info,
                    &temp_meta,
                    info.source_id,
                    source_text,
                    sources,
                    &info.file_package,
                    symbol_table,
                    layouts,
                    &classes_by_fqn,
                    &classes_by_short,
                    &enum_index,
                    &mut scratch_errors,
                )
            };
            let Some(rec) = rec_opt else {
                continue;
            };
            match target_fqn.as_str() {
                RETENTION_ATTR_FQN => {
                    if let Some(AttributeValue::Enum { value, .. }) = rec.field("policy")
                        && let Ok(raw) = u8::try_from(*value)
                        && let Some(policy) = AttributeRetention::from_u8(raw)
                    {
                        meta.retention = policy;
                    }
                }
                TARGET_ATTR_FQN => {
                    if let Some(AttributeValue::Enum { value, .. }) = rec.field("target")
                        && let Some(target_kind) = DeclTargetKind::from_discriminant(*value)
                    {
                        explicit_targets.push(target_kind);
                    }
                }
                REPEATABLE_ATTR_FQN => {
                    if let Some(AttributeValue::Int(min_val)) = rec.field("min")
                        && let Ok(parsed_min) = i32::try_from(*min_val)
                    {
                        meta.repeat_min = parsed_min.max(0);
                    }
                    if let Some(AttributeValue::Int(max_val)) = rec.field("max")
                        && let Ok(parsed_max) = i32::try_from(*max_val)
                    {
                        meta.repeat_max = if parsed_max < 0 { -1 } else { parsed_max };
                    }
                }
                REQUIRES_ATTR_FQN => {
                    if let Some(req_fqn) = rec.type_args.first()
                        && !meta.requires.contains(req_fqn)
                    {
                        meta.requires.push(req_fqn.clone());
                    }
                }
                CONFLICTS_WITH_ATTR_FQN => {
                    if let Some(conflict_fqn) = rec.type_args.first()
                        && !meta.conflicts_with.contains(conflict_fqn)
                    {
                        meta.conflicts_with.push(conflict_fqn.clone());
                    }
                }
                _ if !is_meta_attribute_fqn(&target_fqn) => {
                    meta.flattened_meta_attrs.push(rec);
                }
                _ => {}
            }
        }
        if !explicit_targets.is_empty() {
            meta.allowed_targets = explicit_targets;
        }
        attr_metas.insert(fqn.clone(), meta);
    }

    // Second pass: transitively flatten meta-attributes (skipping cycles).
    let mut flattened_cache: HashMap<String, Vec<AttributeRecord>> = HashMap::new();
    for fqn in &sorted_attr_fqns {
        let mut stack = HashSet::new();
        let expanded = expand_meta_attrs(fqn, &attr_metas, &mut stack, &mut flattened_cache);
        if let Some(meta) = attr_metas.get_mut(fqn) {
            meta.flattened_meta_attrs = expanded;
        }
    }

    // Update retention fields inside flattened meta-attr records.
    let meta_snapshot = attr_metas.clone();
    for meta in attr_metas.values_mut() {
        for rec in &mut meta.flattened_meta_attrs {
            if let Some(target_meta) = meta_snapshot.get(&rec.attr_symbol) {
                rec.retention = target_meta.retention;
                rec.inherited = false;
            }
        }
    }

    // Resolve attributes across all non-external AST declarations.
    let mut resolved = ResolvedAttributeMap::default();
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

        for decl in &program_ast.declarations {
            match decl {
                Declaration::Class(class_decl) => {
                    let cls_name = span_text(source_text, class_decl.name_span);
                    let ns_prefix = class_decl
                        .namespace_path
                        .iter()
                        .map(|seg| span_text(source_text, *seg))
                        .filter(|seg| !seg.is_empty())
                        .collect::<Vec<_>>()
                        .join("::");
                    let eff_pkg = if ns_prefix.is_empty() {
                        file_pkg.as_str()
                    } else {
                        ns_prefix.as_str()
                    };
                    let cls_fqn = join_qualified(eff_pkg, cls_name);
                    let cls_sym = class_decl
                        .resolved_symbol_id
                        .map(SymbolId)
                        .or_else(|| symbol_table.global_names.get(&cls_fqn).copied());

                    if !class_decl.attributes.is_empty() {
                        let recs = resolve_decl_attributes(
                            &class_decl.attributes,
                            DeclTargetKind::Class,
                            attr_class_set.contains(&cls_fqn),
                            source_id,
                            source_text,
                            sources,
                            eff_pkg,
                            symbol_table,
                            layouts,
                            &enum_index,
                            &classes_by_fqn,
                            &classes_by_short,
                            &attr_class_set,
                            &attr_metas,
                            errors,
                        );
                        if !recs.is_empty() {
                            resolved
                                .by_decl_span
                                .insert((source_id, class_decl.span), recs.clone());
                            resolved.by_class_fqn.insert(cls_fqn.clone(), recs.clone());
                            if let Some(sym_id) = cls_sym {
                                resolved.by_symbol.insert(sym_id, recs);
                            }
                        }
                    }

                    for member in &class_decl.members {
                        match member {
                            ClassMember::Field(field_decl) => {
                                if !field_decl.attributes.is_empty() {
                                    let field_name =
                                        span_text(source_text, field_decl.name_span).to_string();
                                    let recs = resolve_decl_attributes(
                                        &field_decl.attributes,
                                        DeclTargetKind::Field,
                                        false,
                                        source_id,
                                        source_text,
                                        sources,
                                        eff_pkg,
                                        symbol_table,
                                        layouts,
                                        &enum_index,
                                        &classes_by_fqn,
                                        &classes_by_short,
                                        &attr_class_set,
                                        &attr_metas,
                                        errors,
                                    );
                                    if !recs.is_empty() {
                                        resolved
                                            .by_decl_span
                                            .insert((source_id, field_decl.span), recs.clone());
                                        resolved.by_field_fqn.insert(
                                            (cls_fqn.clone(), field_name.clone()),
                                            recs.clone(),
                                        );
                                        let member_fqn = format!("{cls_fqn}::{field_name}");
                                        if let Some(sym_id) =
                                            symbol_table.global_names.get(&member_fqn).copied()
                                        {
                                            resolved.by_symbol.insert(sym_id, recs);
                                        }
                                    }
                                }
                            }
                            ClassMember::Method(method_decl) => {
                                let m_name = span_text(source_text, method_decl.name_span);
                                let m_fqn = format!("{cls_fqn}::{m_name}");
                                let m_sym = method_decl
                                    .resolved_symbol_id
                                    .map(SymbolId)
                                    .or_else(|| symbol_table.global_names.get(&m_fqn).copied());
                                if !method_decl.attributes.is_empty() {
                                    let recs = resolve_decl_attributes(
                                        &method_decl.attributes,
                                        DeclTargetKind::Method,
                                        false,
                                        source_id,
                                        source_text,
                                        sources,
                                        eff_pkg,
                                        symbol_table,
                                        layouts,
                                        &enum_index,
                                        &classes_by_fqn,
                                        &classes_by_short,
                                        &attr_class_set,
                                        &attr_metas,
                                        errors,
                                    );
                                    if !recs.is_empty() {
                                        if extract_entry_point_priority(&recs).is_some() {
                                            validate_entry_point_method(
                                                method_decl,
                                                true,
                                                &m_fqn,
                                                source_id,
                                                source_text,
                                                symbol_table,
                                                errors,
                                            );
                                        }
                                        resolved
                                            .by_decl_span
                                            .insert((source_id, method_decl.span), recs.clone());
                                        resolved.by_method_fqn.insert(m_fqn.clone(), recs.clone());
                                        if let Some(sym_id) = m_sym {
                                            resolved.by_symbol.insert(sym_id, recs);
                                        }
                                    }
                                }
                                resolve_param_attrs(
                                    &method_decl.parameters,
                                    m_sym,
                                    &m_fqn,
                                    source_id,
                                    source_text,
                                    sources,
                                    eff_pkg,
                                    symbol_table,
                                    layouts,
                                    &enum_index,
                                    &classes_by_fqn,
                                    &classes_by_short,
                                    &attr_class_set,
                                    &attr_metas,
                                    &mut resolved,
                                    errors,
                                );
                                if let Some(body) = &method_decl.body {
                                    let mut next_block_idx = 0u32;
                                    resolve_block_attrs(
                                        body,
                                        &mut next_block_idx,
                                        &m_fqn,
                                        source_id,
                                        source_text,
                                        sources,
                                        eff_pkg,
                                        symbol_table,
                                        layouts,
                                        &enum_index,
                                        &classes_by_fqn,
                                        &classes_by_short,
                                        &attr_class_set,
                                        &attr_metas,
                                        &mut resolved,
                                        errors,
                                    );
                                }
                            }
                            ClassMember::Constructor(ctor_decl) => {
                                let c_fqn =
                                    format!("{cls_fqn}::@ctor/{}", ctor_decl.parameters.len());
                                let c_sym = symbol_table.global_names.get(&c_fqn).copied();
                                if !ctor_decl.attributes.is_empty() {
                                    let recs = resolve_decl_attributes(
                                        &ctor_decl.attributes,
                                        DeclTargetKind::Constructor,
                                        false,
                                        source_id,
                                        source_text,
                                        sources,
                                        eff_pkg,
                                        symbol_table,
                                        layouts,
                                        &enum_index,
                                        &classes_by_fqn,
                                        &classes_by_short,
                                        &attr_class_set,
                                        &attr_metas,
                                        errors,
                                    );
                                    if !recs.is_empty() {
                                        resolved
                                            .by_decl_span
                                            .insert((source_id, ctor_decl.span), recs.clone());
                                        resolved.by_method_fqn.insert(c_fqn.clone(), recs.clone());
                                        if let Some(sym_id) = c_sym {
                                            resolved.by_symbol.insert(sym_id, recs);
                                        }
                                    }
                                }
                                resolve_param_attrs(
                                    &ctor_decl.parameters,
                                    c_sym,
                                    &c_fqn,
                                    source_id,
                                    source_text,
                                    sources,
                                    eff_pkg,
                                    symbol_table,
                                    layouts,
                                    &enum_index,
                                    &classes_by_fqn,
                                    &classes_by_short,
                                    &attr_class_set,
                                    &attr_metas,
                                    &mut resolved,
                                    errors,
                                );
                                let mut next_block_idx = 0u32;
                                resolve_block_attrs(
                                    &ctor_decl.body,
                                    &mut next_block_idx,
                                    &c_fqn,
                                    source_id,
                                    source_text,
                                    sources,
                                    eff_pkg,
                                    symbol_table,
                                    layouts,
                                    &enum_index,
                                    &classes_by_fqn,
                                    &classes_by_short,
                                    &attr_class_set,
                                    &attr_metas,
                                    &mut resolved,
                                    errors,
                                );
                            }
                            ClassMember::Destructor(dtor_decl) => {
                                let dtor_fqn = format!("{cls_fqn}::@dtor");
                                if !dtor_decl.attributes.is_empty() {
                                    let recs = resolve_decl_attributes(
                                        &dtor_decl.attributes,
                                        DeclTargetKind::Destructor,
                                        false,
                                        source_id,
                                        source_text,
                                        sources,
                                        eff_pkg,
                                        symbol_table,
                                        layouts,
                                        &enum_index,
                                        &classes_by_fqn,
                                        &classes_by_short,
                                        &attr_class_set,
                                        &attr_metas,
                                        errors,
                                    );
                                    if !recs.is_empty() {
                                        resolved
                                            .by_decl_span
                                            .insert((source_id, dtor_decl.span), recs);
                                    }
                                }
                                let mut next_block_idx = 0u32;
                                resolve_block_attrs(
                                    &dtor_decl.body,
                                    &mut next_block_idx,
                                    &dtor_fqn,
                                    source_id,
                                    source_text,
                                    sources,
                                    eff_pkg,
                                    symbol_table,
                                    layouts,
                                    &enum_index,
                                    &classes_by_fqn,
                                    &classes_by_short,
                                    &attr_class_set,
                                    &attr_metas,
                                    &mut resolved,
                                    errors,
                                );
                            }
                            ClassMember::Operator(op_decl) => {
                                let op_text = span_text(source_text, op_decl.operator_span);
                                let op_fqn = format!(
                                    "{cls_fqn}::@op_{op_text}/{}",
                                    op_decl.parameters.len()
                                );
                                let op_sym = symbol_table.global_names.get(&op_fqn).copied();
                                if !op_decl.attributes.is_empty() {
                                    let recs = resolve_decl_attributes(
                                        &op_decl.attributes,
                                        DeclTargetKind::Operator,
                                        false,
                                        source_id,
                                        source_text,
                                        sources,
                                        eff_pkg,
                                        symbol_table,
                                        layouts,
                                        &enum_index,
                                        &classes_by_fqn,
                                        &classes_by_short,
                                        &attr_class_set,
                                        &attr_metas,
                                        errors,
                                    );
                                    if !recs.is_empty() {
                                        resolved
                                            .by_decl_span
                                            .insert((source_id, op_decl.span), recs.clone());
                                        resolved.by_method_fqn.insert(op_fqn.clone(), recs.clone());
                                        if let Some(sym_id) = op_sym {
                                            resolved.by_symbol.insert(sym_id, recs);
                                        }
                                    }
                                }
                                resolve_param_attrs(
                                    &op_decl.parameters,
                                    op_sym,
                                    &op_fqn,
                                    source_id,
                                    source_text,
                                    sources,
                                    eff_pkg,
                                    symbol_table,
                                    layouts,
                                    &enum_index,
                                    &classes_by_fqn,
                                    &classes_by_short,
                                    &attr_class_set,
                                    &attr_metas,
                                    &mut resolved,
                                    errors,
                                );
                                let mut next_block_idx = 0u32;
                                resolve_block_attrs(
                                    &op_decl.body,
                                    &mut next_block_idx,
                                    &op_fqn,
                                    source_id,
                                    source_text,
                                    sources,
                                    eff_pkg,
                                    symbol_table,
                                    layouts,
                                    &enum_index,
                                    &classes_by_fqn,
                                    &classes_by_short,
                                    &attr_class_set,
                                    &attr_metas,
                                    &mut resolved,
                                    errors,
                                );
                            }
                            ClassMember::Class(nested_class) => {
                                let n_name = span_text(source_text, nested_class.name_span);
                                let n_fqn = format!("{cls_fqn}::{n_name}");
                                let n_sym = nested_class
                                    .resolved_symbol_id
                                    .map(SymbolId)
                                    .or_else(|| symbol_table.global_names.get(&n_fqn).copied());
                                if !nested_class.attributes.is_empty() {
                                    let recs = resolve_decl_attributes(
                                        &nested_class.attributes,
                                        DeclTargetKind::Class,
                                        attr_class_set.contains(&n_fqn),
                                        source_id,
                                        source_text,
                                        sources,
                                        eff_pkg,
                                        symbol_table,
                                        layouts,
                                        &enum_index,
                                        &classes_by_fqn,
                                        &classes_by_short,
                                        &attr_class_set,
                                        &attr_metas,
                                        errors,
                                    );
                                    if !recs.is_empty() {
                                        resolved
                                            .by_decl_span
                                            .insert((source_id, nested_class.span), recs.clone());
                                        resolved.by_class_fqn.insert(n_fqn.clone(), recs.clone());
                                        if let Some(sym_id) = n_sym {
                                            resolved.by_symbol.insert(sym_id, recs);
                                        }
                                    }
                                }
                                resolve_nested_class_members(
                                    nested_class,
                                    &n_fqn,
                                    source_id,
                                    source_text,
                                    sources,
                                    eff_pkg,
                                    symbol_table,
                                    layouts,
                                    &enum_index,
                                    &classes_by_fqn,
                                    &classes_by_short,
                                    &attr_class_set,
                                    &attr_metas,
                                    &mut resolved,
                                    errors,
                                    0,
                                );
                            }
                            ClassMember::Interface(nested_iface) => {
                                resolve_interface_attrs(
                                    nested_iface,
                                    &cls_fqn,
                                    source_id,
                                    source_text,
                                    sources,
                                    eff_pkg,
                                    symbol_table,
                                    layouts,
                                    &enum_index,
                                    &classes_by_fqn,
                                    &classes_by_short,
                                    &attr_class_set,
                                    &attr_metas,
                                    &mut resolved,
                                    errors,
                                );
                            }
                            ClassMember::Enum(nested_enum) => {
                                resolve_enum_attrs(
                                    nested_enum,
                                    &cls_fqn,
                                    source_id,
                                    source_text,
                                    sources,
                                    eff_pkg,
                                    symbol_table,
                                    layouts,
                                    &enum_index,
                                    &classes_by_fqn,
                                    &classes_by_short,
                                    &attr_class_set,
                                    &attr_metas,
                                    &mut resolved,
                                    errors,
                                );
                            }
                        }
                    }
                }
                Declaration::Interface(iface_decl) => {
                    let iface_name = span_text(source_text, iface_decl.name_span);
                    let iface_fqn = join_qualified(&file_pkg, iface_name);
                    let iface_sym = iface_decl
                        .resolved_symbol_id
                        .map(SymbolId)
                        .or_else(|| symbol_table.global_names.get(&iface_fqn).copied());
                    if !iface_decl.attributes.is_empty() {
                        let recs = resolve_decl_attributes(
                            &iface_decl.attributes,
                            DeclTargetKind::Interface,
                            false,
                            source_id,
                            source_text,
                            sources,
                            &file_pkg,
                            symbol_table,
                            layouts,
                            &enum_index,
                            &classes_by_fqn,
                            &classes_by_short,
                            &attr_class_set,
                            &attr_metas,
                            errors,
                        );
                        if !recs.is_empty() {
                            resolved
                                .by_decl_span
                                .insert((source_id, iface_decl.span), recs.clone());
                            resolved
                                .by_interface_fqn
                                .insert(iface_fqn.clone(), recs.clone());
                            if let Some(sym_id) = iface_sym {
                                resolved.by_symbol.insert(sym_id, recs);
                            }
                        }
                    }
                    for method_decl in &iface_decl.methods {
                        let m_name = span_text(source_text, method_decl.name_span);
                        let m_fqn = format!("{iface_fqn}::{m_name}");
                        let m_sym = method_decl
                            .resolved_symbol_id
                            .map(SymbolId)
                            .or_else(|| symbol_table.global_names.get(&m_fqn).copied());
                        if !method_decl.attributes.is_empty() {
                            let recs = resolve_decl_attributes(
                                &method_decl.attributes,
                                DeclTargetKind::Method,
                                false,
                                source_id,
                                source_text,
                                sources,
                                &file_pkg,
                                symbol_table,
                                layouts,
                                &enum_index,
                                &classes_by_fqn,
                                &classes_by_short,
                                &attr_class_set,
                                &attr_metas,
                                errors,
                            );
                            if !recs.is_empty() {
                                resolved
                                    .by_decl_span
                                    .insert((source_id, method_decl.span), recs.clone());
                                resolved.by_method_fqn.insert(m_fqn.clone(), recs.clone());
                                if let Some(sym_id) = m_sym {
                                    resolved.by_symbol.insert(sym_id, recs);
                                }
                            }
                        }
                        resolve_param_attrs(
                            &method_decl.parameters,
                            m_sym,
                            &m_fqn,
                            source_id,
                            source_text,
                            sources,
                            &file_pkg,
                            symbol_table,
                            layouts,
                            &enum_index,
                            &classes_by_fqn,
                            &classes_by_short,
                            &attr_class_set,
                            &attr_metas,
                            &mut resolved,
                            errors,
                        );
                    }
                }
                Declaration::Enum(enum_decl) => {
                    let enum_name = span_text(source_text, enum_decl.name_span);
                    let enum_fqn = join_qualified(&file_pkg, enum_name);
                    let enum_sym = enum_decl
                        .resolved_symbol_id
                        .map(SymbolId)
                        .or_else(|| symbol_table.global_names.get(&enum_fqn).copied());
                    if !enum_decl.attributes.is_empty() {
                        let recs = resolve_decl_attributes(
                            &enum_decl.attributes,
                            DeclTargetKind::Enum,
                            false,
                            source_id,
                            source_text,
                            sources,
                            &file_pkg,
                            symbol_table,
                            layouts,
                            &enum_index,
                            &classes_by_fqn,
                            &classes_by_short,
                            &attr_class_set,
                            &attr_metas,
                            errors,
                        );
                        if !recs.is_empty() {
                            resolved
                                .by_decl_span
                                .insert((source_id, enum_decl.span), recs.clone());
                            resolved.by_enum_fqn.insert(enum_fqn.clone(), recs.clone());
                            if let Some(sym_id) = enum_sym {
                                resolved.by_symbol.insert(sym_id, recs);
                            }
                        }
                    }
                    for variant in &enum_decl.variants {
                        if !variant.attributes.is_empty() {
                            let v_name = span_text(source_text, variant.name_span).to_string();
                            let recs = resolve_decl_attributes(
                                &variant.attributes,
                                DeclTargetKind::EnumVariant,
                                false,
                                source_id,
                                source_text,
                                sources,
                                &file_pkg,
                                symbol_table,
                                layouts,
                                &enum_index,
                                &classes_by_fqn,
                                &classes_by_short,
                                &attr_class_set,
                                &attr_metas,
                                errors,
                            );
                            if !recs.is_empty() {
                                resolved
                                    .by_decl_span
                                    .insert((source_id, variant.span), recs.clone());
                                resolved
                                    .by_enum_variant
                                    .insert((enum_fqn.clone(), v_name), recs);
                            }
                        }
                    }
                }
                Declaration::Method(method_decl) => {
                    let m_name = span_text(source_text, method_decl.name_span);
                    let m_fqn = join_qualified(&file_pkg, m_name);
                    let m_sym = method_decl
                        .resolved_symbol_id
                        .map(SymbolId)
                        .or_else(|| symbol_table.global_names.get(&m_fqn).copied());
                    if !method_decl.attributes.is_empty() {
                        let recs = resolve_decl_attributes(
                            &method_decl.attributes,
                            DeclTargetKind::Method,
                            false,
                            source_id,
                            source_text,
                            sources,
                            &file_pkg,
                            symbol_table,
                            layouts,
                            &enum_index,
                            &classes_by_fqn,
                            &classes_by_short,
                            &attr_class_set,
                            &attr_metas,
                            errors,
                        );
                        if !recs.is_empty() {
                            if extract_entry_point_priority(&recs).is_some() {
                                validate_entry_point_method(
                                    method_decl,
                                    false,
                                    &m_fqn,
                                    source_id,
                                    source_text,
                                    symbol_table,
                                    errors,
                                );
                            }
                            resolved
                                .by_decl_span
                                .insert((source_id, method_decl.span), recs.clone());
                            resolved.by_method_fqn.insert(m_fqn.clone(), recs.clone());
                            if let Some(sym_id) = m_sym {
                                resolved.by_symbol.insert(sym_id, recs);
                            }
                        }
                    }
                    resolve_param_attrs(
                        &method_decl.parameters,
                        m_sym,
                        &m_fqn,
                        source_id,
                        source_text,
                        sources,
                        &file_pkg,
                        symbol_table,
                        layouts,
                        &enum_index,
                        &classes_by_fqn,
                        &classes_by_short,
                        &attr_class_set,
                        &attr_metas,
                        &mut resolved,
                        errors,
                    );
                    if let Some(body) = &method_decl.body {
                        let mut next_block_idx = 0u32;
                        resolve_block_attrs(
                            body,
                            &mut next_block_idx,
                            &m_fqn,
                            source_id,
                            source_text,
                            sources,
                            &file_pkg,
                            symbol_table,
                            layouts,
                            &enum_index,
                            &classes_by_fqn,
                            &classes_by_short,
                            &attr_class_set,
                            &attr_metas,
                            &mut resolved,
                            errors,
                        );
                    }
                }
                Declaration::Field(field_decl) => {
                    if !field_decl.attributes.is_empty() {
                        let field_name = span_text(source_text, field_decl.name_span).to_string();
                        let recs = resolve_decl_attributes(
                            &field_decl.attributes,
                            DeclTargetKind::Field,
                            false,
                            source_id,
                            source_text,
                            sources,
                            &file_pkg,
                            symbol_table,
                            layouts,
                            &enum_index,
                            &classes_by_fqn,
                            &classes_by_short,
                            &attr_class_set,
                            &attr_metas,
                            errors,
                        );
                        if !recs.is_empty() {
                            resolved
                                .by_decl_span
                                .insert((source_id, field_decl.span), recs.clone());
                            resolved
                                .by_field_fqn
                                .insert((file_pkg.clone(), field_name.clone()), recs.clone());
                            let fld_fqn = join_qualified(&file_pkg, &field_name);
                            if let Some(sym_id) = symbol_table.global_names.get(&fld_fqn).copied() {
                                resolved.by_symbol.insert(sym_id, recs);
                            }
                        }
                    }
                }
                Declaration::Operator(_)
                | Declaration::Constructor(_)
                | Declaration::Destructor(_) => {}
            }
        }
    }

    resolved
}

#[allow(clippy::too_many_arguments)]
fn resolve_param_attrs(
    params: &[Parameter],
    callable_sym: Option<SymbolId>,
    callable_fqn: &str,
    source_id: u16,
    source_text: &str,
    sources: &[String],
    file_package: &str,
    symbol_table: &SymbolTable,
    layouts: &HashMap<SymbolId, ClassLayout>,
    enum_index: &EnumConstIndex,
    classes_by_fqn: &HashMap<String, AttrClassInfo>,
    classes_by_short: &HashMap<String, Vec<String>>,
    attr_class_set: &HashSet<String>,
    attr_metas: &HashMap<String, AttrClassMeta>,
    resolved: &mut ResolvedAttributeMap,
    errors: &mut Vec<(u16, BindingError)>,
) {
    for (param_idx, param) in params.iter().enumerate() {
        if param.attributes.is_empty() {
            continue;
        }
        let Ok(param_index) = u32::try_from(param_idx) else {
            break;
        };
        let recs = resolve_decl_attributes(
            &param.attributes,
            DeclTargetKind::Parameter,
            false,
            source_id,
            source_text,
            sources,
            file_package,
            symbol_table,
            layouts,
            enum_index,
            classes_by_fqn,
            classes_by_short,
            attr_class_set,
            attr_metas,
            errors,
        );
        if !recs.is_empty() {
            resolved
                .by_decl_span
                .insert((source_id, param.span), recs.clone());
            resolved
                .by_param_fqn
                .insert((callable_fqn.to_string(), param_index), recs.clone());
            if let Some(sym_id) = callable_sym {
                resolved.by_parameter.insert((sym_id, param_index), recs);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn resolve_nested_class_members(
    class_decl: &ClassDeclaration,
    cls_fqn: &str,
    source_id: u16,
    source_text: &str,
    sources: &[String],
    eff_pkg: &str,
    symbol_table: &SymbolTable,
    layouts: &HashMap<SymbolId, ClassLayout>,
    enum_index: &EnumConstIndex,
    classes_by_fqn: &HashMap<String, AttrClassInfo>,
    classes_by_short: &HashMap<String, Vec<String>>,
    attr_class_set: &HashSet<String>,
    attr_metas: &HashMap<String, AttrClassMeta>,
    resolved: &mut ResolvedAttributeMap,
    errors: &mut Vec<(u16, BindingError)>,
    depth: usize,
) {
    const MAX_NESTED_CLASS_DEPTH: usize = 64;
    if depth >= MAX_NESTED_CLASS_DEPTH {
        return;
    }
    for member in &class_decl.members {
        match member {
            ClassMember::Field(field_decl) => {
                if !field_decl.attributes.is_empty() {
                    let field_name = span_text(source_text, field_decl.name_span).to_string();
                    let recs = resolve_decl_attributes(
                        &field_decl.attributes,
                        DeclTargetKind::Field,
                        false,
                        source_id,
                        source_text,
                        sources,
                        eff_pkg,
                        symbol_table,
                        layouts,
                        enum_index,
                        classes_by_fqn,
                        classes_by_short,
                        attr_class_set,
                        attr_metas,
                        errors,
                    );
                    if !recs.is_empty() {
                        resolved
                            .by_decl_span
                            .insert((source_id, field_decl.span), recs.clone());
                        resolved
                            .by_field_fqn
                            .insert((cls_fqn.to_string(), field_name.clone()), recs.clone());
                        let member_fqn = format!("{cls_fqn}::{field_name}");
                        if let Some(sym_id) = symbol_table.global_names.get(&member_fqn).copied() {
                            resolved.by_symbol.insert(sym_id, recs);
                        }
                    }
                }
            }
            ClassMember::Method(method_decl) => {
                let m_name = span_text(source_text, method_decl.name_span);
                let m_fqn = format!("{cls_fqn}::{m_name}");
                let m_sym = method_decl
                    .resolved_symbol_id
                    .map(SymbolId)
                    .or_else(|| symbol_table.global_names.get(&m_fqn).copied());
                if !method_decl.attributes.is_empty() {
                    let recs = resolve_decl_attributes(
                        &method_decl.attributes,
                        DeclTargetKind::Method,
                        false,
                        source_id,
                        source_text,
                        sources,
                        eff_pkg,
                        symbol_table,
                        layouts,
                        enum_index,
                        classes_by_fqn,
                        classes_by_short,
                        attr_class_set,
                        attr_metas,
                        errors,
                    );
                    if !recs.is_empty() {
                        resolved
                            .by_decl_span
                            .insert((source_id, method_decl.span), recs.clone());
                        resolved.by_method_fqn.insert(m_fqn.clone(), recs.clone());
                        if let Some(sym_id) = m_sym {
                            resolved.by_symbol.insert(sym_id, recs);
                        }
                    }
                }
                resolve_param_attrs(
                    &method_decl.parameters,
                    m_sym,
                    &m_fqn,
                    source_id,
                    source_text,
                    sources,
                    eff_pkg,
                    symbol_table,
                    layouts,
                    enum_index,
                    classes_by_fqn,
                    classes_by_short,
                    attr_class_set,
                    attr_metas,
                    resolved,
                    errors,
                );
                if let Some(body) = &method_decl.body {
                    let mut next_block_idx = 0u32;
                    resolve_block_attrs(
                        body,
                        &mut next_block_idx,
                        &m_fqn,
                        source_id,
                        source_text,
                        sources,
                        eff_pkg,
                        symbol_table,
                        layouts,
                        enum_index,
                        classes_by_fqn,
                        classes_by_short,
                        attr_class_set,
                        attr_metas,
                        resolved,
                        errors,
                    );
                }
            }
            ClassMember::Constructor(ctor_decl) => {
                let c_fqn = format!("{cls_fqn}::@ctor/{}", ctor_decl.parameters.len());
                let c_sym = symbol_table.global_names.get(&c_fqn).copied();
                if !ctor_decl.attributes.is_empty() {
                    let recs = resolve_decl_attributes(
                        &ctor_decl.attributes,
                        DeclTargetKind::Constructor,
                        false,
                        source_id,
                        source_text,
                        sources,
                        eff_pkg,
                        symbol_table,
                        layouts,
                        enum_index,
                        classes_by_fqn,
                        classes_by_short,
                        attr_class_set,
                        attr_metas,
                        errors,
                    );
                    if !recs.is_empty() {
                        resolved
                            .by_decl_span
                            .insert((source_id, ctor_decl.span), recs.clone());
                        resolved.by_method_fqn.insert(c_fqn.clone(), recs.clone());
                        if let Some(sym_id) = c_sym {
                            resolved.by_symbol.insert(sym_id, recs);
                        }
                    }
                }
                resolve_param_attrs(
                    &ctor_decl.parameters,
                    c_sym,
                    &c_fqn,
                    source_id,
                    source_text,
                    sources,
                    eff_pkg,
                    symbol_table,
                    layouts,
                    enum_index,
                    classes_by_fqn,
                    classes_by_short,
                    attr_class_set,
                    attr_metas,
                    resolved,
                    errors,
                );
                let mut next_block_idx = 0u32;
                resolve_block_attrs(
                    &ctor_decl.body,
                    &mut next_block_idx,
                    &c_fqn,
                    source_id,
                    source_text,
                    sources,
                    eff_pkg,
                    symbol_table,
                    layouts,
                    enum_index,
                    classes_by_fqn,
                    classes_by_short,
                    attr_class_set,
                    attr_metas,
                    resolved,
                    errors,
                );
            }
            ClassMember::Destructor(dtor_decl) => {
                let dtor_fqn = format!("{cls_fqn}::@dtor");
                if !dtor_decl.attributes.is_empty() {
                    let recs = resolve_decl_attributes(
                        &dtor_decl.attributes,
                        DeclTargetKind::Destructor,
                        false,
                        source_id,
                        source_text,
                        sources,
                        eff_pkg,
                        symbol_table,
                        layouts,
                        enum_index,
                        classes_by_fqn,
                        classes_by_short,
                        attr_class_set,
                        attr_metas,
                        errors,
                    );
                    if !recs.is_empty() {
                        resolved
                            .by_decl_span
                            .insert((source_id, dtor_decl.span), recs);
                    }
                }
                let mut next_block_idx = 0u32;
                resolve_block_attrs(
                    &dtor_decl.body,
                    &mut next_block_idx,
                    &dtor_fqn,
                    source_id,
                    source_text,
                    sources,
                    eff_pkg,
                    symbol_table,
                    layouts,
                    enum_index,
                    classes_by_fqn,
                    classes_by_short,
                    attr_class_set,
                    attr_metas,
                    resolved,
                    errors,
                );
            }
            ClassMember::Operator(op_decl) => {
                let op_text = span_text(source_text, op_decl.operator_span);
                let op_fqn = format!("{cls_fqn}::@op_{op_text}/{}", op_decl.parameters.len());
                let op_sym = symbol_table.global_names.get(&op_fqn).copied();
                if !op_decl.attributes.is_empty() {
                    let recs = resolve_decl_attributes(
                        &op_decl.attributes,
                        DeclTargetKind::Operator,
                        false,
                        source_id,
                        source_text,
                        sources,
                        eff_pkg,
                        symbol_table,
                        layouts,
                        enum_index,
                        classes_by_fqn,
                        classes_by_short,
                        attr_class_set,
                        attr_metas,
                        errors,
                    );
                    if !recs.is_empty() {
                        resolved
                            .by_decl_span
                            .insert((source_id, op_decl.span), recs.clone());
                        resolved.by_method_fqn.insert(op_fqn.clone(), recs.clone());
                        if let Some(sym_id) = op_sym {
                            resolved.by_symbol.insert(sym_id, recs);
                        }
                    }
                }
                resolve_param_attrs(
                    &op_decl.parameters,
                    op_sym,
                    &op_fqn,
                    source_id,
                    source_text,
                    sources,
                    eff_pkg,
                    symbol_table,
                    layouts,
                    enum_index,
                    classes_by_fqn,
                    classes_by_short,
                    attr_class_set,
                    attr_metas,
                    resolved,
                    errors,
                );
                let mut next_block_idx = 0u32;
                resolve_block_attrs(
                    &op_decl.body,
                    &mut next_block_idx,
                    &op_fqn,
                    source_id,
                    source_text,
                    sources,
                    eff_pkg,
                    symbol_table,
                    layouts,
                    enum_index,
                    classes_by_fqn,
                    classes_by_short,
                    attr_class_set,
                    attr_metas,
                    resolved,
                    errors,
                );
            }
            ClassMember::Class(nested_class) => {
                let n_name = span_text(source_text, nested_class.name_span);
                let n_fqn = format!("{cls_fqn}::{n_name}");
                let n_sym = nested_class
                    .resolved_symbol_id
                    .map(SymbolId)
                    .or_else(|| symbol_table.global_names.get(&n_fqn).copied());
                if !nested_class.attributes.is_empty() {
                    let recs = resolve_decl_attributes(
                        &nested_class.attributes,
                        DeclTargetKind::Class,
                        attr_class_set.contains(&n_fqn),
                        source_id,
                        source_text,
                        sources,
                        eff_pkg,
                        symbol_table,
                        layouts,
                        enum_index,
                        classes_by_fqn,
                        classes_by_short,
                        attr_class_set,
                        attr_metas,
                        errors,
                    );
                    if !recs.is_empty() {
                        resolved
                            .by_decl_span
                            .insert((source_id, nested_class.span), recs.clone());
                        resolved.by_class_fqn.insert(n_fqn.clone(), recs.clone());
                        if let Some(sym_id) = n_sym {
                            resolved.by_symbol.insert(sym_id, recs);
                        }
                    }
                }
                resolve_nested_class_members(
                    nested_class,
                    &n_fqn,
                    source_id,
                    source_text,
                    sources,
                    eff_pkg,
                    symbol_table,
                    layouts,
                    enum_index,
                    classes_by_fqn,
                    classes_by_short,
                    attr_class_set,
                    attr_metas,
                    resolved,
                    errors,
                    depth + 1,
                );
            }
            ClassMember::Interface(nested_iface) => {
                resolve_interface_attrs(
                    nested_iface,
                    cls_fqn,
                    source_id,
                    source_text,
                    sources,
                    eff_pkg,
                    symbol_table,
                    layouts,
                    enum_index,
                    classes_by_fqn,
                    classes_by_short,
                    attr_class_set,
                    attr_metas,
                    resolved,
                    errors,
                );
            }
            ClassMember::Enum(nested_enum) => {
                resolve_enum_attrs(
                    nested_enum,
                    cls_fqn,
                    source_id,
                    source_text,
                    sources,
                    eff_pkg,
                    symbol_table,
                    layouts,
                    enum_index,
                    classes_by_fqn,
                    classes_by_short,
                    attr_class_set,
                    attr_metas,
                    resolved,
                    errors,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn resolve_interface_attrs(
    iface_decl: &crate::phases::parser::statements::declarations::InterfaceDeclaration,
    owner_fqn: &str,
    source_id: u16,
    source_text: &str,
    sources: &[String],
    eff_pkg: &str,
    symbol_table: &SymbolTable,
    layouts: &HashMap<SymbolId, ClassLayout>,
    enum_index: &EnumConstIndex,
    classes_by_fqn: &HashMap<String, AttrClassInfo>,
    classes_by_short: &HashMap<String, Vec<String>>,
    attr_class_set: &HashSet<String>,
    attr_metas: &HashMap<String, AttrClassMeta>,
    resolved: &mut ResolvedAttributeMap,
    errors: &mut Vec<(u16, BindingError)>,
) {
    let iface_name = span_text(source_text, iface_decl.name_span);
    let iface_fqn = format!("{owner_fqn}::{iface_name}");
    let iface_sym = iface_decl
        .resolved_symbol_id
        .map(SymbolId)
        .or_else(|| symbol_table.global_names.get(&iface_fqn).copied());
    if !iface_decl.attributes.is_empty() {
        let recs = resolve_decl_attributes(
            &iface_decl.attributes,
            DeclTargetKind::Interface,
            false,
            source_id,
            source_text,
            sources,
            eff_pkg,
            symbol_table,
            layouts,
            enum_index,
            classes_by_fqn,
            classes_by_short,
            attr_class_set,
            attr_metas,
            errors,
        );
        if !recs.is_empty() {
            resolved
                .by_decl_span
                .insert((source_id, iface_decl.span), recs.clone());
            resolved
                .by_interface_fqn
                .insert(iface_fqn.clone(), recs.clone());
            if let Some(sym_id) = iface_sym {
                resolved.by_symbol.insert(sym_id, recs);
            }
        }
    }
    for method_decl in &iface_decl.methods {
        let m_name = span_text(source_text, method_decl.name_span);
        let m_fqn = format!("{iface_fqn}::{m_name}");
        let m_sym = method_decl
            .resolved_symbol_id
            .map(SymbolId)
            .or_else(|| symbol_table.global_names.get(&m_fqn).copied());
        if !method_decl.attributes.is_empty() {
            let recs = resolve_decl_attributes(
                &method_decl.attributes,
                DeclTargetKind::Method,
                false,
                source_id,
                source_text,
                sources,
                eff_pkg,
                symbol_table,
                layouts,
                enum_index,
                classes_by_fqn,
                classes_by_short,
                attr_class_set,
                attr_metas,
                errors,
            );
            if !recs.is_empty() {
                resolved
                    .by_decl_span
                    .insert((source_id, method_decl.span), recs.clone());
                resolved.by_method_fqn.insert(m_fqn.clone(), recs.clone());
                if let Some(sym_id) = m_sym {
                    resolved.by_symbol.insert(sym_id, recs);
                }
            }
        }
        resolve_param_attrs(
            &method_decl.parameters,
            m_sym,
            &m_fqn,
            source_id,
            source_text,
            sources,
            eff_pkg,
            symbol_table,
            layouts,
            enum_index,
            classes_by_fqn,
            classes_by_short,
            attr_class_set,
            attr_metas,
            resolved,
            errors,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn resolve_enum_attrs(
    enum_decl: &crate::phases::parser::statements::declarations::EnumDeclaration,
    owner_fqn: &str,
    source_id: u16,
    source_text: &str,
    sources: &[String],
    eff_pkg: &str,
    symbol_table: &SymbolTable,
    layouts: &HashMap<SymbolId, ClassLayout>,
    enum_index: &EnumConstIndex,
    classes_by_fqn: &HashMap<String, AttrClassInfo>,
    classes_by_short: &HashMap<String, Vec<String>>,
    attr_class_set: &HashSet<String>,
    attr_metas: &HashMap<String, AttrClassMeta>,
    resolved: &mut ResolvedAttributeMap,
    errors: &mut Vec<(u16, BindingError)>,
) {
    let enum_name = span_text(source_text, enum_decl.name_span);
    let enum_fqn = format!("{owner_fqn}::{enum_name}");
    let enum_sym = enum_decl
        .resolved_symbol_id
        .map(SymbolId)
        .or_else(|| symbol_table.global_names.get(&enum_fqn).copied());
    if !enum_decl.attributes.is_empty() {
        let recs = resolve_decl_attributes(
            &enum_decl.attributes,
            DeclTargetKind::Enum,
            false,
            source_id,
            source_text,
            sources,
            eff_pkg,
            symbol_table,
            layouts,
            enum_index,
            classes_by_fqn,
            classes_by_short,
            attr_class_set,
            attr_metas,
            errors,
        );
        if !recs.is_empty() {
            resolved
                .by_decl_span
                .insert((source_id, enum_decl.span), recs.clone());
            resolved.by_enum_fqn.insert(enum_fqn.clone(), recs.clone());
            if let Some(sym_id) = enum_sym {
                resolved.by_symbol.insert(sym_id, recs);
            }
        }
    }
    for variant in &enum_decl.variants {
        if !variant.attributes.is_empty() {
            let v_name = span_text(source_text, variant.name_span).to_string();
            let recs = resolve_decl_attributes(
                &variant.attributes,
                DeclTargetKind::EnumVariant,
                false,
                source_id,
                source_text,
                sources,
                eff_pkg,
                symbol_table,
                layouts,
                enum_index,
                classes_by_fqn,
                classes_by_short,
                attr_class_set,
                attr_metas,
                errors,
            );
            if !recs.is_empty() {
                resolved
                    .by_decl_span
                    .insert((source_id, variant.span), recs.clone());
                resolved
                    .by_enum_variant
                    .insert((enum_fqn.clone(), v_name), recs);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn resolve_block_attrs(
    block: &crate::phases::parser::statements::control_flow::BlockStatement,
    next_block_idx: &mut u32,
    callable_fqn: &str,
    source_id: u16,
    source_text: &str,
    sources: &[String],
    file_package: &str,
    symbol_table: &SymbolTable,
    layouts: &HashMap<SymbolId, ClassLayout>,
    enum_index: &EnumConstIndex,
    classes_by_fqn: &HashMap<String, AttrClassInfo>,
    classes_by_short: &HashMap<String, Vec<String>>,
    attr_class_set: &HashSet<String>,
    attr_metas: &HashMap<String, AttrClassMeta>,
    resolved: &mut ResolvedAttributeMap,
    errors: &mut Vec<(u16, BindingError)>,
) {
    if !block.attributes.is_empty() {
        let recs = resolve_decl_attributes(
            &block.attributes,
            DeclTargetKind::Block,
            false,
            source_id,
            source_text,
            sources,
            file_package,
            symbol_table,
            layouts,
            enum_index,
            classes_by_fqn,
            classes_by_short,
            attr_class_set,
            attr_metas,
            errors,
        );
        if !recs.is_empty() {
            let block_index = *next_block_idx;
            *next_block_idx += 1;
            resolved
                .by_decl_span
                .insert((source_id, block.span), recs.clone());
            resolved
                .block_index_by_span
                .insert((source_id, block.span), block_index);
            resolved
                .by_block_fqn
                .entry(callable_fqn.to_string())
                .or_default()
                .push((block_index, recs));
        }
    }

    for stmt in &block.statements {
        resolve_statement_block_attrs(
            stmt,
            next_block_idx,
            callable_fqn,
            source_id,
            source_text,
            sources,
            file_package,
            symbol_table,
            layouts,
            enum_index,
            classes_by_fqn,
            classes_by_short,
            attr_class_set,
            attr_metas,
            resolved,
            errors,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn resolve_statement_block_attrs(
    stmt: &crate::phases::parser::statements::Statement,
    next_block_idx: &mut u32,
    callable_fqn: &str,
    source_id: u16,
    source_text: &str,
    sources: &[String],
    file_package: &str,
    symbol_table: &SymbolTable,
    layouts: &HashMap<SymbolId, ClassLayout>,
    enum_index: &EnumConstIndex,
    classes_by_fqn: &HashMap<String, AttrClassInfo>,
    classes_by_short: &HashMap<String, Vec<String>>,
    attr_class_set: &HashSet<String>,
    attr_metas: &HashMap<String, AttrClassMeta>,
    resolved: &mut ResolvedAttributeMap,
    errors: &mut Vec<(u16, BindingError)>,
) {
    use crate::phases::parser::statements::Statement;

    let recurse_block =
        |inner: &crate::phases::parser::statements::control_flow::BlockStatement,
         idx: &mut u32,
         res: &mut ResolvedAttributeMap,
         errs: &mut Vec<(u16, BindingError)>| {
            resolve_block_attrs(
                inner,
                idx,
                callable_fqn,
                source_id,
                source_text,
                sources,
                file_package,
                symbol_table,
                layouts,
                enum_index,
                classes_by_fqn,
                classes_by_short,
                attr_class_set,
                attr_metas,
                res,
                errs,
            );
        };
    let recurse_stmt = |inner: &Statement,
                        idx: &mut u32,
                        res: &mut ResolvedAttributeMap,
                        errs: &mut Vec<(u16, BindingError)>| {
        resolve_statement_block_attrs(
            inner,
            idx,
            callable_fqn,
            source_id,
            source_text,
            sources,
            file_package,
            symbol_table,
            layouts,
            enum_index,
            classes_by_fqn,
            classes_by_short,
            attr_class_set,
            attr_metas,
            res,
            errs,
        );
    };

    match stmt {
        Statement::Block(inner) => recurse_block(inner, next_block_idx, resolved, errors),
        Statement::If(if_stmt) => {
            recurse_stmt(&if_stmt.then_branch, next_block_idx, resolved, errors);
            if let Some(else_branch) = &if_stmt.else_branch {
                recurse_stmt(else_branch, next_block_idx, resolved, errors);
            }
        }
        Statement::While(while_stmt) => {
            recurse_stmt(&while_stmt.body, next_block_idx, resolved, errors);
        }
        Statement::DoWhile(do_stmt) => {
            recurse_stmt(&do_stmt.body, next_block_idx, resolved, errors);
        }
        Statement::For(for_stmt) => {
            recurse_stmt(&for_stmt.body, next_block_idx, resolved, errors);
        }
        Statement::Switch(switch_stmt) => {
            for case_clause in &switch_stmt.cases {
                for inner in &case_clause.statements {
                    recurse_stmt(inner, next_block_idx, resolved, errors);
                }
            }
            if let Some(default_stmts) = &switch_stmt.default_case {
                for inner in default_stmts {
                    recurse_stmt(inner, next_block_idx, resolved, errors);
                }
            }
        }
        Statement::Try(try_stmt) => {
            recurse_block(&try_stmt.try_block, next_block_idx, resolved, errors);
            for catch_clause in &try_stmt.catch_clauses {
                recurse_block(&catch_clause.block, next_block_idx, resolved, errors);
            }
            if let Some(finally_block) = &try_stmt.finally_block {
                recurse_block(finally_block, next_block_idx, resolved, errors);
            }
        }
        _ => {}
    }
}

fn expand_meta_attrs(
    fqn: &str,
    attr_metas: &HashMap<String, AttrClassMeta>,
    stack: &mut HashSet<String>,
    cache: &mut HashMap<String, Vec<AttributeRecord>>,
) -> Vec<AttributeRecord> {
    if let Some(cached) = cache.get(fqn) {
        return cached.clone();
    }
    if !stack.insert(fqn.to_string()) {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Some(meta) = attr_metas.get(fqn) {
        for direct in &meta.flattened_meta_attrs {
            out.push(direct.clone());
            let nested = expand_meta_attrs(&direct.attr_symbol, attr_metas, stack, cache);
            out.extend(nested);
        }
    }
    stack.remove(fqn);
    cache.insert(fqn.to_string(), out.clone());
    out
}
