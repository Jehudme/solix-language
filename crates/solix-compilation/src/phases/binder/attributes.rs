//! Attribute annotation resolution, constant expression evaluation, and semantic validation.

#![forbid(unsafe_code)]

use crate::BindingError;
use crate::phases::binder::layout::ClassLayout;
use crate::phases::binder::symbols::{SymbolId, SymbolTable};
use crate::phases::binder::type_resolver::resolve_type_annotation;
use crate::phases::lexing::{Span, TokenKind};
use crate::phases::parser::statements::ProgramAst;
use crate::phases::parser::statements::declarations::{
    AttributeAnnotation, ClassDeclaration, ClassMember, Declaration, EnumDeclaration, Modifier,
    Parameter,
};
use crate::phases::parser::statements::expressions::{Expression, LiteralValue};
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
/// Fully qualified symbol name of the `@Inherited` meta-attribute.
pub const INHERITED_ATTR_FQN: &str = "solix::core::Inherited";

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
    fields: Vec<AttrFieldInfo>,
    raw_meta_attrs: Vec<AttributeAnnotation>,
}

#[derive(Debug, Clone)]
struct AttrClassMeta {
    retention: AttributeRetention,
    allowed_targets: Vec<DeclTargetKind>,
    repeatable: bool,
    inherited: bool,
    flattened_meta_attrs: Vec<AttributeRecord>,
}

impl Default for AttrClassMeta {
    fn default() -> Self {
        Self {
            retention: AttributeRetention::Runtime,
            allowed_targets: vec![DeclTargetKind::Any],
            repeatable: false,
            inherited: false,
            flattened_meta_attrs: Vec::new(),
        }
    }
}

fn span_text(source: &str, span: Span) -> &str {
    let start = span.start as usize;
    let end = span.end as usize;
    if start <= end && end <= source.len() {
        &source[start..end]
    } else {
        ""
    }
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
        RETENTION_ATTR_FQN | TARGET_ATTR_FQN | REPEATABLE_ATTR_FQN | INHERITED_ATTR_FQN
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
    match ty {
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
    match ty {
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

fn value_matches_type(value: &AttributeValue, expected: &Type) -> bool {
    match (value, expected) {
        (AttributeValue::Bool(_), Type::Primitive(PrimitiveKind::Bool)) => true,
        (AttributeValue::Char(_), Type::Primitive(PrimitiveKind::Char)) => true,
        (AttributeValue::Int(_), Type::Primitive(kind)) => {
            is_int_primitive(*kind) || is_float_primitive(*kind)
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
            LiteralValue::UInt(num) => i64::try_from(*num).ok().map(AttributeValue::Int),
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

#[allow(clippy::too_many_arguments)]
fn build_attr_record_from_annotation(
    attr: &AttributeAnnotation,
    attr_info: &AttrClassInfo,
    attr_meta: &AttrClassMeta,
    source_id: u16,
    source_text: &str,
    file_package: &str,
    enum_index: &EnumConstIndex,
    errors: &mut Vec<(u16, BindingError)>,
) -> Option<AttributeRecord> {
    let mut assigned: HashMap<String, AttributeValue> = HashMap::new();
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

        if !value_matches_type(&evaluated, &field.field_type) {
            errors.push((
                source_id,
                BindingError::TypeMismatch {
                    expected: field.field_type.to_string(),
                    found: value_type_label(&evaluated),
                    span: arg.value.span().to_source_span(),
                },
            ));
            had_error = true;
            continue;
        }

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

        assigned.insert(field.name.clone(), evaluated);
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
        inherited: attr_meta.inherited,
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
    source_id: u16,
    source_text: &str,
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
    let mut seen_fqns: HashSet<String> = HashSet::new();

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

        // Check @Repeatable
        if !meta.repeatable && !seen_fqns.insert(target_fqn.clone()) {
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
            file_package,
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
                if flat_meta.repeatable || seen_fqns.insert(flattened.attr_symbol.clone()) {
                    records.push(flattened.clone());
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

    AttrClassInfo {
        symbol_id,
        source_id,
        file_package: effective_pkg,
        fqn,
        short_name,
        decl_span: class_decl.span,
        is_abstract,
        super_class_name,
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

    // First pass: extract @Retention, @Target, @Repeatable, @Inherited and direct meta-attributes.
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
            let Some(rec) = build_attr_record_from_annotation(
                attr,
                target_info,
                &temp_meta,
                info.source_id,
                source_text,
                &info.file_package,
                &enum_index,
                &mut scratch_errors,
            ) else {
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
                    meta.repeatable = true;
                }
                INHERITED_ATTR_FQN => {
                    meta.inherited = true;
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

    // Update retention/inherited fields inside flattened meta-attr records.
    let meta_snapshot = attr_metas.clone();
    for meta in attr_metas.values_mut() {
        for rec in &mut meta.flattened_meta_attrs {
            if let Some(target_meta) = meta_snapshot.get(&rec.attr_symbol) {
                rec.retention = target_meta.retention;
                rec.inherited = target_meta.inherited;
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
                            source_id,
                            source_text,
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
                                        source_id,
                                        source_text,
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
                                        source_id,
                                        source_text,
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
                            ClassMember::Constructor(ctor_decl) => {
                                let c_fqn =
                                    format!("{cls_fqn}::@ctor/{}", ctor_decl.parameters.len());
                                let c_sym = symbol_table.global_names.get(&c_fqn).copied();
                                if !ctor_decl.attributes.is_empty() {
                                    let recs = resolve_decl_attributes(
                                        &ctor_decl.attributes,
                                        DeclTargetKind::Constructor,
                                        source_id,
                                        source_text,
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
                                if !dtor_decl.attributes.is_empty() {
                                    let recs = resolve_decl_attributes(
                                        &dtor_decl.attributes,
                                        DeclTargetKind::Destructor,
                                        source_id,
                                        source_text,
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
                                        source_id,
                                        source_text,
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
                            ClassMember::Class(_)
                            | ClassMember::Interface(_)
                            | ClassMember::Enum(_) => {}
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
                            source_id,
                            source_text,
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
                                source_id,
                                source_text,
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
                            source_id,
                            source_text,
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
                                source_id,
                                source_text,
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
                            source_id,
                            source_text,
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
                Declaration::Field(field_decl) => {
                    if !field_decl.attributes.is_empty() {
                        let field_name = span_text(source_text, field_decl.name_span).to_string();
                        let recs = resolve_decl_attributes(
                            &field_decl.attributes,
                            DeclTargetKind::Field,
                            source_id,
                            source_text,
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
            source_id,
            source_text,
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
