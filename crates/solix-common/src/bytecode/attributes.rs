//! Bytecode metadata descriptors for compile-time and runtime `Attribute` annotations.

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

/// Flag bit: preserve declaration from dead-code elimination (`@Keep`).
pub const ATTR_FLAG_KEEP: u32 = 1 << 0;
/// Flag bit: encourage or force bytecode/AST inlining (`@Inline`).
pub const ATTR_FLAG_INLINE: u32 = 1 << 1;
/// Flag bit: forbid bytecode/AST/leaf inlining (`@NoInline`).
pub const ATTR_FLAG_NO_INLINE: u32 = 1 << 2;
/// Flag bit: eagerly JIT compile bypassing tiered warmup (`@Jit`).
pub const ATTR_FLAG_FORCE_JIT: u32 = 1 << 3;
/// Flag bit: pin execution to the interpreter (`@NoJit`).
pub const ATTR_FLAG_NO_JIT: u32 = 1 << 4;
/// Flag bit: hint cold path (skip aggressive JIT/inlining) (`@Cold`).
pub const ATTR_FLAG_COLD: u32 = 1 << 5;
/// Flag bit: invoke during VM initialization (`@Initialize`).
pub const ATTR_FLAG_INITIALIZE: u32 = 1 << 6;
/// Flag bit: invoke during VM shutdown (`@Deinitialize`).
pub const ATTR_FLAG_DEINITIALIZE: u32 = 1 << 7;
/// Flag bit: export symbol under an unmangled/stable name (`@Export`).
pub const ATTR_FLAG_EXPORT: u32 = 1 << 8;

/// Retention policy discriminant matching `solix.core.RetentionPolicy`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum AttributeRetention {
    /// Discarded after compilation; never serialized into `.slxb`.
    Source = 0,
    /// Stored in `.slxb` metadata for tools/linkers, hidden from runtime `Reflect` queries.
    Class = 1,
    /// Stored in `.slxb` metadata and exposed to runtime `Reflect` queries.
    #[default]
    Runtime = 2,
}

impl AttributeRetention {
    /// Decodes a raw retention discriminant byte.
    #[must_use]
    pub const fn from_u8(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Source),
            1 => Some(Self::Class),
            2 => Some(Self::Runtime),
            _ => None,
        }
    }
}

/// Target kind for a serialized attribute metadata entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum AttributeTargetKind {
    /// Attached to a class (keyed by `vtable_id`).
    Class = 0,
    /// Attached to a function or method (keyed by `func_id`).
    Function = 1,
    /// Attached to a class field (keyed by `vtable_id` + `member_index` byte offset or field index).
    Field = 2,
    /// Attached to an interface (keyed by interface index / symbol).
    Interface = 3,
    /// Attached to an enum type.
    Enum = 4,
    /// Attached to an enum variant (keyed by variant discriminant).
    EnumVariant = 5,
    /// Attached to a function/method parameter (keyed by `func_id` + `member_index` param index).
    Parameter = 6,
    /// Attached to a compound `{ ... }` block statement (keyed by `func_id` + `member_index` block ordinal; `member_name` holds `"start_pc..end_pc"`).
    Block = 7,
}

/// Compile-time constant value stored inside an [`AttributeRecord`] field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AttributeValue {
    /// Boolean constant.
    Bool(bool),
    /// Signed 64-bit integer constant (covers all signed integer primitives and unsigned values `<= i64::MAX`).
    Int(i64),
    /// Unsigned 64-bit integer constant for values exceeding `i64::MAX`.
    UInt(u64),
    /// 64-bit IEEE float constant (raw bits for exact equality & serialization).
    FloatBits(u64),
    /// Unicode scalar character constant.
    Char(char),
    /// UTF-8 string constant.
    String(String),
    /// Enum variant constant `(qualified_enum_symbol, variant_name, discriminant)`.
    Enum {
        /// Fully qualified enum symbol name.
        type_symbol: String,
        /// Variant identifier name.
        variant_name: String,
        /// Integer discriminant value.
        value: i64,
    },
    /// 1D homogeneous array of constant attribute values.
    Array(Vec<AttributeValue>),
}

impl AttributeValue {
    /// Constructs a float constant from an `f64`.
    #[must_use]
    pub const fn float(value: f64) -> Self {
        Self::FloatBits(value.to_bits())
    }

    /// Returns the `f64` representation if this value is [`Self::FloatBits`].
    #[must_use]
    pub const fn as_float(&self) -> Option<f64> {
        match self {
            Self::FloatBits(bits) => Some(f64::from_bits(*bits)),
            _ => None,
        }
    }

    /// Returns a JSON representation convenient for tooling and `embed/c` hosts.
    #[must_use]
    pub fn to_json_value(&self) -> serde_json::Value {
        match self {
            Self::Bool(val) => serde_json::Value::Bool(*val),
            Self::Int(val) => serde_json::Value::Number((*val).into()),
            Self::UInt(val) => serde_json::Value::Number((*val).into()),
            Self::FloatBits(bits) => serde_json::Number::from_f64(f64::from_bits(*bits))
                .map_or(serde_json::Value::Null, serde_json::Value::Number),
            Self::Char(ch) => serde_json::Value::String(ch.to_string()),
            Self::String(text) => serde_json::Value::String(text.clone()),
            Self::Enum {
                type_symbol,
                variant_name,
                value,
            } => serde_json::json!({
                "type": type_symbol,
                "variant": variant_name,
                "value": value,
            }),
            Self::Array(items) => {
                serde_json::Value::Array(items.iter().map(Self::to_json_value).collect())
            }
        }
    }
}

/// Serialized instance of an applied `Attribute` annotation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttributeRecord {
    /// Fully qualified symbol name of the attribute class (e.g. `solix_test::Test`).
    pub attr_symbol: String,
    /// Unqualified simple name of the attribute class (e.g. `Test`).
    pub attr_short_name: String,
    /// Retention policy controlling runtime visibility.
    #[serde(default)]
    pub retention: AttributeRetention,
    /// Whether this attribute is marked `@Inherited` for class hierarchy queries.
    #[serde(default)]
    pub inherited: bool,
    /// Resolved canonical generic type arguments (e.g. `["string"]`, `["pkg::Service"]`).
    #[serde(default)]
    pub type_args: Vec<String>,
    /// Resolved field `(name, value)` pairs (explicit args merged with field defaults).
    #[serde(default)]
    pub fields: Vec<(String, AttributeValue)>,
}

impl AttributeRecord {
    /// Looks up a field value by name.
    #[must_use]
    pub fn field(&self, name: &str) -> Option<&AttributeValue> {
        self.fields
            .iter()
            .find(|(field_name, _)| field_name == name)
            .map(|(_, value)| value)
    }
}

/// Serialized attachment linking an [`AttributeRecord`] to a concrete binary target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttributeEntry {
    /// Kind of declaration the attribute is attached to.
    pub target_kind: AttributeTargetKind,
    /// Index/ID in the binary (`vtable_id` for `Class`/`Field`, `func_id` for `Function`/`Parameter`).
    pub target_id: u32,
    /// Fully qualified target symbol name (used for relocation and symbol-based queries).
    #[serde(default)]
    pub target_symbol: String,
    /// Member qualifier: field name for `Field`, param index decimal string for `Parameter`, variant name for `EnumVariant`.
    #[serde(default)]
    pub member_name: String,
    /// Optional numeric index (field byte offset or parameter index).
    #[serde(default)]
    pub member_index: u32,
    /// Applied attribute data.
    pub attribute: AttributeRecord,
}

/// Pre-sorted lifecycle hook entry (`@Initialize` / `@Deinitialize`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifecycleHook {
    /// Function table index to invoke.
    pub func_id: u32,
    /// Execution priority (ascending for init, descending for deinit).
    pub priority: i32,
}

/// Complete attribute metadata table stored in `.slxb` Section 8.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttributeMetadataTable {
    /// All serialized `CLASS` and `RUNTIME` attribute attachments.
    #[serde(default)]
    pub entries: Vec<AttributeEntry>,
    /// Pre-sorted `@Initialize` hooks (ascending priority).
    #[serde(default)]
    pub init_hooks: Vec<LifecycleHook>,
    /// Pre-sorted `@Deinitialize` hooks (descending priority).
    #[serde(default)]
    pub deinit_hooks: Vec<LifecycleHook>,
}

impl AttributeMetadataTable {
    /// Returns `true` when there are no attribute entries or lifecycle hooks.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.init_hooks.is_empty() && self.deinit_hooks.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::AttributeRecord;

    #[test]
    fn test_legacy_attribute_record_defaults_type_args() {
        let legacy_json = r#"{"attr_symbol":"demo::Old","attr_short_name":"Old","fields":[]}"#;
        let legacy_rec: AttributeRecord =
            serde_json::from_str(legacy_json).expect("decode legacy record");
        assert!(legacy_rec.type_args.is_empty());
    }

    #[test]
    fn test_attribute_target_kind_block_roundtrip() {
        let json = serde_json::to_string(&super::AttributeTargetKind::Block).expect("encode block");
        let decoded: super::AttributeTargetKind =
            serde_json::from_str(&json).expect("decode block");
        assert_eq!(decoded, super::AttributeTargetKind::Block);
    }
}
