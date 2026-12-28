//! Binary program container (`SLXB`), constant pool, and bit-level serialization.

#![forbid(unsafe_code)]

use crate::bytecode::attributes::AttributeMetadataTable;
use crate::bytecode::class::CompiledClass;
use crate::bytecode::function::{
    CompiledFunction, ExceptionHandlerEntry, JitMode, LocalVariableDebugInfo, SourceMapEntry,
};
use crate::bytecode::instruction::Instruction;
use crate::bytecode::manifest::ExportManifest;
use crate::diagnostics::EmissionError;
use crate::span::Span;
use serde::{Deserialize, Serialize};

/// Magic header identifier for Solix compiled binary files.
pub const MAGIC: &[u8; 4] = b"SLXB";

/// Container format major version number.
pub const VERSION_MAJOR: u16 = 1;

/// Container format minor version number.
pub const VERSION_MINOR: u16 = 7;

/// SLXB header flag bit indicating the binary was compiled as a reusable `library`
/// target (`kind: library`) rather than an `executable` target (`kind: executable`).
pub const FLAG_KIND_LIBRARY: u32 = 1 << 0;

/// SLXB header flag bit indicating serialized `SLXAST01` export AST metadata is
/// embedded in Section 7 so downstream packages can import this binary.
pub const FLAG_HAS_EXPORT_AST: u32 = 1 << 1;

/// SLXB header flag bit indicating serialized `AttributeMetadataTable` metadata is
/// embedded in Section 8.
pub const FLAG_HAS_ATTRIBUTES: u32 = 1 << 2;

/// SLXB header flag bit indicating the binary prefers `ThreadMode::Fiber` for guest `new Thread()`.
pub const FLAG_THREAD_MODE_FIBER: u32 = 1 << 3;

/// Typed constant pool entry representing an immutable literal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ConstantPoolValue {
    /// 64-bit signed integer constant.
    Int64(i64),
    /// 64-bit floating point constant (stored as raw bits for bit-exact reproducibility).
    Float64(u64),
    /// UTF-8 string literal constant.
    String(String),
}

impl ConstantPoolValue {
    /// Constructs a Float64 entry from an `f64`.
    #[must_use]
    pub fn from_f64(value: f64) -> Self {
        Self::Float64(value.to_bits())
    }

    /// Converts this entry to an `f64` if it is a Float64 variant.
    #[must_use]
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Float64(bits) => Some(f64::from_bits(*bits)),
            _ => None,
        }
    }
}

impl std::fmt::Display for ConstantPoolValue {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Int64(int_value) => write!(formatter, "{int_value}"),
            Self::Float64(raw_bits) => write!(formatter, "{}", f64::from_bits(*raw_bits)),
            Self::String(string_value) => write!(formatter, "\"{string_value}\""),
        }
    }
}

/// Deduplicating constant pool managing numeric and string literals.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ConstantPool {
    /// Array of pool values indexed by position.
    pub values: Vec<ConstantPoolValue>,
}

impl ConstantPool {
    /// Creates a new empty constant pool.
    #[must_use]
    pub fn new() -> Self {
        Self { values: Vec::new() }
    }

    /// Adds or deduplicates a 64-bit signed integer, returning its index.
    pub fn add_i64(&mut self, value: i64) -> Result<u16, EmissionError> {
        let entry = ConstantPoolValue::Int64(value);
        if let Some(pos) = self.values.iter().position(|existing| *existing == entry) {
            return Ok(pos as u16);
        }
        self.push_value(entry)
    }

    /// Adds or deduplicates a 64-bit float, returning its index.
    pub fn add_f64(&mut self, value: f64) -> Result<u16, EmissionError> {
        let entry = ConstantPoolValue::from_f64(value);
        if let Some(pos) = self.values.iter().position(|existing| *existing == entry) {
            return Ok(pos as u16);
        }
        self.push_value(entry)
    }

    /// Adds or deduplicates a string literal, returning its index.
    pub fn add_string(&mut self, value: impl Into<String>) -> Result<u16, EmissionError> {
        let text = value.into();
        let entry = ConstantPoolValue::String(text);
        if let Some(pos) = self.values.iter().position(|existing| *existing == entry) {
            return Ok(pos as u16);
        }
        self.push_value(entry)
    }

    fn push_value(&mut self, value: ConstantPoolValue) -> Result<u16, EmissionError> {
        if self.values.len() >= u16::MAX as usize {
            return Err(EmissionError::ConstantPoolOverflow {
                count: self.values.len(),
                max: u16::MAX as usize,
            });
        }
        let index = self.values.len() as u16;
        self.values.push(value);
        Ok(index)
    }

    /// Retrieves the constant value at `index`.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&ConstantPoolValue> {
        self.values.get(index)
    }

    /// Number of constants in the pool.
    #[must_use]
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Returns `true` if the constant pool contains no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

/// Standalone executable or library binary container (`SLXB`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BinaryProgram {
    /// Format magic header (`SLXB`).
    pub magic: [u8; 4],
    /// Major container version.
    pub version_major: u16,
    /// Minor container version.
    pub version_minor: u16,
    /// Binary flags (bitmask for debug info, optimizations, etc.).
    pub flags: u32,
    /// Compiler version `(major, minor, patch)` that produced this binary (`(0, 0, 0)` for legacy SLXB 1.0/1.1).
    #[serde(default)]
    pub compiler_version: (u16, u16, u16),
    /// Optional recommended dynamic heap size hint in bytes recorded in SLXB 1.6+ headers.
    #[serde(default)]
    pub recommended_heap_size: Option<u64>,
    /// Optional recommended bytecode rate limit (ops per second) recorded in SLXB 1.7+ headers.
    #[serde(default)]
    pub recommended_rate_limit: Option<u64>,
    /// Function table index of the `main` entry point, if an executable.
    pub entry_point_id: Option<u32>,
    /// Fully qualified symbol of the entry point, if present.
    pub entry_point_symbol: Option<String>,
    /// Total static variable memory slots required by this unit.
    pub static_space_size: u32,
    /// Exported static symbols and their module-local slot indices.
    pub static_symbols_map: Vec<(String, u32)>,
    /// Deduplicated constant pool.
    pub constant_pool: ConstantPool,
    /// Object-oriented class layouts and virtual method tables.
    pub classes: Vec<CompiledClass>,
    /// Vector of compiled functions and instruction chunks.
    pub functions: Vec<CompiledFunction>,
    /// Optional default entrypoint symbol embedded in the binary container.
    #[serde(default)]
    pub entry_point: Option<String>,
    /// Package name for modular libraries.
    pub package_name: String,
    /// Semantic version string.
    pub package_version: String,
    /// Human-readable package description.
    pub package_description: String,
    /// Build profile recorded during compilation ("debug", "release", or "test").
    pub build_profile: String,
    /// Cryptographic SHA-256 digests of bundled native shared libraries.
    pub native_library_checksums: std::collections::HashMap<String, String>,
    /// Declared dynamic shared library dependencies required by this binary.
    #[serde(default)]
    pub dynamic_libraries: Vec<String>,
    /// Pre-parsed AST binary bytes for instant dependency ingestion.
    pub exported_ast_bytes: Vec<u8>,
    /// Full export manifest for dynamic linking and API reflection.
    pub export_manifest: ExportManifest,
    /// Attribute metadata table (entries + pre-sorted lifecycle hooks) stored in Section 8.
    #[serde(default)]
    pub attributes: AttributeMetadataTable,
    /// Canonical source file paths indexed by `source_id`.
    #[serde(default)]
    pub source_files: Vec<String>,
    /// Cryptographic SHA-256 digest computed in a single pass when deserializing raw SLXB bytes.
    #[serde(skip)]
    pub content_sha256: String,
}

impl Default for BinaryProgram {
    fn default() -> Self {
        Self::new()
    }
}

impl BinaryProgram {
    /// Creates a new empty `BinaryProgram` with current version and magic header.
    #[must_use]
    pub fn new() -> Self {
        Self {
            magic: *MAGIC,
            version_major: VERSION_MAJOR,
            version_minor: VERSION_MINOR,
            flags: 0,
            compiler_version: Self::current_compiler_version(),
            recommended_heap_size: None,
            recommended_rate_limit: None,
            entry_point_id: None,
            entry_point_symbol: None,
            static_space_size: 0,
            static_symbols_map: Vec::new(),
            constant_pool: ConstantPool::new(),
            classes: Vec::new(),
            functions: Vec::new(),
            entry_point: None,
            package_name: String::new(),
            package_version: "0.1.0".to_string(),
            package_description: String::new(),
            build_profile: "debug".to_string(),
            native_library_checksums: std::collections::HashMap::new(),
            dynamic_libraries: Vec::new(),
            exported_ast_bytes: Vec::new(),
            export_manifest: ExportManifest::default(),
            attributes: AttributeMetadataTable::default(),
            source_files: Vec::new(),
            content_sha256: String::new(),
        }
    }

    /// Returns the active Solix compiler `(major, minor, patch)` tuple from Cargo package metadata.
    #[must_use]
    pub const fn current_compiler_version() -> (u16, u16, u16) {
        (
            const_parse_u16(env!("CARGO_PKG_VERSION_MAJOR")),
            const_parse_u16(env!("CARGO_PKG_VERSION_MINOR")),
            const_parse_u16(env!("CARGO_PKG_VERSION_PATCH")),
        )
    }

    /// Verifies that this binary was not compiled by a newer Solix compiler than the active toolchain.
    ///
    /// # Errors
    /// Returns [`EmissionError::IncompatibleCompilerVersion`] when `self.compiler_version` is
    /// strictly greater than [`Self::current_compiler_version`].
    pub fn check_compiler_compatibility(&self) -> Result<(), EmissionError> {
        let current = Self::current_compiler_version();
        if self.compiler_version > current {
            return Err(EmissionError::IncompatibleCompilerVersion {
                found_major: self.compiler_version.0,
                found_minor: self.compiler_version.1,
                found_patch: self.compiler_version.2,
                current_major: current.0,
                current_minor: current.1,
                current_patch: current.2,
            });
        }
        Ok(())
    }

    /// Returns the cached single-pass SHA-256 digest when available, otherwise computes it from serialized bytes.
    #[must_use]
    pub fn compute_sha256(&self) -> String {
        if !self.content_sha256.is_empty() {
            return self.content_sha256.clone();
        }
        crate::hash::sha256_hex(&self.to_bytes())
    }

    /// Recomputes the 64-character lowercase hexadecimal SHA-256 digest directly from `self.to_bytes()`.
    #[must_use]
    pub fn compute_fresh_sha256(&self) -> String {
        crate::hash::sha256_hex(&self.to_bytes())
    }

    /// Recomputes the SHA-256 digest without silently swallowing serialization errors.
    ///
    /// # Errors
    /// Returns `EmissionError::CorruptBinaryContainer` if `try_to_bytes` fails.
    pub fn try_compute_sha256(&self) -> Result<String, EmissionError> {
        Ok(crate::hash::sha256_hex(&self.try_to_bytes()?))
    }

    /// Returns the 16-character content-addressed SHA-256 prefix for external symbol disambiguation.
    #[must_use]
    pub fn sha256_prefix_16(&self) -> String {
        let digest = self.compute_sha256();
        crate::bytecode::symbols::sha256_prefix_16(&digest).to_string()
    }

    /// Returns the preferred guest thread mode recorded in the SLXB header flags.
    #[must_use]
    pub const fn thread_mode(&self) -> crate::bytecode::function::ThreadMode {
        if (self.flags & FLAG_THREAD_MODE_FIBER) != 0 {
            crate::bytecode::function::ThreadMode::Fiber
        } else {
            crate::bytecode::function::ThreadMode::Os
        }
    }

    /// Sets the preferred guest thread mode in the SLXB header flags.
    pub fn set_thread_mode(&mut self, mode: crate::bytecode::function::ThreadMode) {
        match mode {
            crate::bytecode::function::ThreadMode::Fiber => {
                self.flags |= FLAG_THREAD_MODE_FIBER;
            }
            crate::bytecode::function::ThreadMode::Os => {
                self.flags &= !FLAG_THREAD_MODE_FIBER;
            }
        }
    }

    /// Returns the optional recommended dynamic heap size hint (in bytes) recorded in the SLXB header.
    #[must_use]
    pub const fn recommended_heap_size(&self) -> Option<u64> {
        self.recommended_heap_size
    }

    /// Sets the optional recommended dynamic heap size hint (in bytes) in the SLXB header.
    pub fn set_recommended_heap_size(&mut self, bytes: Option<u64>) {
        self.recommended_heap_size = bytes;
    }

    /// Returns the optional recommended bytecode rate limit (ops per second) recorded in the SLXB header.
    #[must_use]
    pub const fn recommended_rate_limit(&self) -> Option<u64> {
        self.recommended_rate_limit
    }

    /// Sets the optional recommended bytecode rate limit (ops per second) in the SLXB header.
    pub fn set_recommended_rate_limit(&mut self, ops_per_sec: Option<u64>) {
        self.recommended_rate_limit = ops_per_sec;
    }

    /// Returns the explicit target kind recorded in the SLXB header flags.
    #[must_use]
    pub const fn target_kind(&self) -> crate::bytecode::manifest::TargetKind {
        if (self.flags & FLAG_KIND_LIBRARY) != 0 {
            crate::bytecode::manifest::TargetKind::Library
        } else {
            crate::bytecode::manifest::TargetKind::Executable
        }
    }

    /// Sets the explicit target kind in both header flags and export manifest metadata.
    pub fn set_target_kind(&mut self, kind: crate::bytecode::manifest::TargetKind) {
        match kind {
            crate::bytecode::manifest::TargetKind::Library => {
                self.flags |= FLAG_KIND_LIBRARY;
            }
            crate::bytecode::manifest::TargetKind::Executable => {
                self.flags &= !FLAG_KIND_LIBRARY;
            }
        }
        self.export_manifest.target_kind = kind;
    }

    /// Returns whether this binary embeds `SLXAST01` export AST metadata for downstream imports.
    #[must_use]
    pub fn has_export_ast(&self) -> bool {
        (self.flags & FLAG_HAS_EXPORT_AST) != 0 || !self.exported_ast_bytes.is_empty()
    }

    /// Records whether this binary includes `SLXAST01` export AST metadata in its header flags.
    pub fn set_has_export_ast(&mut self, enabled: bool) {
        if enabled {
            self.flags |= FLAG_HAS_EXPORT_AST;
        } else {
            self.flags &= !FLAG_HAS_EXPORT_AST;
        }
    }

    /// Serializes the binary program into raw bytes in the `SLXB` format.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let result = self.try_to_bytes();
        debug_assert!(
            result.is_ok(),
            "BinaryProgram::to_bytes serialization failed: {:?}",
            result.as_ref().err()
        );
        result.unwrap_or_default()
    }

    /// Serializes the binary program into raw bytes in the `SLXB` format with overflow checks.
    ///
    /// # Errors
    /// Returns `EmissionError::CorruptBinaryContainer` if any container section count, string length,
    /// or serialized JSON descriptor exceeds valid `SLXB` bounds or fails serialization.
    pub fn try_to_bytes(&self) -> Result<Vec<u8>, EmissionError> {
        let mut buffer = Vec::new();
        // 1. Header
        buffer.extend_from_slice(&self.magic);
        buffer.extend_from_slice(&self.version_major.to_le_bytes());
        buffer.extend_from_slice(&self.version_minor.to_le_bytes());
        let effective_flags = if !self.attributes.is_empty() {
            self.flags | FLAG_HAS_ATTRIBUTES
        } else {
            self.flags & !FLAG_HAS_ATTRIBUTES
        };
        buffer.extend_from_slice(&effective_flags.to_le_bytes());
        if self.version_minor >= 2 {
            buffer.extend_from_slice(&self.compiler_version.0.to_le_bytes());
            buffer.extend_from_slice(&self.compiler_version.1.to_le_bytes());
            buffer.extend_from_slice(&self.compiler_version.2.to_le_bytes());
        }
        if self.version_minor >= 6 {
            match self.recommended_heap_size {
                Some(size) => {
                    buffer.push(1);
                    buffer.extend_from_slice(&size.to_le_bytes());
                }
                None => buffer.push(0),
            }
        }
        if self.version_minor >= 7 {
            match self.recommended_rate_limit {
                Some(rate) => {
                    buffer.push(1);
                    buffer.extend_from_slice(&rate.to_le_bytes());
                }
                None => buffer.push(0),
            }
        }

        // Entry point
        match self.entry_point_id {
            Some(id) => {
                buffer.push(1);
                buffer.extend_from_slice(&id.to_le_bytes());
            }
            None => buffer.push(0),
        }
        match &self.entry_point_symbol {
            Some(sym) => {
                buffer.push(1);
                write_checked_string(&mut buffer, sym, "Header")?;
            }
            None => buffer.push(0),
        }

        // Static reservation
        buffer.extend_from_slice(&self.static_space_size.to_le_bytes());

        // 2. Static Symbols Map
        let static_sym_len = checked_u32_len(self.static_symbols_map.len(), "StaticSymbols")?;
        buffer.extend_from_slice(&static_sym_len.to_le_bytes());
        for (symbol, slot) in &self.static_symbols_map {
            write_checked_string(&mut buffer, symbol, "StaticSymbols")?;
            buffer.extend_from_slice(&slot.to_le_bytes());
        }

        // 3. Constant Pool
        let pool_len = checked_u32_len(self.constant_pool.values.len(), "ConstantPool")?;
        buffer.extend_from_slice(&pool_len.to_le_bytes());
        for val in &self.constant_pool.values {
            match val {
                ConstantPoolValue::Int64(int_val) => {
                    buffer.push(1);
                    buffer.extend_from_slice(&int_val.to_le_bytes());
                }
                ConstantPoolValue::Float64(bits) => {
                    buffer.push(2);
                    buffer.extend_from_slice(&bits.to_le_bytes());
                }
                ConstantPoolValue::String(text) => {
                    buffer.push(3);
                    write_checked_string(&mut buffer, text, "ConstantPool")?;
                }
            }
        }

        // 4. Classes
        let class_len = checked_u32_len(self.classes.len(), "Classes")?;
        buffer.extend_from_slice(&class_len.to_le_bytes());
        for cls in &self.classes {
            write_checked_string(&mut buffer, &cls.symbol, "Classes")?;
            buffer.extend_from_slice(&cls.vtable_id.to_le_bytes());
            match cls.base_vtable_id {
                Some(base) => {
                    buffer.push(1);
                    buffer.extend_from_slice(&base.to_le_bytes());
                }
                None => buffer.push(0),
            }
            buffer.extend_from_slice(&(cls.instance_size as u64).to_le_bytes());

            // Reference field offsets
            let ref_len = checked_u32_len(cls.reference_field_offsets.len(), "Classes")?;
            buffer.extend_from_slice(&ref_len.to_le_bytes());
            for &offset in &cls.reference_field_offsets {
                buffer.extend_from_slice(&(offset as u64).to_le_bytes());
            }

            // Weak field offsets
            let weak_len = checked_u32_len(cls.weak_field_offsets.len(), "Classes")?;
            buffer.extend_from_slice(&weak_len.to_le_bytes());
            for &offset in &cls.weak_field_offsets {
                buffer.extend_from_slice(&(offset as u64).to_le_bytes());
            }

            // VTable
            let vtable_len = checked_u32_len(cls.vtable.len(), "Classes")?;
            buffer.extend_from_slice(&vtable_len.to_le_bytes());
            for &func_id in &cls.vtable {
                buffer.extend_from_slice(&func_id.to_le_bytes());
            }

            // ITable
            let itable_len = checked_u32_len(cls.itable.len(), "Classes")?;
            buffer.extend_from_slice(&itable_len.to_le_bytes());
            for (iface_id, methods) in &cls.itable {
                buffer.extend_from_slice(&iface_id.to_le_bytes());
                let method_len = checked_u32_len(methods.len(), "Classes")?;
                buffer.extend_from_slice(&method_len.to_le_bytes());
                for &method_id in methods {
                    buffer.extend_from_slice(&method_id.to_le_bytes());
                }
            }

            // Destructor
            match cls.destructor_id {
                Some(destructor_id) => {
                    buffer.push(1);
                    buffer.extend_from_slice(&destructor_id.to_le_bytes());
                }
                None => buffer.push(0),
            }

            // Field types
            let field_types_len = checked_u32_len(cls.field_types.len(), "Classes")?;
            buffer.extend_from_slice(&field_types_len.to_le_bytes());
            for &(offset, tag) in &cls.field_types {
                buffer.extend_from_slice(&(offset as u64).to_le_bytes());
                buffer.push(tag);
            }

            // Field names (offset, name, type_name)
            let field_names_len = checked_u32_len(cls.field_names.len(), "Classes")?;
            buffer.extend_from_slice(&field_names_len.to_le_bytes());
            for (field_offset, field_name, field_type_name) in &cls.field_names {
                buffer.extend_from_slice(&(*field_offset as u64).to_le_bytes());
                write_checked_string(&mut buffer, field_name, "Classes")?;
                write_checked_string(&mut buffer, field_type_name, "Classes")?;
            }

            if self.version_minor >= 3 {
                buffer.extend_from_slice(&cls.attr_flags.to_le_bytes());
            }
        }

        // 5. Functions
        let func_len = checked_u32_len(self.functions.len(), "Functions")?;
        buffer.extend_from_slice(&func_len.to_le_bytes());
        for func in &self.functions {
            write_checked_string(&mut buffer, &func.symbol, "Functions")?;
            buffer.extend_from_slice(&func.source_id.to_le_bytes());
            buffer.extend_from_slice(&func.param_count.to_le_bytes());
            buffer.extend_from_slice(&func.num_registers.to_le_bytes());
            buffer.extend_from_slice(&func.static_base_offset.to_le_bytes());

            // Instructions
            let inst_len = checked_u32_len(func.instructions.len(), "Functions")?;
            buffer.extend_from_slice(&inst_len.to_le_bytes());
            for inst in &func.instructions {
                buffer.extend_from_slice(&inst.to_le_bytes());
            }

            // Reference registers
            let ref_reg_len = checked_u32_len(func.reference_registers.len(), "Functions")?;
            buffer.extend_from_slice(&ref_reg_len.to_le_bytes());
            for &reg in &func.reference_registers {
                buffer.extend_from_slice(&reg.to_le_bytes());
            }

            // Exception handlers
            let handler_len = checked_u32_len(func.exception_handlers.len(), "Functions")?;
            buffer.extend_from_slice(&handler_len.to_le_bytes());
            for handler in &func.exception_handlers {
                buffer.extend_from_slice(&handler.try_start_pc.to_le_bytes());
                buffer.extend_from_slice(&handler.try_end_pc.to_le_bytes());
                match &handler.catch_type_symbol {
                    Some(symbol) => {
                        buffer.push(1);
                        write_checked_string(&mut buffer, symbol, "Functions")?;
                    }
                    None => buffer.push(0),
                }
                buffer.extend_from_slice(&handler.catch_reg.to_le_bytes());
                buffer.extend_from_slice(&handler.handler_pc.to_le_bytes());
                match handler.finally_pc {
                    Some(finally_offset) => {
                        buffer.push(1);
                        buffer.extend_from_slice(&finally_offset.to_le_bytes());
                    }
                    None => buffer.push(0),
                }
                let try_ref_len = checked_u32_len(handler.try_ref_regs.len(), "Functions")?;
                buffer.extend_from_slice(&try_ref_len.to_le_bytes());
                for &ref_register in &handler.try_ref_regs {
                    buffer.extend_from_slice(&ref_register.to_le_bytes());
                }
            }

            // Source map
            let source_map_len = checked_u32_len(func.source_map.len(), "Functions")?;
            buffer.extend_from_slice(&source_map_len.to_le_bytes());
            for entry in &func.source_map {
                buffer.extend_from_slice(&entry.instruction_pc.to_le_bytes());
                buffer.extend_from_slice(&entry.span.id.to_le_bytes());
                buffer.extend_from_slice(&entry.span.start.to_le_bytes());
                buffer.extend_from_slice(&entry.span.end.to_le_bytes());
                buffer.extend_from_slice(&entry.line.to_le_bytes());
                buffer.extend_from_slice(&entry.column.to_le_bytes());
            }

            // Local variables
            let local_vars_len = checked_u32_len(func.local_variables.len(), "Functions")?;
            buffer.extend_from_slice(&local_vars_len.to_le_bytes());
            for var_entry in &func.local_variables {
                buffer.extend_from_slice(&var_entry.register.to_le_bytes());
                write_checked_string(&mut buffer, &var_entry.name, "Functions")?;
                write_checked_string(&mut buffer, &var_entry.type_name, "Functions")?;
                let var_type_json = serde_json::to_string(&var_entry.var_type).map_err(|err| {
                    EmissionError::CorruptBinaryContainer {
                        section: "Functions".to_string(),
                        details: format!("Failed to serialize local var type: {err}"),
                    }
                })?;
                write_checked_string(&mut buffer, &var_type_json, "Functions")?;
                buffer.extend_from_slice(&var_entry.start_pc.to_le_bytes());
                buffer.extend_from_slice(&var_entry.end_pc.to_le_bytes());
                buffer.push(if var_entry.is_parameter { 1 } else { 0 });
            }

            // Function visibility & signature
            buffer.push(if func.is_public { 1 } else { 0 });
            let return_type_json = serde_json::to_string(&func.return_type).map_err(|err| {
                EmissionError::CorruptBinaryContainer {
                    section: "Functions".to_string(),
                    details: format!("Failed to serialize return type descriptor: {err}"),
                }
            })?;
            write_checked_string(&mut buffer, &return_type_json, "Functions")?;
            let param_types_len = checked_u32_len(func.parameter_types.len(), "Functions")?;
            buffer.extend_from_slice(&param_types_len.to_le_bytes());
            for parameter_type in &func.parameter_types {
                let parameter_type_json = serde_json::to_string(parameter_type).map_err(|err| {
                    EmissionError::CorruptBinaryContainer {
                        section: "Functions".to_string(),
                        details: format!("Failed to serialize parameter type descriptor: {err}"),
                    }
                })?;
                write_checked_string(&mut buffer, &parameter_type_json, "Functions")?;
            }
            if self.version_minor >= 1 {
                buffer.push(func.jit_mode as u8);
            }
            if self.version_minor >= 3 {
                buffer.extend_from_slice(&func.attr_flags.to_le_bytes());
            }
        }

        // 6. Metadata and Export Manifest
        write_checked_string(&mut buffer, &self.package_name, "Metadata")?;
        write_checked_string(&mut buffer, &self.package_version, "Metadata")?;
        write_checked_string(&mut buffer, &self.package_description, "Metadata")?;

        let mut manifest_to_serialize = self.export_manifest.clone();
        if manifest_to_serialize.entry_point.is_none() {
            manifest_to_serialize.entry_point = self.entry_point.clone();
        }
        if manifest_to_serialize.build_profile.is_empty() {
            manifest_to_serialize.build_profile = self.build_profile.clone();
        }
        if manifest_to_serialize.native_library_checksums.is_empty() {
            manifest_to_serialize.native_library_checksums = self.native_library_checksums.clone();
        }
        if manifest_to_serialize.dynamic_libraries.is_empty() {
            manifest_to_serialize.dynamic_libraries = self.dynamic_libraries.clone();
        }
        if manifest_to_serialize.source_files.is_empty() {
            manifest_to_serialize.source_files = self.source_files.clone();
        }

        let manifest_bytes = serde_json::to_vec(&manifest_to_serialize).map_err(|err| {
            EmissionError::CorruptBinaryContainer {
                section: "ExportManifest".to_string(),
                details: format!("Failed to serialize export manifest: {err}"),
            }
        })?;
        let manifest_len = checked_u32_len(manifest_bytes.len(), "ExportManifest")?;
        buffer.extend_from_slice(&manifest_len.to_le_bytes());
        buffer.extend_from_slice(&manifest_bytes);

        // 7. Section 7: Exported AST (raw binary bytes)
        let ast_slice = if !self.exported_ast_bytes.is_empty() {
            &self.exported_ast_bytes
        } else {
            &self.export_manifest.exported_ast_bytes
        };
        let ast_len = checked_u32_len(ast_slice.len(), "ExportedAst")?;
        buffer.extend_from_slice(&ast_len.to_le_bytes());
        buffer.extend_from_slice(ast_slice);

        // 8. Section 8: Attribute Metadata Table (JSON)
        if !self.attributes.is_empty() {
            let attr_bytes = serde_json::to_vec(&self.attributes).map_err(|err| {
                EmissionError::CorruptBinaryContainer {
                    section: "Attributes".to_string(),
                    details: format!("Failed to serialize attribute metadata table: {err}"),
                }
            })?;
            let attr_len = checked_u32_len(attr_bytes.len(), "Attributes")?;
            buffer.extend_from_slice(&attr_len.to_le_bytes());
            buffer.extend_from_slice(&attr_bytes);
        }

        Ok(buffer)
    }

    /// Deserializes a `BinaryProgram` from raw bytes.
    ///
    /// # Errors
    /// Returns `EmissionError` if the byte slice is truncated, corrupted, or incompatible.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, EmissionError> {
        let content_sha256 = crate::hash::sha256_hex(bytes);
        let mut reader = ByteReader::new(bytes);

        // 1. Header
        let magic_bytes = reader.read_bytes(4, "Header")?;
        let mut magic = [0u8; 4];
        magic.copy_from_slice(magic_bytes);
        if &magic != MAGIC {
            return Err(EmissionError::InvalidMagic { found: magic });
        }

        let version_major = reader.read_u16("Header")?;
        let version_minor = reader.read_u16("Header")?;
        if version_major != VERSION_MAJOR || version_minor > VERSION_MINOR {
            return Err(EmissionError::UnsupportedVersion {
                expected_major: VERSION_MAJOR,
                expected_minor: VERSION_MINOR,
                found_major: version_major,
                found_minor: version_minor,
            });
        }

        let flags = reader.read_u32("Header")?;
        let compiler_version = if version_minor >= 2 {
            (
                reader.read_u16("Header")?,
                reader.read_u16("Header")?,
                reader.read_u16("Header")?,
            )
        } else {
            (0, 0, 0)
        };
        let recommended_heap_size = if version_minor >= 6 {
            if reader.read_flag_bool("Header")? {
                Some(reader.read_u64("Header")?)
            } else {
                None
            }
        } else {
            None
        };
        let recommended_rate_limit = if version_minor >= 7 {
            if reader.read_flag_bool("Header")? {
                Some(reader.read_u64("Header")?)
            } else {
                None
            }
        } else {
            None
        };

        let has_entry_point_id = reader.read_flag_bool("Header")?;
        let entry_point_id = if has_entry_point_id {
            Some(reader.read_u32("Header")?)
        } else {
            None
        };

        let has_entry_symbol = reader.read_flag_bool("Header")?;
        let entry_point_symbol = if has_entry_symbol {
            Some(reader.read_string("Header")?)
        } else {
            None
        };

        let static_space_size = reader.read_u32("Header")?;

        // 2. Static Symbols Map
        let static_sym_count = reader.read_u32("StaticSymbols")? as usize;
        let mut static_symbols_map =
            Vec::with_capacity(reader.checked_capacity(static_sym_count, 8, "StaticSymbols")?);
        for _ in 0..static_sym_count {
            let sym = reader.read_string("StaticSymbols")?;
            let slot = reader.read_u32("StaticSymbols")?;
            static_symbols_map.push((sym, slot));
        }

        // 3. Constant Pool
        let pool_count = reader.read_u32("ConstantPool")? as usize;
        let _ = reader.checked_capacity(pool_count, 1, "ConstantPool")?;
        let mut constant_pool = ConstantPool::new();
        for _ in 0..pool_count {
            let tag = reader.read_u8("ConstantPool")?;
            let val = match tag {
                1 => ConstantPoolValue::Int64(reader.read_i64("ConstantPool")?),
                2 => ConstantPoolValue::Float64(reader.read_u64("ConstantPool")?),
                3 => ConstantPoolValue::String(reader.read_string("ConstantPool")?),
                unknown => {
                    return Err(EmissionError::CorruptBinaryContainer {
                        section: "ConstantPool".to_string(),
                        details: format!("Unknown constant tag: {unknown}"),
                    });
                }
            };
            constant_pool.values.push(val);
        }

        // 4. Classes
        let class_count = reader.read_u32("Classes")? as usize;
        let mut classes =
            Vec::with_capacity(reader.checked_capacity(class_count, 32, "Classes")?);
        for _ in 0..class_count {
            let symbol = reader.read_string("Classes")?;
            let vtable_id = reader.read_u32("Classes")?;
            let has_base = reader.read_flag_bool("Classes")?;
            let base_vtable_id = if has_base {
                Some(reader.read_u32("Classes")?)
            } else {
                None
            };
            let instance_size = reader.read_u64_usize("Classes", MAX_INSTANCE_SIZE_BYTES)?;

            let ref_count = reader.read_u32("Classes")? as usize;
            let mut reference_field_offsets =
                Vec::with_capacity(reader.checked_capacity(ref_count, 8, "Classes")?);
            for _ in 0..ref_count {
                reference_field_offsets
                    .push(reader.read_u64_usize("Classes", MAX_INSTANCE_SIZE_BYTES)?);
            }

            let weak_count = reader.read_u32("Classes")? as usize;
            let mut weak_field_offsets =
                Vec::with_capacity(reader.checked_capacity(weak_count, 8, "Classes")?);
            for _ in 0..weak_count {
                weak_field_offsets.push(reader.read_u64_usize("Classes", MAX_INSTANCE_SIZE_BYTES)?);
            }

            let vtable_len = reader.read_u32("Classes")? as usize;
            let mut vtable = Vec::with_capacity(reader.checked_capacity(vtable_len, 4, "Classes")?);
            for _ in 0..vtable_len {
                vtable.push(reader.read_u32("Classes")?);
            }

            let itable_len = reader.read_u32("Classes")? as usize;
            let mut itable = Vec::with_capacity(reader.checked_capacity(itable_len, 8, "Classes")?);
            for _ in 0..itable_len {
                let iface_id = reader.read_u32("Classes")?;
                let method_len = reader.read_u32("Classes")? as usize;
                let mut methods =
                    Vec::with_capacity(reader.checked_capacity(method_len, 4, "Classes")?);
                for _ in 0..method_len {
                    methods.push(reader.read_u32("Classes")?);
                }
                itable.push((iface_id, methods));
            }

            let has_destructor = reader.read_flag_bool("Classes")?;
            let destructor_id = if has_destructor {
                Some(reader.read_u32("Classes")?)
            } else {
                None
            };

            let mut class = CompiledClass::new(symbol, vtable_id, base_vtable_id, instance_size);
            class.reference_field_offsets = reference_field_offsets;
            class.weak_field_offsets = weak_field_offsets;
            class.vtable = vtable;
            class.itable = itable;
            class.destructor_id = destructor_id;

            let field_types_len = reader.read_u32("Classes")? as usize;
            let mut field_types =
                Vec::with_capacity(reader.checked_capacity(field_types_len, 9, "Classes")?);
            for _ in 0..field_types_len {
                let offset = reader.read_u64_usize("Classes", MAX_INSTANCE_SIZE_BYTES)?;
                let tag = reader.read_u8("Classes")?;
                field_types.push((offset, tag));
            }
            class.field_types = field_types;

            let field_names_len = reader.read_u32("Classes")? as usize;
            let mut field_names =
                Vec::with_capacity(reader.checked_capacity(field_names_len, 16, "Classes")?);
            for _ in 0..field_names_len {
                let offset = reader.read_u64_usize("Classes", MAX_INSTANCE_SIZE_BYTES)?;
                let name = reader.read_string("Classes")?;
                let type_name = reader.read_string("Classes")?;
                field_names.push((offset, name, type_name));
            }
            class.field_names = field_names;
            if version_minor >= 3 {
                class.attr_flags = reader.read_u32("Classes")?;
            }

            classes.push(class);
        }

        // 5. Functions
        let func_count = reader.read_u32("Functions")? as usize;
        let mut functions =
            Vec::with_capacity(reader.checked_capacity(func_count, 32, "Functions")?);
        for _ in 0..func_count {
            let symbol = reader.read_string("Functions")?;
            let source_id = reader.read_u16("Functions")?;
            let param_count = reader.read_u16("Functions")?;
            let num_registers = reader.read_u16("Functions")?;
            let static_base_offset = reader.read_u32("Functions")?;

            let inst_count = reader.read_u32("Functions")? as usize;
            let mut instructions =
                Vec::with_capacity(reader.checked_capacity(inst_count, 8, "Functions")?);
            for _ in 0..inst_count {
                let bytes = reader.read_bytes(8, "Functions")?;
                let mut inst_bytes = [0u8; 8];
                inst_bytes.copy_from_slice(bytes);
                instructions.push(Instruction::from_le_bytes(inst_bytes));
            }

            let ref_reg_count = reader.read_u32("Functions")? as usize;
            let mut reference_registers =
                Vec::with_capacity(reader.checked_capacity(ref_reg_count, 2, "Functions")?);
            for _ in 0..ref_reg_count {
                reference_registers.push(reader.read_u16("Functions")?);
            }

            let handler_count = reader.read_u32("Functions")? as usize;
            let mut exception_handlers =
                Vec::with_capacity(reader.checked_capacity(handler_count, 20, "Functions")?);
            for _ in 0..handler_count {
                let try_start_pc = reader.read_u32("Functions")?;
                let try_end_pc = reader.read_u32("Functions")?;
                let has_type = reader.read_flag_bool("Functions")?;
                let catch_type_symbol = if has_type {
                    Some(reader.read_string("Functions")?)
                } else {
                    None
                };
                let catch_reg = reader.read_u16("Functions")?;
                let handler_pc = reader.read_u32("Functions")?;
                let has_finally = reader.read_flag_bool("Functions")?;
                let finally_pc = if has_finally {
                    Some(reader.read_u32("Functions")?)
                } else {
                    None
                };

                let try_ref_count = reader.read_u32("Functions")? as usize;
                let mut try_ref_regs =
                    Vec::with_capacity(reader.checked_capacity(try_ref_count, 2, "Functions")?);
                for _ in 0..try_ref_count {
                    try_ref_regs.push(reader.read_u16("Functions")?);
                }

                exception_handlers.push(ExceptionHandlerEntry {
                    try_start_pc,
                    try_end_pc,
                    catch_type_symbol,
                    catch_reg,
                    handler_pc,
                    finally_pc,
                    try_ref_regs,
                });
            }

            let span_count = reader.read_u32("Functions")? as usize;
            let mut source_map =
                Vec::with_capacity(reader.checked_capacity(span_count, 22, "Functions")?);
            for _ in 0..span_count {
                let instruction_pc = reader.read_u32("Functions")?;
                let id = reader.read_u16("Functions")?;
                let start = reader.read_u32("Functions")?;
                let end = reader.read_u32("Functions")?;
                let line = reader.read_u32("Functions")?;
                let column = reader.read_u32("Functions")?;
                source_map.push(SourceMapEntry {
                    instruction_pc,
                    span: Span { id, start, end },
                    line,
                    column,
                });
            }

            let local_vars_len = reader.read_u32("Functions")? as usize;
            let mut local_variables =
                Vec::with_capacity(reader.checked_capacity(local_vars_len, 19, "Functions")?);
            for _ in 0..local_vars_len {
                let register = reader.read_u16("Functions")?;
                let name = reader.read_string("Functions")?;
                let type_name = reader.read_string("Functions")?;
                let var_type_str = reader.read_string("Functions")?;
                let var_type = serde_json::from_str(&var_type_str).map_err(|err| {
                    EmissionError::CorruptBinaryContainer {
                        section: "Functions".to_string(),
                        details: format!("Failed to deserialize local var type: {err}"),
                    }
                })?;
                let start_pc = reader.read_u32("Functions")?;
                let end_pc = reader.read_u32("Functions")?;
                let is_parameter = reader.read_flag_bool("Functions")?;
                local_variables.push(LocalVariableDebugInfo {
                    register,
                    name,
                    type_name,
                    var_type,
                    start_pc,
                    end_pc,
                    is_parameter,
                });
            }

            let is_public = reader.read_flag_bool("Functions")?;
            let return_type_str = reader.read_string("Functions")?;
            let return_type = serde_json::from_str(&return_type_str).map_err(|err| {
                EmissionError::CorruptBinaryContainer {
                    section: "Functions".to_string(),
                    details: format!(
                        "Malformed JSON return type descriptor '{return_type_str}': {err}"
                    ),
                }
            })?;
            let parameter_types_len = reader.read_u32("Functions")? as usize;
            let mut parameter_types =
                Vec::with_capacity(reader.checked_capacity(parameter_types_len, 4, "Functions")?);
            for _ in 0..parameter_types_len {
                let param_type_str = reader.read_string("Functions")?;
                let param_type = serde_json::from_str(&param_type_str).map_err(|err| {
                    EmissionError::CorruptBinaryContainer {
                        section: "Functions".to_string(),
                        details: format!(
                            "Malformed JSON parameter type descriptor '{param_type_str}': {err}"
                        ),
                    }
                })?;
                parameter_types.push(param_type);
            }

            let jit_mode = if version_minor >= 1 {
                let raw_jit = reader.read_u8("Functions")?;
                JitMode::from_u8(raw_jit).ok_or_else(|| EmissionError::CorruptBinaryContainer {
                    section: "Functions".to_string(),
                    details: format!("Invalid function jit_mode byte: {raw_jit}"),
                })?
            } else {
                JitMode::Tiered
            };
            let attr_flags = if version_minor >= 3 {
                reader.read_u32("Functions")?
            } else {
                0
            };

            let mut func = CompiledFunction::new(symbol, source_id, param_count, num_registers);
            func.static_base_offset = static_base_offset;
            func.instructions = instructions;
            func.reference_registers = reference_registers;
            func.exception_handlers = exception_handlers;
            func.source_map = source_map;
            func.local_variables = local_variables;
            func.is_public = is_public;
            func.jit_mode = jit_mode;
            func.attr_flags = attr_flags;
            func.return_type = return_type;
            func.parameter_types = parameter_types;
            functions.push(func);
        }

        // 6. Metadata and Export Manifest
        let (package_name, package_version, package_description, mut export_manifest) =
            if reader.has_remaining() {
                let pkg_name = reader.read_string("Metadata")?;
                let pkg_version = reader.read_string("Metadata")?;
                let pkg_desc = reader.read_string("Metadata")?;
                let manifest_len = reader.read_u32("Metadata")? as usize;
                let manifest_slice = reader.read_bytes(manifest_len, "ExportManifest")?;
                let manifest: ExportManifest =
                    serde_json::from_slice(manifest_slice).map_err(|error| {
                        EmissionError::MalformedExportManifest {
                            reason: error.to_string(),
                        }
                    })?;
                (pkg_name, pkg_version, pkg_desc, manifest)
            } else {
                (
                    String::new(),
                    "0.1.0".to_string(),
                    String::new(),
                    ExportManifest::default(),
                )
            };

        // 7. Section 7: Exported AST
        let exported_ast_bytes = if reader.has_remaining() {
            let ast_len = reader.read_u32("ExportedAst")? as usize;
            reader.read_bytes(ast_len, "ExportedAst")?.to_vec()
        } else {
            export_manifest.exported_ast_bytes.clone()
        };
        export_manifest.exported_ast_bytes = exported_ast_bytes.clone();

        let build_profile = if !export_manifest.build_profile.is_empty() {
            export_manifest.build_profile.clone()
        } else {
            "debug".to_string()
        };
        let native_library_checksums = export_manifest.native_library_checksums.clone();
        let dynamic_libraries = export_manifest.dynamic_libraries.clone();
        let source_files = export_manifest.source_files.clone();

        // 8. Section 8: Attribute Metadata Table (JSON)
        let attributes = if (flags & FLAG_HAS_ATTRIBUTES) != 0 {
            let attr_len = reader.read_u32("Attributes")? as usize;
            let attr_slice = reader.read_bytes(attr_len, "Attributes")?;
            serde_json::from_slice(attr_slice).map_err(|err| {
                EmissionError::CorruptBinaryContainer {
                    section: "Attributes".to_string(),
                    details: format!("Failed to deserialize attribute metadata table: {err}"),
                }
            })?
        } else {
            AttributeMetadataTable::default()
        };

        let mut binary = BinaryProgram {
            magic,
            version_major,
            version_minor,
            flags,
            compiler_version,
            recommended_heap_size,
            recommended_rate_limit,
            entry_point_id,
            entry_point_symbol,
            static_space_size,
            static_symbols_map,
            constant_pool,
            classes,
            functions,
            entry_point: export_manifest.entry_point.clone(),
            package_name,
            package_version,
            package_description,
            build_profile,
            native_library_checksums,
            dynamic_libraries,
            exported_ast_bytes,
            export_manifest,
            attributes,
            source_files,
            content_sha256,
        };
        if binary.source_files.is_empty() {
            binary.source_files = binary.export_manifest.source_files.clone();
        }
        Ok(binary)
    }

    /// Decodes only the header, export manifest (Section 6), and pre-parsed AST (Section 7),
    /// skipping allocation of Sections 2–5 (static symbols, constant pool, classes, functions).
    ///
    /// Ideal for `solix check`, `solix lsp`, and dynamic linking dependency ingestion.
    ///
    /// # Errors
    /// Returns `EmissionError` if the byte slice is truncated, corrupted, or incompatible.
    pub fn from_bytes_manifest_only(bytes: &[u8]) -> Result<Self, EmissionError> {
        let content_sha256 = crate::hash::sha256_hex(bytes);
        let mut reader = ByteReader::new(bytes);

        // 1. Header
        let magic_bytes = reader.read_bytes(4, "Header")?;
        let mut magic = [0u8; 4];
        magic.copy_from_slice(magic_bytes);
        if &magic != MAGIC {
            return Err(EmissionError::InvalidMagic { found: magic });
        }

        let version_major = reader.read_u16("Header")?;
        let version_minor = reader.read_u16("Header")?;
        if version_major != VERSION_MAJOR || version_minor > VERSION_MINOR {
            return Err(EmissionError::UnsupportedVersion {
                expected_major: VERSION_MAJOR,
                expected_minor: VERSION_MINOR,
                found_major: version_major,
                found_minor: version_minor,
            });
        }

        let flags = reader.read_u32("Header")?;
        let compiler_version = if version_minor >= 2 {
            (
                reader.read_u16("Header")?,
                reader.read_u16("Header")?,
                reader.read_u16("Header")?,
            )
        } else {
            (0, 0, 0)
        };
        let recommended_heap_size = if version_minor >= 6 {
            if reader.read_flag_bool("Header")? {
                Some(reader.read_u64("Header")?)
            } else {
                None
            }
        } else {
            None
        };
        let recommended_rate_limit = if version_minor >= 7 {
            if reader.read_flag_bool("Header")? {
                Some(reader.read_u64("Header")?)
            } else {
                None
            }
        } else {
            None
        };
        let entry_point_id = if reader.read_flag_bool("Header")? {
            Some(reader.read_u32("Header")?)
        } else {
            None
        };
        let entry_point_symbol = if reader.read_flag_bool("Header")? {
            Some(reader.read_string("Header")?)
        } else {
            None
        };
        let static_space_size = reader.read_u32("Header")?;

        // 2. Skip Static Symbols Map
        let static_sym_count = reader.read_u32("StaticSymbols")? as usize;
        let _ = reader.checked_capacity(static_sym_count, 8, "StaticSymbols")?;
        for _ in 0..static_sym_count {
            reader.skip_string("StaticSymbols")?;
            reader.skip_bytes(4, "StaticSymbols")?;
        }

        // 3. Skip Constant Pool
        let pool_count = reader.read_u32("ConstantPool")? as usize;
        let _ = reader.checked_capacity(pool_count, 1, "ConstantPool")?;
        for _ in 0..pool_count {
            let tag = reader.read_u8("ConstantPool")?;
            match tag {
                1 | 2 => reader.skip_bytes(8, "ConstantPool")?,
                3 => reader.skip_string("ConstantPool")?,
                unknown => {
                    return Err(EmissionError::CorruptBinaryContainer {
                        section: "ConstantPool".to_string(),
                        details: format!("Unknown constant tag: {unknown}"),
                    });
                }
            }
        }

        // 4. Skip Classes
        let class_count = reader.read_u32("Classes")? as usize;
        let _ = reader.checked_capacity(class_count, 32, "Classes")?;
        for _ in 0..class_count {
            reader.skip_string("Classes")?;
            reader.skip_bytes(4, "Classes")?; // vtable_id
            if reader.read_flag_bool("Classes")? {
                reader.skip_bytes(4, "Classes")?;
            }
            let _ = reader.read_u64_usize("Classes", MAX_INSTANCE_SIZE_BYTES)?;
            let ref_count = reader.read_u32("Classes")? as usize;
            reader.skip_bytes(ref_count.saturating_mul(8), "Classes")?;
            let weak_count = reader.read_u32("Classes")? as usize;
            reader.skip_bytes(weak_count.saturating_mul(8), "Classes")?;
            let vtable_len = reader.read_u32("Classes")? as usize;
            reader.skip_bytes(vtable_len.saturating_mul(4), "Classes")?;
            let itable_len = reader.read_u32("Classes")? as usize;
            for _ in 0..itable_len {
                reader.skip_bytes(4, "Classes")?;
                let method_len = reader.read_u32("Classes")? as usize;
                reader.skip_bytes(method_len.saturating_mul(4), "Classes")?;
            }
            if reader.read_flag_bool("Classes")? {
                reader.skip_bytes(4, "Classes")?;
            }
            let field_types_len = reader.read_u32("Classes")? as usize;
            reader.skip_bytes(field_types_len.saturating_mul(9), "Classes")?;
            let field_names_len = reader.read_u32("Classes")? as usize;
            for _ in 0..field_names_len {
                reader.skip_bytes(8, "Classes")?;
                reader.skip_string("Classes")?;
                reader.skip_string("Classes")?;
            }
            if version_minor >= 3 {
                reader.skip_bytes(4, "Classes")?; // attr_flags
            }
        }

        // 5. Skip Functions
        let func_count = reader.read_u32("Functions")? as usize;
        let _ = reader.checked_capacity(func_count, 32, "Functions")?;
        for _ in 0..func_count {
            reader.skip_string("Functions")?;
            reader.skip_bytes(10, "Functions")?; // source_id(2)+param_count(2)+num_regs(2)+static_base(4)
            let inst_count = reader.read_u32("Functions")? as usize;
            reader.skip_bytes(inst_count.saturating_mul(8), "Functions")?;
            let ref_reg_count = reader.read_u32("Functions")? as usize;
            reader.skip_bytes(ref_reg_count.saturating_mul(2), "Functions")?;
            let handler_count = reader.read_u32("Functions")? as usize;
            for _ in 0..handler_count {
                reader.skip_bytes(8, "Functions")?; // try_start(4)+try_end(4)
                if reader.read_flag_bool("Functions")? {
                    reader.skip_string("Functions")?;
                }
                reader.skip_bytes(6, "Functions")?; // catch_reg(2)+handler_pc(4)
                if reader.read_flag_bool("Functions")? {
                    reader.skip_bytes(4, "Functions")?;
                }
                let try_ref_count = reader.read_u32("Functions")? as usize;
                reader.skip_bytes(try_ref_count.saturating_mul(2), "Functions")?;
            }
            let span_count = reader.read_u32("Functions")? as usize;
            reader.skip_bytes(span_count.saturating_mul(22), "Functions")?;
            let local_vars_len = reader.read_u32("Functions")? as usize;
            for _ in 0..local_vars_len {
                reader.skip_bytes(2, "Functions")?;
                reader.skip_string("Functions")?;
                reader.skip_string("Functions")?;
                reader.skip_string("Functions")?; // var_type_json
                reader.skip_bytes(9, "Functions")?; // start_pc(4)+end_pc(4)+is_param(1)
            }
            reader.skip_bytes(1, "Functions")?; // is_public
            reader.skip_string("Functions")?; // return_type
            let param_types_len = reader.read_u32("Functions")? as usize;
            for _ in 0..param_types_len {
                reader.skip_string("Functions")?;
            }
            if version_minor >= 1 {
                reader.skip_bytes(1, "Functions")?; // jit_mode
            }
            if version_minor >= 3 {
                reader.skip_bytes(4, "Functions")?; // attr_flags
            }
        }

        // 6. Metadata and Export Manifest
        let (package_name, package_version, package_description, mut export_manifest) =
            if reader.has_remaining() {
                let pkg_name = reader.read_string("Metadata")?;
                let pkg_version = reader.read_string("Metadata")?;
                let pkg_desc = reader.read_string("Metadata")?;
                let manifest_len = reader.read_u32("Metadata")? as usize;
                let manifest_slice = reader.read_bytes(manifest_len, "ExportManifest")?;
                let manifest: ExportManifest =
                    serde_json::from_slice(manifest_slice).map_err(|error| {
                        EmissionError::MalformedExportManifest {
                            reason: error.to_string(),
                        }
                    })?;
                (pkg_name, pkg_version, pkg_desc, manifest)
            } else {
                (
                    String::new(),
                    "0.1.0".to_string(),
                    String::new(),
                    ExportManifest::default(),
                )
            };

        // 7. Section 7: Exported AST
        let exported_ast_bytes = if reader.has_remaining() {
            let ast_len = reader.read_u32("ExportedAst")? as usize;
            reader.read_bytes(ast_len, "ExportedAst")?.to_vec()
        } else {
            export_manifest.exported_ast_bytes.clone()
        };
        export_manifest.exported_ast_bytes = exported_ast_bytes.clone();

        let build_profile = if !export_manifest.build_profile.is_empty() {
            export_manifest.build_profile.clone()
        } else {
            "debug".to_string()
        };
        let native_library_checksums = export_manifest.native_library_checksums.clone();
        let dynamic_libraries = export_manifest.dynamic_libraries.clone();
        let source_files = export_manifest.source_files.clone();

        // 8. Section 8: Attribute Metadata Table (JSON)
        let attributes = if (flags & FLAG_HAS_ATTRIBUTES) != 0 {
            let attr_len = reader.read_u32("Attributes")? as usize;
            let attr_slice = reader.read_bytes(attr_len, "Attributes")?;
            serde_json::from_slice(attr_slice).map_err(|err| {
                EmissionError::CorruptBinaryContainer {
                    section: "Attributes".to_string(),
                    details: format!("Failed to deserialize attribute metadata table: {err}"),
                }
            })?
        } else {
            AttributeMetadataTable::default()
        };

        Ok(BinaryProgram {
            magic,
            version_major,
            version_minor,
            flags,
            compiler_version,
            recommended_heap_size,
            recommended_rate_limit,
            entry_point_id,
            entry_point_symbol,
            static_space_size,
            static_symbols_map: Vec::new(),
            constant_pool: ConstantPool::new(),
            classes: Vec::new(),
            functions: Vec::new(),
            entry_point: export_manifest.entry_point.clone(),
            package_name,
            package_version,
            package_description,
            build_profile,
            native_library_checksums,
            dynamic_libraries,
            exported_ast_bytes,
            export_manifest,
            attributes,
            source_files,
            content_sha256,
        })
    }
}

const MAX_INSTANCE_SIZE_BYTES: usize = 64 * 1024 * 1024;

const fn const_parse_u16(input: &str) -> u16 {
    let bytes = input.as_bytes();
    let mut idx = 0;
    let mut val = 0u16;
    while idx < bytes.len() {
        let byte = bytes[idx];
        if byte >= b'0' && byte <= b'9' {
            val = val.saturating_mul(10).saturating_add((byte - b'0') as u16);
        }
        idx += 1;
    }
    val
}

fn checked_u32_len(len: usize, section: &str) -> Result<u32, EmissionError> {
    u32::try_from(len).map_err(|_| EmissionError::CorruptBinaryContainer {
        section: section.to_string(),
        details: format!("Element count or byte length {len} exceeds u32 container limit"),
    })
}

fn write_checked_string(
    buffer: &mut Vec<u8>,
    text: &str,
    section: &str,
) -> Result<(), EmissionError> {
    let bytes = text.as_bytes();
    let len_u32 = checked_u32_len(bytes.len(), section)?;
    buffer.extend_from_slice(&len_u32.to_le_bytes());
    buffer.extend_from_slice(bytes);
    Ok(())
}

/// Safe bounds-checked binary reader preventing integer overflow and buffer over-reads.
struct ByteReader<'buf> {
    data: &'buf [u8],
    offset: usize,
}

impl<'buf> ByteReader<'buf> {
    fn new(data: &'buf [u8]) -> Self {
        Self { data, offset: 0 }
    }

    fn has_remaining(&self) -> bool {
        self.offset < self.data.len()
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.offset)
    }

    fn checked_capacity(
        &self,
        count: usize,
        min_bytes_per_elem: usize,
        section: &str,
    ) -> Result<usize, EmissionError> {
        let available = self.remaining();
        let required_min = count.saturating_mul(min_bytes_per_elem);
        if required_min > available {
            return Err(EmissionError::UnexpectedEof {
                section: section.to_string(),
                required: required_min,
                available,
            });
        }
        Ok(count.min(4096))
    }

    fn read_bytes(&mut self, count: usize, section: &str) -> Result<&'buf [u8], EmissionError> {
        let available = self.remaining();
        if count > available {
            return Err(EmissionError::UnexpectedEof {
                section: section.to_string(),
                required: count,
                available,
            });
        }
        let slice = &self.data[self.offset..self.offset + count];
        self.offset += count;
        Ok(slice)
    }

    fn read_u8(&mut self, section: &str) -> Result<u8, EmissionError> {
        let bytes = self.read_bytes(1, section)?;
        Ok(bytes[0])
    }

    fn read_flag_bool(&mut self, section: &str) -> Result<bool, EmissionError> {
        match self.read_u8(section)? {
            0 => Ok(false),
            1 => Ok(true),
            invalid_tag => Err(EmissionError::CorruptBinaryContainer {
                section: section.to_string(),
                details: format!(
                    "Invalid boolean/option flag byte 0x{invalid_tag:02X} (expected 0 or 1)"
                ),
            }),
        }
    }

    fn read_u16(&mut self, section: &str) -> Result<u16, EmissionError> {
        let bytes = self.read_bytes(2, section)?;
        let mut arr = [0u8; 2];
        arr.copy_from_slice(bytes);
        Ok(u16::from_le_bytes(arr))
    }

    fn read_u32(&mut self, section: &str) -> Result<u32, EmissionError> {
        let bytes = self.read_bytes(4, section)?;
        let mut arr = [0u8; 4];
        arr.copy_from_slice(bytes);
        Ok(u32::from_le_bytes(arr))
    }

    fn read_i64(&mut self, section: &str) -> Result<i64, EmissionError> {
        let bytes = self.read_bytes(8, section)?;
        let mut arr = [0u8; 8];
        arr.copy_from_slice(bytes);
        Ok(i64::from_le_bytes(arr))
    }

    fn read_u64(&mut self, section: &str) -> Result<u64, EmissionError> {
        let bytes = self.read_bytes(8, section)?;
        let mut arr = [0u8; 8];
        arr.copy_from_slice(bytes);
        Ok(u64::from_le_bytes(arr))
    }

    fn read_u64_usize(
        &mut self,
        section: &str,
        max_allowed: usize,
    ) -> Result<usize, EmissionError> {
        let raw = self.read_u64(section)?;
        let value = usize::try_from(raw).map_err(|_| EmissionError::CorruptBinaryContainer {
            section: section.to_string(),
            details: format!("Size value {raw} exceeds host pointer width"),
        })?;
        if value > max_allowed {
            return Err(EmissionError::CorruptBinaryContainer {
                section: section.to_string(),
                details: format!("Size value {value} exceeds maximum allowed limit {max_allowed}"),
            });
        }
        Ok(value)
    }

    fn read_string(&mut self, section: &str) -> Result<String, EmissionError> {
        let len = self.read_u32(section)? as usize;
        let bytes = self.read_bytes(len, section)?;
        String::from_utf8(bytes.to_vec()).map_err(|err| EmissionError::CorruptBinaryContainer {
            section: section.to_string(),
            details: format!("Invalid UTF-8 string encoding: {err}"),
        })
    }

    fn skip_bytes(&mut self, count: usize, section: &str) -> Result<(), EmissionError> {
        let available = self.remaining();
        if count > available {
            return Err(EmissionError::UnexpectedEof {
                section: section.to_string(),
                required: count,
                available,
            });
        }
        self.offset += count;
        Ok(())
    }

    fn skip_string(&mut self, section: &str) -> Result<(), EmissionError> {
        let len = self.read_u32(section)? as usize;
        self.skip_bytes(len, section)
    }
}

#[cfg(test)]
mod heap_size_tests {
    use super::*;

    #[test]
    fn slxb_roundtrip_preserves_recommended_heap_size_and_thread_mode() {
        let mut prog = BinaryProgram::new();
        prog.package_name = "heap_pkg".to_string();
        prog.set_recommended_heap_size(Some(128 * 1024 * 1024));
        prog.set_thread_mode(crate::bytecode::function::ThreadMode::Fiber);

        let bytes = prog.try_to_bytes().expect("serialize");
        let full = BinaryProgram::from_bytes(&bytes).expect("deserialize full");
        assert_eq!(full.recommended_heap_size(), Some(128 * 1024 * 1024));
        assert_eq!(
            full.thread_mode(),
            crate::bytecode::function::ThreadMode::Fiber
        );

        let manifest_only =
            BinaryProgram::from_bytes_manifest_only(&bytes).expect("deserialize manifest");
        assert_eq!(
            manifest_only.recommended_heap_size(),
            Some(128 * 1024 * 1024)
        );
        assert_eq!(
            manifest_only.thread_mode(),
            crate::bytecode::function::ThreadMode::Fiber
        );

        let mut none_prog = BinaryProgram::new();
        none_prog.set_recommended_heap_size(None);
        let none_bytes = none_prog.try_to_bytes().expect("serialize none");
        let none_decoded = BinaryProgram::from_bytes(&none_bytes).expect("deserialize none");
        assert_eq!(none_decoded.recommended_heap_size(), None);
    }

    #[test]
    fn manifest_heap_size_parses_and_rejects_invalid_values() {
        let valid_yaml = r#"
configuration:
  name: heap_test
profiles:
  release:
    heap_size: "64MB"
"#;
        let manifest =
            crate::project::ProjectManifest::from_yaml_str(valid_yaml).expect("valid manifest");
        let resolved = manifest
            .resolve_profile("release")
            .expect("resolve release");
        assert_eq!(resolved.heap_size, Some(64 * 1024 * 1024));

        assert_eq!(
            crate::project::parse_byte_size("2GB"),
            Ok(2 * 1024 * 1024 * 1024)
        );
        assert_eq!(crate::project::parse_byte_size("16kb"), Ok(16 * 1024));
        assert_eq!(crate::project::parse_byte_size("4096"), Ok(4096));
        assert!(crate::project::parse_byte_size("").is_err());

        let zero_yaml = r#"
configuration:
  name: heap_zero
profiles:
  release:
    heap_size: "0MB"
"#;
        let zero_manifest =
            crate::project::ProjectManifest::from_yaml_str(zero_yaml).expect("parse zero yaml");
        assert!(zero_manifest.resolve_profile("release").is_err());
    }

    #[test]
    fn slxb_roundtrip_preserves_recommended_rate_limit() {
        let mut prog = BinaryProgram::new();
        prog.package_name = "rate_pkg".to_string();
        prog.set_recommended_rate_limit(Some(250_000));

        let bytes = prog.try_to_bytes().expect("serialize");
        let full = BinaryProgram::from_bytes(&bytes).expect("deserialize full");
        assert_eq!(full.version_minor, 7);
        assert_eq!(full.recommended_rate_limit(), Some(250_000));

        let manifest_only =
            BinaryProgram::from_bytes_manifest_only(&bytes).expect("deserialize manifest");
        assert_eq!(manifest_only.recommended_rate_limit(), Some(250_000));

        let mut none_prog = BinaryProgram::new();
        none_prog.set_recommended_rate_limit(None);
        let none_bytes = none_prog.try_to_bytes().expect("serialize none");
        let none_decoded = BinaryProgram::from_bytes(&none_bytes).expect("deserialize none");
        assert_eq!(none_decoded.recommended_rate_limit(), None);
    }

    #[test]
    fn manifest_rate_limit_parses_alias_and_rejects_zero() {
        let valid_yaml = r#"
configuration:
  name: rate_test
profiles:
  release:
    rate_limit: 50000
"#;
        let manifest =
            crate::project::ProjectManifest::from_yaml_str(valid_yaml).expect("valid manifest");
        let resolved = manifest
            .resolve_profile("release")
            .expect("resolve release");
        assert_eq!(resolved.rate_limit, Some(50_000));

        let alias_yaml = r#"
configuration:
  name: rate_alias_test
profiles:
  release:
    max_ops_per_second: 12000
"#;
        let alias_manifest =
            crate::project::ProjectManifest::from_yaml_str(alias_yaml).expect("valid alias");
        let alias_resolved = alias_manifest
            .resolve_profile("release")
            .expect("resolve alias release");
        assert_eq!(alias_resolved.rate_limit, Some(12_000));

        let zero_yaml = r#"
configuration:
  name: rate_zero_test
profiles:
  release:
    rate_limit: 0
"#;
        let zero_manifest =
            crate::project::ProjectManifest::from_yaml_str(zero_yaml).expect("parse zero yaml");
        assert!(zero_manifest.resolve_profile("release").is_err());
    }
}
