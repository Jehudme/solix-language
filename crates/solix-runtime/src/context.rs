//! Runtime execution context, module loader, and relocatable symbol registries.

#![forbid(unsafe_code)]

use crate::exceptions::RuntimeError;
use crate::native::{LoadedSharedLibrary, NativeCallback, NativeRegistry};
use crate::options::RuntimeOptions;
use solix_common::bytecode::{
    BinaryProgram, CompiledClass, CompiledFunction, ConstantPool, Instruction, OpCode,
};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

/// Metadata for an individual binary loaded into the virtual machine.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadedBinary {
    /// Zero-based sequence index of this binary within the loaded units list.
    pub binary_id: usize,
    /// Base slot offset in contiguous static memory reserved for this binary.
    pub static_base_offset: u32,
    /// Base offset added to local function table indices for intra-binary relocation.
    pub function_id_offset: u32,
    /// Total static memory slots required by this unit.
    pub static_space_size: u32,
    /// Default entry point function ID in this binary, if defined.
    pub entry_point_id: Option<u32>,
    /// Default entry point symbol in this binary, if defined.
    pub entry_point_symbol: Option<String>,
    /// Immutable constant pool associated with this binary.
    pub constant_pool: ConstantPool,
    /// Object class layouts and virtual method tables defined in this binary.
    pub classes: Vec<CompiledClass>,
    /// Number of compiled functions provided by this binary.
    pub function_count: usize,
    /// Whether this binary was compiled with the debug profile.
    pub is_debug_profile: bool,
    /// Preferred guest thread mode stamped into the binary header (`Os` or `Fiber`).
    pub thread_mode: crate::options::ThreadMode,
    /// Optional recommended dynamic heap size hint (in bytes) stamped into the binary header.
    pub recommended_heap_size: Option<u64>,
    /// Optional recommended bytecode rate limit (ops per second) stamped into the binary header.
    pub recommended_rate_limit: Option<u64>,
    /// Canonical source files registered with this binary.
    pub source_files: Vec<String>,
    /// Normalized root package name owning this binary (empty if unnamed).
    pub package_name: String,
    /// Full 64-character lowercase SHA-256 hex digest computed once on load.
    pub sha256: String,
    /// Accepted 16-character SHA-256 prefixes for content-addressed symbol matching
    /// (always contains `&sha256[..16]`; also contains requested aliases under `--no-verify`).
    pub accepted_hash16_prefixes: Vec<String>,
}

/// Pre-computed runtime metadata for a compiled function to eliminate per-call lookups.
#[derive(Debug, Clone)]
pub struct FunctionRuntimeMeta {
    /// Index of the owning LoadedBinary in context.loaded_binaries.
    pub binary_id: usize,
    /// Direct function pointer if this function is a native host function / builtin.
    pub native_fn: Option<NativeCallback>,
    /// Function ID offset for the owning binary.
    pub func_id_offset: u32,
    /// Relocated static variable base slot offset for the owning module.
    pub static_base_offset: u32,
    /// Virtual register window size required by this function frame.
    pub num_registers: u16,
    /// Logical instruction length before optional load-time sentinel `Return`.
    pub logical_inst_len: usize,
    /// Pre-classified trivial leaf kind (`0` = none, `1` = return param, `2` = add_imm, `3` = sub_imm, `4` = mul_imm).
    pub trivial_leaf_kind: u8,
    /// Parameter register index read by the trivial leaf fast-call evaluator.
    pub trivial_leaf_param: u8,
    /// Signed 16-bit immediate used by trivial 2-instruction arithmetic leaf fast-call evaluation.
    pub trivial_leaf_imm: i16,
    /// Whether this function has any reference registers that require ARC tracking.
    pub has_references: bool,
    /// Whether this function has debug symbols (source map and/or local variables).
    pub has_debug_symbols: bool,
    /// Per-function JIT execution policy compiled into this function.
    pub jit_mode: crate::options::JitMode,
    /// Pre-computed bitmask of built-in `ATTR_FLAG_*` bits.
    pub attr_flags: u32,
}

/// JIT-inlined intrinsic operations registered by native libraries (e.g., `solix-standart`).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JitIntrinsic {
    /// `float64` square root (`sqrt`).
    SqrtF64 = 0,
    /// Scalar absolute value (`int32`, `int64`, or `float64`, dispatched by operand/return `RegType`).
    Abs = 1,
    /// `float64` floor (`floor`).
    FloorF64 = 2,
    /// `float64` ceiling (`ceil`).
    CeilF64 = 3,
    /// `float64` truncate toward zero (`trunc`).
    TruncF64 = 4,
    /// `float64` round to nearest (`round`).
    RoundF64 = 5,
    /// `float64` copy sign (`copy_sign`).
    CopySignF64 = 6,
    /// Scalar minimum (`int32`, `int64`, or `float64`, dispatched by operand/return `RegType`).
    Min = 7,
    /// Scalar maximum (`int32`, `int64`, or `float64`, dispatched by operand/return `RegType`).
    Max = 8,
    /// Scalar clamp (`int32`, `int64`, or `float64`: `min(max(val, lo), hi)`).
    Clamp = 9,
    /// Scalar sign (`int32`, `int64`, or `float64`: `-1`, `0`, or `1`).
    Sign = 10,
    /// `float64` degrees-to-radians conversion (`val * (PI / 180.0)`).
    ToRadiansF64 = 11,
    /// `float64` radians-to-degrees conversion (`val * (180.0 / PI)`).
    ToDegreesF64 = 12,
}

impl JitIntrinsic {
    /// Decodes a `JitIntrinsic` discriminant from its C-ABI `u8` tag.
    #[must_use]
    pub const fn from_u8(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::SqrtF64),
            1 => Some(Self::Abs),
            2 => Some(Self::FloorF64),
            3 => Some(Self::CeilF64),
            4 => Some(Self::TruncF64),
            5 => Some(Self::RoundF64),
            6 => Some(Self::CopySignF64),
            7 => Some(Self::Min),
            8 => Some(Self::Max),
            9 => Some(Self::Clamp),
            10 => Some(Self::Sign),
            11 => Some(Self::ToRadiansF64),
            12 => Some(Self::ToDegreesF64),
            _ => None,
        }
    }
}

/// Active runtime execution context and relocatable symbol/metadata tables.
#[derive(Debug, Clone)]
pub struct RuntimeContext {
    /// Active runtime configuration options.
    pub options: RuntimeOptions,
    /// Loaded dynamic shared libraries kept alive for runtime execution.
    pub shared_libraries: Vec<LoadedSharedLibrary>,
    /// Resolved host and C-ABI native functions repository.
    pub native_registry: NativeRegistry,
    /// Metadata for each loaded binary unit.
    pub loaded_binaries: Vec<LoadedBinary>,
    /// Global lookup table mapping fully qualified symbols to global function indices.
    pub symbol_to_function_id: HashMap<String, u32>,
    /// Global lookup table mapping fully qualified static variable symbols to global static slots.
    pub symbol_to_static_slot: HashMap<String, u32>,
    /// Global lookup table mapping fully qualified class symbols to (vtable_id, instance_size).
    pub symbol_to_vtable_id: HashMap<String, (u32, usize)>,
    /// Flattened array of all compiled functions across all loaded binaries with relocated offsets.
    pub all_functions: Vec<CompiledFunction>,
    /// Flattened array of pre-computed runtime metadata for each compiled function.
    pub function_meta: Vec<FunctionRuntimeMeta>,
    /// Flattened array of all compiled class descriptors.
    pub all_classes: Vec<CompiledClass>,
    /// Fast direct lookup table for compiled classes indexed directly by `vtable_id`.
    pub vtable_lookup: Vec<Option<CompiledClass>>,
    /// Compact `O(1)` virtual method tables indexed by `[vtable_id][slot]`.
    pub flat_vtables: Vec<Box<[u32]>>,
    /// Compact `O(1)` interface method tables indexed by `[vtable_id][dispatch_iface_id][slot]`.
    pub flat_itables: Vec<Box<[Box<[u32]>]>>,
    /// Maps dense `CallInterface` dispatch IDs (`1..=255`) back to relocated interface `vtable_id`s.
    /// Index `0` is unused (`0`).
    pub iface_dispatch_to_vtable_id: Vec<u32>,
    /// Pre-computed static acyclicity flag per `vtable_id` (skips cycle collector purple push when `true`).
    pub class_acyclic: Vec<bool>,
    /// Pre-computed JIT intrinsic classification indexed by `global_func_id` (`O(1)` lookup).
    pub func_intrinsics: Vec<Option<JitIntrinsic>>,
    /// Data-driven symbol-to-intrinsic table populated once when libraries/binaries load.
    pub symbol_intrinsics: HashMap<String, JitIntrinsic>,
    /// Total static variable slots reserved across all loaded binaries.
    pub total_static_space: u32,
    /// Global function ID of the resolved program entry point, if available.
    pub entry_point_function_id: Option<u32>,
    /// List of static module `@init` function IDs to execute prior to the entry point.
    pub init_function_ids: Vec<u32>,
    /// Merged and relocated attribute metadata table from all loaded binaries.
    pub runtime_attributes: solix_common::bytecode::AttributeMetadataTable,
}

impl RuntimeContext {
    /// Constructs a new `RuntimeContext` from the provided configuration options.
    ///
    /// Reads any specified binary files, resolves multi-binary partition offsets,
    /// registers exported symbols, and locates the program entry point.
    ///
    /// # Errors
    /// Returns `RuntimeError::BinaryLoadError` if reading from disk or deserialization fails.
    pub fn new(mut options: RuntimeOptions) -> Result<Self, RuntimeError> {
        // Load file-based binaries from paths
        let paths = std::mem::take(&mut options.binary_paths);
        for path in paths {
            let binary = Self::load_binary_file(&path)?;
            options.binaries.push(binary);
        }

        // Verify compiler version compatibility for all preloaded binaries
        for binary in &options.binaries {
            binary
                .check_compiler_compatibility()
                .map_err(|err| RuntimeError::BinaryLoadError {
                    reason: format!("{err}"),
                })?;
        }

        // Verify SemVer compatibility across dependencies and auto-mount external modules
        verify_and_resolve_runtime_dependencies(&mut options)?;

        let mut loaded_binaries = Vec::with_capacity(options.binaries.len());
        let mut symbol_to_function_id = HashMap::new();
        let mut symbol_to_static_slot = HashMap::new();
        let mut symbol_to_vtable_id = HashMap::new();
        let mut all_functions = Vec::new();
        let mut all_classes = Vec::new();
        let mut call_interface_sites: Vec<(usize, usize, u32, u16)> = Vec::new();
        let mut binary_init_ids: Vec<Vec<u32>> = vec![Vec::new(); options.binaries.len()];

        let mut defined_functions: HashMap<String, String> = HashMap::new();
        let mut defined_classes: HashMap<String, (String, bool)> = HashMap::new();
        let mut defined_statics: HashMap<String, String> = HashMap::new();

        let generic_template_names: std::collections::HashSet<String> = options
            .binaries
            .iter()
            .flat_map(|binary_item| {
                binary_item
                    .export_manifest
                    .generic_templates
                    .iter()
                    .map(|template_item| template_item.name.clone())
            })
            .collect();

        let all_loaded_pkg_names: std::collections::HashSet<String> = options
            .binaries
            .iter()
            .map(|binary_item| binary_item.package_name.trim().replace('.', "::"))
            .filter(|pkg_name| !pkg_name.is_empty())
            .collect();

        let mut current_static_offset: u32 = 0;
        let mut current_function_offset: u32 = 0;
        let mut current_vtable_offset: u32 = 0;
        let mut runtime_attributes = solix_common::bytecode::AttributeMetadataTable::default();

        for (binary_idx, binary) in options.binaries.iter().enumerate() {
            let binary_label = if binary.package_name.is_empty() {
                format!("binary#{binary_idx}")
            } else {
                format!("{}@{}", binary.package_name, binary.package_version)
            };
            let normalized_pkg = binary.package_name.trim().replace('.', "::");
            let full_sha256 = binary.compute_sha256();
            let actual_hash16 = solix_common::sha256_prefix_16(&full_sha256).to_string();
            let mut accepted_hash16_prefixes = Vec::new();
            if !actual_hash16.is_empty() {
                accepted_hash16_prefixes.push(actual_hash16.clone());
            }
            if !options.verify_checksums && !normalized_pkg.is_empty() {
                let parsed_bin_ver =
                    solix_common::solver::PackageVersion::parse(&binary.package_version).ok();
                for other_binary in &options.binaries {
                    for dep_req in &other_binary.export_manifest.dependencies {
                        let req_pkg = dep_req.name.trim().replace('.', "::");
                        let version_compatible = parsed_bin_ver
                            .as_ref()
                            .is_none_or(|ver| ver.is_compatible_with(&dep_req.version));
                        let exact_owner_loaded = options.binaries.iter().any(|cand| {
                            cand.package_name.trim().replace('.', "::") == req_pkg
                                && !dep_req.sha256.is_empty()
                                && cand.compute_sha256() == dep_req.sha256
                        });
                        if req_pkg == normalized_pkg
                            && !dep_req.sha256.is_empty()
                            && version_compatible
                            && !exact_owner_loaded
                        {
                            let alias_hash16 =
                                solix_common::sha256_prefix_16(&dep_req.sha256).to_string();
                            if !alias_hash16.is_empty()
                                && !accepted_hash16_prefixes.contains(&alias_hash16)
                            {
                                accepted_hash16_prefixes.push(alias_hash16);
                            }
                        }
                    }
                }
            }

            let is_builtin_prelude_symbol = |raw_symbol: &str| -> bool {
                [
                    "solix::core::Exception",
                    "solix::core::RuntimeException",
                    "solix::core::ArithmeticException",
                    "solix::core::NullPointerException",
                    "solix::core::IndexOutOfBoundsException",
                    "solix::core::InvalidCastException",
                    "solix::core::ArrayStoreException",
                    "solix::core::OutOfMemoryException",
                    "solix::core::StackOverflowError",
                    "solix::core::AssertionError",
                    "solix::core::ThreadState",
                    "solix::core::ThreadPriority",
                    "solix::core::ThreadInterruptedException",
                    "solix::core::ThreadAbortError",
                    "solix::core::ThreadStateException",
                    "solix::core::Thread",
                    "solix::core::LockPoisonedException",
                    "solix::core::LockStateException",
                    "solix::core::Atomic",
                    "solix::core::Mutex",
                    "solix::core::ReadLock",
                    "solix::core::WriteLock",
                    "solix::core::ConditionVariable",
                    "solix::core::Attribute",
                    "solix::core::RetentionPolicy",
                    "solix::core::AttributeTarget",
                    "solix::core::Retention",
                    "solix::core::Target",
                    "solix::core::Repeatable",
                    "solix::core::Requires",
                    "solix::core::ConflictsWith",
                    "solix::core::Conditional",
                    "solix::core::InlineMode",
                    "solix::core::JitMode",
                    "solix::core::Keep",
                    "solix::core::Inline",
                    "solix::core::Jit",
                    "solix::core::EntryPoint",
                    "solix::core::Deprecated",
                    "solix::core::Suppress",
                    "solix::core::MustUse",
                    "solix::core::Experimental",
                    "solix::core::Generated",
                    "solix::core::PrimitiveNumber",
                    "solix::core::PrimitiveArray",
                    "solix::core::PrimitiveNumberArray",
                ]
                .iter()
                .any(|prefix| {
                    raw_symbol == *prefix || raw_symbol.starts_with(&format!("{prefix}::"))
                })
            };

            let dedup_symbol_key = |raw_symbol: &str| -> String {
                if !normalized_pkg.is_empty()
                    && !actual_hash16.is_empty()
                    && (raw_symbol == normalized_pkg
                        || raw_symbol.starts_with(&format!("{normalized_pkg}::")))
                {
                    solix_common::mangle_external_symbol(
                        &normalized_pkg,
                        &actual_hash16,
                        raw_symbol,
                    )
                } else {
                    raw_symbol.to_string()
                }
            };

            let is_forwarded_dep_symbol = |raw_symbol: &str| -> bool {
                solix_common::parse_hashed_symbol_prefix(raw_symbol).is_some_and(
                    |(sym_pkg, sym_hash, _)| {
                        sym_pkg != normalized_pkg
                            || (!actual_hash16.is_empty() && sym_hash != actual_hash16)
                    },
                )
            };

            let dep_pkg_prefixes: std::collections::HashSet<String> = binary
                .export_manifest
                .dependencies
                .iter()
                .map(|dep_req| dep_req.name.trim().replace('.', "::"))
                .filter(|dep_pkg| !dep_pkg.is_empty() && *dep_pkg != normalized_pkg)
                .collect();

            let is_bundled_dep_symbol = |raw_symbol: &str| -> bool {
                if is_forwarded_dep_symbol(raw_symbol) {
                    return true;
                }
                if !normalized_pkg.is_empty()
                    && let Some((sym_pkg, _)) = raw_symbol.split_once("::")
                    && sym_pkg != normalized_pkg
                    && (dep_pkg_prefixes.contains(sym_pkg)
                        || all_loaded_pkg_names.contains(sym_pkg))
                {
                    return true;
                }
                false
            };

            let forwarded_raw_statics: std::collections::HashSet<String> = binary
                .static_symbols_map
                .iter()
                .filter_map(|(sym, _)| {
                    let (sym_pkg, sym_hash, rest) = solix_common::parse_hashed_symbol_prefix(sym)?;
                    if sym_pkg != normalized_pkg
                        || (!actual_hash16.is_empty() && sym_hash != actual_hash16)
                    {
                        Some(format!("{sym_pkg}::{rest}"))
                    } else {
                        None
                    }
                })
                .collect();

            // Check duplicate static symbols across modules
            for (static_symbol, _) in &binary.static_symbols_map {
                if is_bundled_dep_symbol(static_symbol)
                    || forwarded_raw_statics.contains(static_symbol)
                {
                    continue;
                }
                let dedup_key = dedup_symbol_key(static_symbol);
                if let Some(first_module) = defined_statics.get(&dedup_key) {
                    if first_module != &binary_label {
                        return Err(RuntimeError::DuplicateSymbolDefinition {
                            kind: "static variable".to_string(),
                            symbol: static_symbol.clone(),
                            first_module: first_module.clone(),
                            second_module: binary_label.clone(),
                        });
                    }
                } else {
                    defined_statics.insert(dedup_key, binary_label.clone());
                }
            }

            // Check duplicate classes across modules
            for class in &binary.classes {
                if is_bundled_dep_symbol(&class.symbol) {
                    continue;
                }
                let is_generic_instantiation =
                    class.symbol.contains('<') && class.symbol.contains('>');
                let is_generic_template = generic_template_names.iter().any(|template_name| {
                    &class.symbol == template_name
                        || class.symbol.ends_with(&format!("::{template_name}"))
                        || template_name.ends_with(&format!("::{}", class.symbol))
                });
                if !is_generic_instantiation && !is_generic_template {
                    let dedup_key = dedup_symbol_key(&class.symbol);
                    let is_empty_interface_desc = class.instance_size == 8
                        && class.vtable.is_empty()
                        && class.reference_field_offsets.is_empty();
                    if let Some((first_module, first_is_empty_iface)) =
                        defined_classes.get(&dedup_key)
                    {
                        if first_module != &binary_label
                            && !is_builtin_prelude_symbol(&class.symbol)
                            && !(is_empty_interface_desc && *first_is_empty_iface)
                        {
                            return Err(RuntimeError::DuplicateSymbolDefinition {
                                kind: "class".to_string(),
                                symbol: class.symbol.clone(),
                                first_module: first_module.clone(),
                                second_module: binary_label.clone(),
                            });
                        }
                    } else {
                        defined_classes
                            .insert(dedup_key, (binary_label.clone(), is_empty_interface_desc));
                    }
                }
            }

            // Check duplicate functions across modules
            for func in &binary.functions {
                if is_bundled_dep_symbol(&func.symbol) {
                    continue;
                }
                let is_synthetic = solix_common::is_module_synthetic_symbol(&func.symbol)
                    || func.symbol.starts_with("<lambda_");
                let is_generic_instantiation =
                    func.symbol.contains('<') && func.symbol.contains('>');
                let is_generic_template = generic_template_names.contains(&func.symbol)
                    || generic_template_names.iter().any(|template_name| {
                        func.symbol.starts_with(template_name)
                            || template_name.ends_with(&format!(
                                "::{}",
                                func.symbol.split("::").next().unwrap_or("")
                            ))
                            || (func.symbol.contains("::")
                                && func.symbol.split("::").next() == Some(template_name.as_str()))
                    });
                if !is_synthetic && !is_generic_instantiation && !is_generic_template {
                    let dedup_key = dedup_symbol_key(&func.symbol);
                    if let Some(first_module) = defined_functions.get(&dedup_key) {
                        if first_module != &binary_label && !is_builtin_prelude_symbol(&func.symbol)
                        {
                            return Err(RuntimeError::DuplicateSymbolDefinition {
                                kind: "function".to_string(),
                                symbol: func.symbol.clone(),
                                first_module: first_module.clone(),
                                second_module: binary_label.clone(),
                            });
                        }
                    } else {
                        defined_functions.insert(dedup_key, binary_label.clone());
                    }
                }
            }

            let func_offset = current_function_offset;
            let stat_offset = current_static_offset;
            let vtable_offset = current_vtable_offset;
            let func_count = binary.functions.len();

            let mut loaded_unit = LoadedBinary {
                binary_id: binary_idx,
                static_base_offset: stat_offset,
                function_id_offset: func_offset,
                static_space_size: binary.static_space_size,
                entry_point_id: binary.entry_point_id,
                entry_point_symbol: binary.entry_point_symbol.clone(),
                constant_pool: binary.constant_pool.clone(),
                classes: Vec::with_capacity(binary.classes.len()),
                function_count: func_count,
                is_debug_profile: binary.build_profile == "debug",
                thread_mode: binary.thread_mode(),
                recommended_heap_size: binary.recommended_heap_size(),
                recommended_rate_limit: binary.recommended_rate_limit(),
                source_files: binary.source_files.clone(),
                package_name: normalized_pkg.clone(),
                sha256: full_sha256,
                accepted_hash16_prefixes: accepted_hash16_prefixes.clone(),
            };

            // Register static symbols
            for (symbol, local_slot) in &binary.static_symbols_map {
                if *local_slot >= binary.static_space_size {
                    return Err(RuntimeError::BinaryLoadError {
                        reason: format!(
                            "Static symbol '{symbol}' local slot {local_slot} exceeds binary static space size {}",
                            binary.static_space_size
                        ),
                    });
                }
                let global_slot = stat_offset.checked_add(*local_slot).ok_or_else(|| {
                    RuntimeError::BinaryLoadError {
                        reason: format!("Static symbol '{symbol}' global slot overflow"),
                    }
                })?;
                symbol_to_static_slot
                    .entry(symbol.clone())
                    .or_insert(global_slot);
                if !normalized_pkg.is_empty() {
                    for hash16 in &accepted_hash16_prefixes {
                        let hashed_static =
                            solix_common::mangle_external_symbol(&normalized_pkg, hash16, symbol);
                        symbol_to_static_slot.insert(hashed_static, global_slot);
                    }
                }
                let simple = symbol.rsplit(['.', ':']).next().unwrap_or(symbol);
                if simple != symbol {
                    symbol_to_static_slot
                        .entry(simple.to_string())
                        .or_insert(global_slot);
                }
            }

            // Register and relocate classes
            const MAX_TABLE_ID: u32 = 65_536;
            let mut max_vtable_id: u32 = 0;
            for class in &binary.classes {
                if class.vtable_id >= MAX_TABLE_ID {
                    return Err(RuntimeError::BinaryLoadError {
                        reason: format!(
                            "Class '{}' vtable_id {} exceeds safety limit {MAX_TABLE_ID}",
                            class.symbol, class.vtable_id
                        ),
                    });
                }
                if class.vtable_id >= max_vtable_id {
                    max_vtable_id = class.vtable_id + 1;
                }
                let mut relocated_class = class.clone();
                relocated_class.vtable_id = relocated_class
                    .vtable_id
                    .checked_add(vtable_offset)
                    .ok_or_else(|| RuntimeError::BinaryLoadError {
                        reason: "Class vtable_id relocation overflow".to_string(),
                    })?;
                if let Some(base_id) = relocated_class.base_vtable_id {
                    relocated_class.base_vtable_id =
                        Some(base_id.checked_add(vtable_offset).ok_or_else(|| {
                            RuntimeError::BinaryLoadError {
                                reason: "Class base_vtable_id relocation overflow".to_string(),
                            }
                        })?);
                }
                for slot_func in &mut relocated_class.vtable {
                    if *slot_func == u32::MAX {
                        continue;
                    }
                    *slot_func = slot_func.checked_add(func_offset).ok_or_else(|| {
                        RuntimeError::BinaryLoadError {
                            reason: "Class vtable slot relocation overflow".to_string(),
                        }
                    })?;
                }
                for (iface_id, iface_methods) in &mut relocated_class.itable {
                    if *iface_id >= MAX_TABLE_ID {
                        return Err(RuntimeError::BinaryLoadError {
                            reason: format!(
                                "Class '{}' interface id {} exceeds safety limit {MAX_TABLE_ID}",
                                class.symbol, *iface_id
                            ),
                        });
                    }
                    *iface_id = iface_id.checked_add(vtable_offset).ok_or_else(|| {
                        RuntimeError::BinaryLoadError {
                            reason: "Interface ID relocation overflow".to_string(),
                        }
                    })?;
                    for slot_func in iface_methods {
                        if *slot_func == u32::MAX {
                            continue;
                        }
                        *slot_func = slot_func.checked_add(func_offset).ok_or_else(|| {
                            RuntimeError::BinaryLoadError {
                                reason: "Interface method slot relocation overflow".to_string(),
                            }
                        })?;
                    }
                }
                if let Some(dtor_id) = &mut relocated_class.destructor_id {
                    *dtor_id = dtor_id.checked_add(func_offset).ok_or_else(|| {
                        RuntimeError::BinaryLoadError {
                            reason: "Class destructor ID relocation overflow".to_string(),
                        }
                    })?;
                }
                if vtable_offset > 0 {
                    for (_field_offset, type_tag) in &mut relocated_class.field_types {
                        if (*type_tag & 0x80) != 0 {
                            let old_vid = u32::from(*type_tag & 0x7F);
                            if let Some(new_vid) = old_vid.checked_add(vtable_offset)
                                && new_vid <= 0x7F
                            {
                                *type_tag = 0x80 | (new_vid as u8);
                            } else {
                                // 7-bit field type tag cannot encode relocated vtable_id > 127;
                                // clear to unknown (0) so cycle analysis treats it conservatively.
                                *type_tag = 0;
                            }
                        }
                    }
                }

                symbol_to_vtable_id
                    .entry(relocated_class.symbol.clone())
                    .or_insert((relocated_class.vtable_id, relocated_class.instance_size));
                if !normalized_pkg.is_empty() {
                    for hash16 in &accepted_hash16_prefixes {
                        let hashed_cls = solix_common::mangle_external_symbol(
                            &normalized_pkg,
                            hash16,
                            &relocated_class.symbol,
                        );
                        symbol_to_vtable_id.insert(
                            hashed_cls,
                            (relocated_class.vtable_id, relocated_class.instance_size),
                        );
                    }
                }
                let simple = relocated_class
                    .symbol
                    .rsplit(['.', ':'])
                    .next()
                    .unwrap_or(&relocated_class.symbol);
                if simple != relocated_class.symbol {
                    symbol_to_vtable_id
                        .entry(simple.to_string())
                        .or_insert((relocated_class.vtable_id, relocated_class.instance_size));
                }

                loaded_unit.classes.push(relocated_class.clone());
                all_classes.push(relocated_class);
            }

            // Register functions and relocate static base offset + instructions
            for (local_index, compiled_function) in binary.functions.iter().enumerate() {
                let global_function_id = func_offset + local_index as u32;
                let clean_symbol = compiled_function
                    .symbol
                    .split('(')
                    .next()
                    .unwrap_or(&compiled_function.symbol);
                let has_param_sig = clean_symbol != compiled_function.symbol;
                if has_param_sig {
                    symbol_to_function_id
                        .entry(compiled_function.symbol.clone())
                        .or_insert(global_function_id);
                    symbol_to_function_id
                        .entry(clean_symbol.to_string())
                        .or_insert(global_function_id);
                } else {
                    symbol_to_function_id
                        .entry(compiled_function.symbol.clone())
                        .or_insert(global_function_id);
                }

                let is_constructor = solix_common::is_ctor_symbol(clean_symbol);
                let is_destructor = solix_common::is_dtor_symbol(clean_symbol);
                let arity_for_call = if is_constructor {
                    compiled_function.param_count.saturating_sub(1)
                } else {
                    compiled_function.param_count
                };

                if !is_destructor {
                    symbol_to_function_id
                        .entry(format!("{clean_symbol}/{arity_for_call}"))
                        .or_insert(global_function_id);
                    if arity_for_call == 0 && !has_param_sig {
                        symbol_to_function_id
                            .entry(format!("{clean_symbol}()"))
                            .or_insert(global_function_id);
                    }
                }

                if !normalized_pkg.is_empty() {
                    let pkg_qualified_full = solix_common::qualify_with_package(
                        &normalized_pkg,
                        &compiled_function.symbol,
                    );
                    let pkg_qualified_clean =
                        solix_common::qualify_with_package(&normalized_pkg, clean_symbol);
                    let dot_pkg = normalized_pkg.replace("::", ".");
                    let pkg_dot_full = format!(
                        "{dot_pkg}.{}",
                        pkg_qualified_full
                            .strip_prefix(&format!("{normalized_pkg}::"))
                            .unwrap_or(&compiled_function.symbol)
                    );
                    let pkg_dot_clean = format!(
                        "{dot_pkg}.{}",
                        pkg_qualified_clean
                            .strip_prefix(&format!("{normalized_pkg}::"))
                            .unwrap_or(clean_symbol)
                    );

                    for hash16 in &accepted_hash16_prefixes {
                        let hashed_full = solix_common::mangle_external_symbol(
                            &normalized_pkg,
                            hash16,
                            &pkg_qualified_full,
                        );
                        let hashed_clean = solix_common::mangle_external_symbol(
                            &normalized_pkg,
                            hash16,
                            &pkg_qualified_clean,
                        );
                        if has_param_sig {
                            symbol_to_function_id.insert(hashed_full, global_function_id);
                            symbol_to_function_id
                                .entry(hashed_clean.clone())
                                .or_insert(global_function_id);
                        } else {
                            symbol_to_function_id
                                .entry(hashed_full)
                                .or_insert(global_function_id);
                        }
                        if !is_destructor {
                            symbol_to_function_id
                                .entry(format!("{hashed_clean}/{arity_for_call}"))
                                .or_insert(global_function_id);
                            if arity_for_call == 0 && !has_param_sig {
                                symbol_to_function_id
                                    .entry(format!("{hashed_clean}()"))
                                    .or_insert(global_function_id);
                            }
                        }
                    }

                    symbol_to_function_id
                        .entry(pkg_qualified_full)
                        .or_insert(global_function_id);
                    symbol_to_function_id
                        .entry(pkg_dot_full)
                        .or_insert(global_function_id);

                    if !is_destructor {
                        symbol_to_function_id
                            .entry(format!("{pkg_qualified_clean}/{arity_for_call}"))
                            .or_insert(global_function_id);
                        symbol_to_function_id
                            .entry(format!("{pkg_dot_clean}/{arity_for_call}"))
                            .or_insert(global_function_id);
                        if arity_for_call == 0 && !has_param_sig {
                            symbol_to_function_id
                                .entry(format!("{pkg_qualified_clean}()"))
                                .or_insert(global_function_id);
                            symbol_to_function_id
                                .entry(format!("{pkg_dot_clean}()"))
                                .or_insert(global_function_id);
                        }
                    }
                }

                let simple_symbol = clean_symbol
                    .rsplit(['.', ':'])
                    .next()
                    .unwrap_or(clean_symbol);
                if simple_symbol != clean_symbol
                    && simple_symbol != solix_common::CTOR_SYMBOL
                    && simple_symbol != solix_common::DTOR_SYMBOL
                {
                    symbol_to_function_id
                        .entry(simple_symbol.to_string())
                        .or_insert(global_function_id);
                }

                let mut relocated_function = compiled_function.clone();
                relocated_function.static_base_offset = stat_offset;

                // Rewrite intra-module static instructions to direct global slots at load time
                if binary.static_space_size > 0 {
                    for inst in &mut relocated_function.instructions {
                        if inst.raw_opcode() == OpCode::GetStatic as u8
                            && inst.imm32() < binary.static_space_size
                        {
                            let absolute_slot = stat_offset + inst.imm32();
                            *inst = Instruction::format_b(
                                OpCode::GetStaticDirect,
                                0,
                                inst.dst(),
                                absolute_slot,
                            );
                        } else if inst.raw_opcode() == OpCode::SetStatic as u8
                            && inst.imm32() < binary.static_space_size
                        {
                            let absolute_slot = stat_offset + inst.imm32();
                            *inst = Instruction::format_b(
                                OpCode::SetStaticDirect,
                                0,
                                inst.dst(),
                                absolute_slot,
                            );
                        }
                    }
                }

                // Collect CallInterface sites unconditionally so dense dispatch IDs are assigned
                // consistently across single- and multi-binary loads without hitting the 8-bit
                // opcode limit from raw class vtable offsets.
                for (inst_idx, inst) in relocated_function.instructions.iter().enumerate() {
                    if inst.raw_opcode() == OpCode::CallInterface as u8 {
                        let target = inst.call_target();
                        let old_iface_id = target >> 8;
                        if old_iface_id > 0 {
                            let slot = target & 0xFF;
                            let relocated_iface_vtable_id = u32::from(old_iface_id)
                                .checked_add(vtable_offset)
                                .ok_or_else(|| RuntimeError::BinaryLoadError {
                                    reason: format!(
                                        "Relocated CallInterface interface ID ({old_iface_id} + {vtable_offset}) overflows u32"
                                    ),
                                })?;
                            call_interface_sites.push((
                                global_function_id as usize,
                                inst_idx,
                                relocated_iface_vtable_id,
                                slot,
                            ));
                        }
                    }
                }

                // Relocate intra-binary call targets and object vtable IDs if func_offset > 0 or vtable_offset > 0
                if func_offset > 0 || vtable_offset > 0 {
                    for inst in &mut relocated_function.instructions {
                        if func_offset > 0
                            && (inst.raw_opcode() == OpCode::CallDirect as u8
                                || inst.raw_opcode() == OpCode::CallNativeDirect as u8
                                || inst.raw_opcode() == OpCode::CallVirtualDirect as u8
                                || inst.raw_opcode() == OpCode::TailCallDirect as u8
                                || inst.raw_opcode() == OpCode::PackClosure as u8)
                        {
                            let old_target = inst.call_target();
                            let new_target = u32::from(old_target)
                                .checked_add(func_offset)
                                .and_then(|val| u16::try_from(val).ok())
                                .ok_or_else(|| RuntimeError::BinaryLoadError {
                                    reason: format!(
                                        "Relocated function target ({old_target} + {func_offset}) exceeds u16 limit"
                                    ),
                                })?;
                            if let Ok(op) = inst.opcode(0) {
                                *inst = Instruction::format_call(
                                    op,
                                    inst.call_dst(),
                                    new_target,
                                    inst.arg_base(),
                                    inst.arg_count(),
                                );
                            }
                        }
                        if vtable_offset > 0 {
                            if inst.raw_opcode() == OpCode::AllocObject as u8 {
                                let old_vtable_id = inst.src1();
                                let new_vtable_id = u32::from(old_vtable_id)
                                    .checked_add(vtable_offset)
                                    .and_then(|val| u16::try_from(val).ok())
                                    .ok_or_else(|| RuntimeError::BinaryLoadError {
                                        reason: format!(
                                            "Relocated AllocObject vtable_id ({old_vtable_id} + {vtable_offset}) exceeds u16 limit"
                                        ),
                                    })?;
                                let size = inst.src2();
                                *inst = Instruction::format_a(
                                    OpCode::AllocObject,
                                    inst.flags(),
                                    inst.dst(),
                                    new_vtable_id,
                                    size,
                                );
                            } else if inst.raw_opcode() == OpCode::Instanceof as u8
                                && inst.flags() == 0
                            {
                                let old_target = inst.src2();
                                let new_target = u32::from(old_target)
                                    .checked_add(vtable_offset)
                                    .and_then(|val| u16::try_from(val).ok())
                                    .ok_or_else(|| RuntimeError::BinaryLoadError {
                                        reason: format!(
                                            "Relocated Instanceof target ({old_target} + {vtable_offset}) exceeds u16 limit"
                                        ),
                                    })?;
                                *inst = Instruction::format_a(
                                    OpCode::Instanceof,
                                    inst.flags(),
                                    inst.dst(),
                                    inst.src1(),
                                    new_target,
                                );
                            } else if inst.raw_opcode() == OpCode::CastCheck as u8
                                && inst.flags() == 0
                            {
                                let old_target = inst.src2();
                                let new_target = u32::from(old_target)
                                    .checked_add(vtable_offset)
                                    .and_then(|val| u16::try_from(val).ok())
                                    .ok_or_else(|| RuntimeError::BinaryLoadError {
                                        reason: format!(
                                            "Relocated CastCheck target ({old_target} + {vtable_offset}) exceeds u16 limit"
                                        ),
                                    })?;
                                *inst = Instruction::format_a(
                                    OpCode::CastCheck,
                                    0,
                                    inst.dst(),
                                    inst.src1(),
                                    new_target,
                                );
                            } else if inst.raw_opcode() == OpCode::CallInterface as u8 {
                                // Handled via dense dispatch_iface_id remapping after all binaries load.
                            } else if inst.raw_opcode() == OpCode::TupleInstanceof as u8
                                && (inst.flags() & 0x80) != 0
                            {
                                let old_vtable_id = u32::from(inst.flags() & 0x7F);
                                if old_vtable_id > 0 {
                                    let new_vtable_id = old_vtable_id
                                        .checked_add(vtable_offset)
                                        .filter(|&val| val <= 0x7F)
                                        .ok_or_else(|| RuntimeError::BinaryLoadError {
                                            reason: format!(
                                                "Relocated TupleInstanceof vtable_id ({old_vtable_id} + {vtable_offset}) exceeds 7-bit encoding limit (127)"
                                            ),
                                        })?;
                                    let new_flags = 0x80 | (new_vtable_id as u8);
                                    *inst = Instruction::format_a(
                                        OpCode::TupleInstanceof,
                                        new_flags,
                                        inst.dst(),
                                        inst.src1(),
                                        inst.src2(),
                                    );
                                }
                            } else if inst.raw_opcode() == OpCode::AllocArray as u8
                                && (inst.flags() & 0x80) != 0
                            {
                                let old_vtable_id = if inst.src2() > 0 {
                                    u32::from(inst.src2())
                                } else {
                                    u32::from(inst.flags() & 0x7F)
                                };
                                if old_vtable_id > 0 {
                                    let new_vtable_id = old_vtable_id
                                        .checked_add(vtable_offset)
                                        .and_then(|val| u16::try_from(val).ok())
                                        .ok_or_else(|| RuntimeError::BinaryLoadError {
                                            reason: format!(
                                                "Relocated AllocArray vtable_id ({old_vtable_id} + {vtable_offset}) exceeds u16 limit"
                                            ),
                                        })?;
                                    let new_flags = 0x80 | ((new_vtable_id as u8) & 0x7F);
                                    *inst = Instruction::format_a(
                                        OpCode::AllocArray,
                                        new_flags,
                                        inst.dst(),
                                        inst.src1(),
                                        new_vtable_id,
                                    );
                                }
                            }
                        }
                    }
                }

                // Detect @init functions
                if solix_common::is_init_symbol(&compiled_function.symbol) {
                    binary_init_ids[binary_idx].push(global_function_id);
                }

                all_functions.push(relocated_function);
            }

            // Relocate and merge attribute metadata entries from this binary.
            if !binary.attributes.is_empty() {
                for entry in &binary.attributes.entries {
                    let mut relocated = entry.clone();
                    match relocated.target_kind {
                        solix_common::bytecode::AttributeTargetKind::Class
                        | solix_common::bytecode::AttributeTargetKind::Field
                        | solix_common::bytecode::AttributeTargetKind::Interface => {
                            relocated.target_id = relocated.target_id.saturating_add(vtable_offset);
                        }
                        solix_common::bytecode::AttributeTargetKind::Function
                        | solix_common::bytecode::AttributeTargetKind::Parameter
                        | solix_common::bytecode::AttributeTargetKind::Block => {
                            relocated.target_id = relocated.target_id.saturating_add(func_offset);
                        }
                        solix_common::bytecode::AttributeTargetKind::Enum
                        | solix_common::bytecode::AttributeTargetKind::EnumVariant => {}
                    }
                    runtime_attributes.entries.push(relocated);
                }
                for hook in &binary.attributes.init_hooks {
                    let mut relocated = *hook;
                    relocated.func_id = relocated.func_id.saturating_add(func_offset);
                    runtime_attributes.init_hooks.push(relocated);
                }
                for hook in &binary.attributes.deinit_hooks {
                    let mut relocated = *hook;
                    relocated.func_id = relocated.func_id.saturating_add(func_offset);
                    runtime_attributes.deinit_hooks.push(relocated);
                }
            }

            current_static_offset = current_static_offset
                .checked_add(binary.static_space_size)
                .ok_or_else(|| RuntimeError::BinaryLoadError {
                    reason: "Combined static space size overflows u32".to_string(),
                })?;
            current_function_offset = current_function_offset
                .checked_add(func_count as u32)
                .ok_or_else(|| RuntimeError::BinaryLoadError {
                    reason: "Combined function count overflows u32".to_string(),
                })?;
            current_vtable_offset = current_vtable_offset
                .checked_add(max_vtable_id.max(binary.classes.len() as u32))
                .ok_or_else(|| RuntimeError::BinaryLoadError {
                    reason: "Combined vtable ID space overflows u32".to_string(),
                })?;
            loaded_binaries.push(loaded_unit);
        }

        // Resolve entry point
        let entry_point_function_id = Self::resolve_entry_point(
            &options.entry_point,
            &loaded_binaries,
            &all_functions,
            &symbol_to_function_id,
        );

        let max_relocated_vtable_id = all_classes
            .iter()
            .map(|class_entry| class_entry.vtable_id)
            .max()
            .unwrap_or(0);
        let max_iface_id = all_classes
            .iter()
            .flat_map(|class_entry| class_entry.itable.iter().map(|(iface_id, _)| *iface_id))
            .max()
            .unwrap_or(0)
            .max(max_relocated_vtable_id);

        if max_relocated_vtable_id > 131_072 || max_iface_id > 131_072 {
            return Err(RuntimeError::BinaryLoadError {
                reason: format!(
                    "Relocated class/interface table dimensions ({max_relocated_vtable_id}, {max_iface_id}) exceed runtime limits"
                ),
            });
        }

        // Assign dense CallInterface dispatch IDs (`1..=255`) across all distinct relocated
        // interface vtable IDs referenced in loaded itables or CallInterface instructions.
        let distinct_iface_vtable_ids: std::collections::BTreeSet<u32> = all_classes
            .iter()
            .flat_map(|class_entry| class_entry.itable.iter().map(|(iface_id, _)| *iface_id))
            .chain(
                call_interface_sites
                    .iter()
                    .map(|(_, _, relocated_iface_vtable_id, _)| *relocated_iface_vtable_id),
            )
            .filter(|&iface_vtable_id| iface_vtable_id > 0)
            .collect();

        let distinct_iface_count = distinct_iface_vtable_ids.len();
        if distinct_iface_count > usize::from(u8::MAX) {
            return Err(RuntimeError::BinaryLoadError {
                reason: format!(
                    "Distinct interface count ({distinct_iface_count}) exceeds CallInterface 8-bit opcode encoding limit (255)"
                ),
            });
        }

        let mut iface_dispatch_to_vtable_id = Vec::with_capacity(distinct_iface_count + 1);
        iface_dispatch_to_vtable_id.push(0);
        let mut vtable_to_dispatch_iface = HashMap::with_capacity(distinct_iface_count);
        for (idx, iface_vtable_id) in distinct_iface_vtable_ids.into_iter().enumerate() {
            let dispatch_iface_id = (idx + 1) as u32;
            iface_dispatch_to_vtable_id.push(iface_vtable_id);
            vtable_to_dispatch_iface.insert(iface_vtable_id, dispatch_iface_id);
        }

        for (func_idx, inst_idx, relocated_iface_vtable_id, slot) in call_interface_sites {
            let dispatch_iface_id = vtable_to_dispatch_iface[&relocated_iface_vtable_id];
            let inst = &mut all_functions[func_idx].instructions[inst_idx];
            let new_target = ((dispatch_iface_id as u16) << 8) | slot;
            *inst = Instruction::format_call(
                OpCode::CallInterface,
                inst.call_dst(),
                new_target,
                inst.arg_base(),
                inst.arg_count(),
            );
        }

        let table_len = (max_relocated_vtable_id as usize) + 1;
        let iface_table_len = iface_dispatch_to_vtable_id.len();
        let mut vtable_lookup = vec![None; table_len];
        let mut flat_vtables: Vec<Box<[u32]>> = vec![Box::default(); table_len];
        let mut flat_itables: Vec<Box<[Box<[u32]>]>> = vec![Box::default(); table_len];

        for class_entry in &all_classes {
            let class_idx = class_entry.vtable_id as usize;
            vtable_lookup[class_idx] = Some(class_entry.clone());
            flat_vtables[class_idx] = class_entry.vtable.clone().into_boxed_slice();
            if !class_entry.itable.is_empty() {
                let mut iface_rows = vec![Box::<[u32]>::default(); iface_table_len];
                for (iface_vtable_id, method_slots) in &class_entry.itable {
                    if let Some(&dispatch_iface_id) = vtable_to_dispatch_iface.get(iface_vtable_id)
                    {
                        iface_rows[dispatch_iface_id as usize] =
                            method_slots.clone().into_boxed_slice();
                    }
                }
                flat_itables[class_idx] = iface_rows.into_boxed_slice();
            }
        }
        let class_acyclic = compute_class_acyclicity(&vtable_lookup);

        let mut native_registry = NativeRegistry::with_builtins();
        for (native_name, native_callback) in &options.native_functions {
            native_registry.register(native_name, *native_callback);
        }

        if options.sandboxed && !options.native_libraries.is_empty() {
            return Err(RuntimeError::SecurityViolation {
                action: "loading native shared libraries".to_string(),
            });
        }

        let mut shared_libraries = Vec::new();
        let mut shared_library_owners: Vec<Option<usize>> = Vec::new();
        for library_path in &options.native_libraries {
            let file_name = library_path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            let owner_binary_id = options.native_library_owners.get(library_path).copied();

            // Filter out unlisted transitive support libraries placed in target directories:
            let is_in_target_dir = library_path
                .parent()
                .and_then(|parent| parent.file_name())
                .and_then(|parent_name| parent_name.to_str())
                .is_some_and(|parent_str| parent_str.contains('-'));
            let is_declared = options.binaries.iter().any(|binary_program| {
                binary_program.dynamic_libraries.iter().any(|declared_lib| {
                    solix_common::project::matches_declared_dynamic_library(file_name, declared_lib)
                })
            });
            let is_solix_native =
                solix_common::project::is_solix_native_module_name(file_name) || is_declared;
            if is_in_target_dir && !is_solix_native {
                continue;
            }

            if options.sandboxed {
                return Err(RuntimeError::SecurityViolation {
                    action: format!("loading native shared library '{}'", library_path.display()),
                });
            }

            if options.verify_checksums {
                let expected_checksum = if let Some(owner_id) = owner_binary_id {
                    options.binaries.get(owner_id).and_then(|binary_program| {
                        solix_common::project::resolve_expected_native_checksum(
                            &binary_program.native_library_checksums,
                            file_name,
                            None,
                        )
                        .map(str::to_string)
                    })
                } else {
                    options.binaries.iter().find_map(|binary_program| {
                        solix_common::project::resolve_expected_native_checksum(
                            &binary_program.native_library_checksums,
                            file_name,
                            None,
                        )
                        .map(str::to_string)
                    })
                };

                if options.verify_checksums
                    && let Some(expected) = expected_checksum
                {
                    let actual =
                        solix_common::hash::sha256_file(library_path).map_err(|io_error| {
                            RuntimeError::SharedLibraryError {
                                path: library_path.display().to_string(),
                                reason: io_error.to_string(),
                            }
                        })?;
                    if actual != expected {
                        return Err(RuntimeError::NativeLibraryChecksumMismatch {
                            path: library_path.display().to_string(),
                            expected,
                            actual,
                        });
                    }
                }
            }

            let mut loader = crate::native::ffi::SharedLibraryLoader::new();
            loader.load_library(library_path)?;
            for (symbol, c_abi_shim, unboxed_ptr, unboxed_sig) in loader.registered_natives {
                if let Some(shim_ptr) = c_abi_shim {
                    if let Some(owner_id) = owner_binary_id {
                        native_registry.register_c_for_binary(owner_id, symbol.clone(), shim_ptr);
                    } else {
                        native_registry.register_c(symbol.clone(), shim_ptr);
                    }
                }
                if !unboxed_ptr.is_null()
                    && let Some(sig) = unboxed_sig
                {
                    if let Some(owner_id) = owner_binary_id {
                        native_registry.register_unboxed_c_for_binary(
                            owner_id,
                            symbol,
                            unboxed_ptr,
                            sig,
                        );
                    } else {
                        native_registry.register_unboxed_c(symbol, unboxed_ptr, sig);
                    }
                }
            }
            for (symbol, intrinsic) in loader.registered_intrinsics {
                if let Some(owner_id) = owner_binary_id {
                    native_registry.register_jit_intrinsic_for_binary(owner_id, symbol, intrinsic);
                } else {
                    native_registry.register_jit_intrinsic(symbol, intrinsic);
                }
            }
            for library in loader.loaded_libraries {
                shared_libraries.push(LoadedSharedLibrary(std::sync::Arc::new(library)));
                shared_library_owners.push(owner_binary_id);
            }
        }

        let mut function_meta = Vec::with_capacity(all_functions.len());
        for (global_id, func) in all_functions.iter().enumerate() {
            let binary_id = loaded_binaries
                .iter()
                .position(|binary_unit| {
                    (global_id as u32) >= binary_unit.function_id_offset
                        && (global_id as u32)
                            < binary_unit.function_id_offset + binary_unit.function_count as u32
                })
                .unwrap_or(0);
            let func_id_offset = loaded_binaries
                .get(binary_id)
                .map_or(0, |binary_unit| binary_unit.function_id_offset);

            let mut native_fn =
                native_registry.resolve_symbol_for_binary(binary_id, &func.symbol, false);
            if options.sandboxed
                && native_fn.is_some()
                && is_sandbox_restricted_symbol(&func.symbol)
            {
                return Err(RuntimeError::SecurityViolation {
                    action: format!("binding restricted host native symbol '{}'", func.symbol),
                });
            }

            // If not found in native_registry, probe owning/unowned shared libraries directly
            if native_fn.is_none() && !shared_libraries.is_empty() {
                for (lib_idx, loaded_library) in shared_libraries.iter().enumerate() {
                    let lib_owner = shared_library_owners.get(lib_idx).copied().flatten();
                    if lib_owner.is_some() && lib_owner != Some(binary_id) {
                        continue;
                    }
                    if let Some(c_func) = loaded_library.get_symbol(&func.symbol) {
                        native_fn = Some(NativeCallback::CAbi(c_func));
                        if lib_owner.is_some() {
                            native_registry.register_c_for_binary(binary_id, &func.symbol, c_func);
                        } else {
                            native_registry.register_c(&func.symbol, c_func);
                        }
                        break;
                    }
                }
            }

            let has_references = !func.reference_registers.is_empty();
            let has_debug_symbols = !func.source_map.is_empty();
            let logical_inst_len = func.instructions.len();
            let (trivial_leaf_kind, trivial_leaf_param, trivial_leaf_imm) =
                classify_trivial_leaf(func, has_references, has_debug_symbols, native_fn.is_some());

            function_meta.push(FunctionRuntimeMeta {
                binary_id,
                native_fn,
                func_id_offset,
                static_base_offset: func.static_base_offset,
                num_registers: func.num_registers,
                logical_inst_len,
                trivial_leaf_kind,
                trivial_leaf_param,
                trivial_leaf_imm,
                has_references,
                has_debug_symbols,
                jit_mode: func.jit_mode,
                attr_flags: func.attr_flags,
            });
        }

        // Annotate AllocObject instructions with FLAG_POD if the allocated class is POD
        for func in &mut all_functions {
            for inst in &mut func.instructions {
                if inst.raw_opcode() == OpCode::AllocObject as u8 {
                    let vtable_id = inst.src1() as usize;
                    if let Some(Some(class_item)) = vtable_lookup.get(vtable_id)
                        && class_item.is_pod()
                    {
                        *inst = inst.with_flags(
                            inst.flags() | solix_common::bytecode::instruction::FLAG_POD,
                        );
                    }
                }
            }
        }

        // Tier 1 AOT Bytecode Verifier: verify register windows, branch targets, class tables, and static space
        crate::verifier::verify_program_with_classes_and_iface_map(
            &loaded_binaries,
            &all_functions,
            &all_classes,
            &iface_dispatch_to_vtable_id,
            current_static_offset,
        )?;

        // Append a sentinel `OpCode::Return` to functions whose execution can reach `instructions.len()`
        // so `run_fast_trap::<false, _>` never needs a per-instruction `pc >= inst_len` bounds check.
        // Also tag verified pure-scalar unit-stride backward `ForLoopI32` instructions with bit `0x10`.
        for func in &mut all_functions {
            if needs_sentinel_return(func) {
                func.instructions
                    .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));
            }
            mark_scalar_for_loops(&mut func.instructions);
        }

        let init_function_ids = compute_topological_init_order(
            &options.binaries,
            &binary_init_ids,
            options.verify_checksums,
        );

        let symbol_intrinsics = native_registry.jit_intrinsics.clone();
        let func_intrinsics: Vec<Option<JitIntrinsic>> = all_functions
            .iter()
            .enumerate()
            .map(|(global_id, func)| {
                let binary_id = function_meta
                    .get(global_id)
                    .map_or(0, |meta| meta.binary_id);
                native_registry.resolve_jit_intrinsic_for_binary(binary_id, &func.symbol)
            })
            .collect();

        Ok(Self {
            options,
            shared_libraries,
            native_registry,
            loaded_binaries,
            symbol_to_function_id,
            symbol_to_static_slot,
            symbol_to_vtable_id,
            all_functions,
            function_meta,
            all_classes,
            vtable_lookup,
            flat_vtables,
            flat_itables,
            iface_dispatch_to_vtable_id,
            class_acyclic,
            func_intrinsics,
            symbol_intrinsics,
            total_static_space: current_static_offset,
            entry_point_function_id,
            init_function_ids,
            runtime_attributes,
        })
    }

    /// Returns whether an attribute record matches a query name (exact FQN, suffix `::Name`, or short name).
    #[must_use]
    pub fn attr_record_matches(
        record: &solix_common::bytecode::AttributeRecord,
        attr_name: &str,
    ) -> bool {
        record.attr_symbol == attr_name
            || record.attr_short_name == attr_name
            || record.attr_symbol.ends_with(&format!("::{attr_name}"))
    }

    /// Returns `RUNTIME`-retained attribute records attached directly to `(target_kind, target_id)`.
    #[must_use]
    pub fn runtime_attrs_for_target(
        &self,
        target_kind: solix_common::bytecode::AttributeTargetKind,
        target_id: u32,
        attr_name: &str,
    ) -> Vec<&solix_common::bytecode::AttributeRecord> {
        use solix_common::bytecode::AttributeRetention;
        let mut results = Vec::new();
        for entry in &self.runtime_attributes.entries {
            if entry.target_kind == target_kind
                && entry.target_id == target_id
                && entry.attribute.retention == AttributeRetention::Runtime
                && (attr_name.is_empty() || Self::attr_record_matches(&entry.attribute, attr_name))
            {
                results.push(&entry.attribute);
            }
        }
        results
    }

    /// Returns all `vtable_id`s carrying a `RUNTIME` attribute matching `attr_name`.
    #[must_use]
    pub fn find_classes_with_attr(&self, attr_name: &str) -> Vec<u32> {
        use solix_common::bytecode::AttributeTargetKind;
        let mut ids = Vec::new();
        for cls in &self.all_classes {
            if !self
                .runtime_attrs_for_target(AttributeTargetKind::Class, cls.vtable_id, attr_name)
                .is_empty()
                && !ids.contains(&cls.vtable_id)
            {
                ids.push(cls.vtable_id);
            }
        }
        ids
    }

    /// Returns all `func_id`s carrying a `RUNTIME` attribute matching `attr_name`.
    #[must_use]
    pub fn find_methods_with_attr(&self, attr_name: &str) -> Vec<u32> {
        use solix_common::bytecode::{AttributeRetention, AttributeTargetKind};
        let mut ids = Vec::new();
        for entry in &self.runtime_attributes.entries {
            if entry.target_kind == AttributeTargetKind::Function
                && entry.attribute.retention == AttributeRetention::Runtime
                && Self::attr_record_matches(&entry.attribute, attr_name)
                && !ids.contains(&entry.target_id)
            {
                ids.push(entry.target_id);
            }
        }
        ids
    }

    /// Returns the registered `JitIntrinsic` for `global_func_id` in `O(1)` time.
    #[must_use]
    pub fn lookup_func_intrinsic(&self, global_func_id: u32) -> Option<JitIntrinsic> {
        self.func_intrinsics
            .get(global_func_id as usize)
            .copied()
            .flatten()
    }

    /// Returns the registered `JitIntrinsic` for a symbol name, if any.
    #[must_use]
    pub fn lookup_symbol_intrinsic(&self, symbol_name: &str) -> Option<JitIntrinsic> {
        let base_name = symbol_name.split('(').next().unwrap_or(symbol_name);
        self.symbol_intrinsics
            .get(symbol_name)
            .or_else(|| self.symbol_intrinsics.get(base_name))
            .copied()
    }

    /// Registers a library symbol-to-intrinsic substitution in the data-driven JIT table.
    pub fn register_intrinsic(&mut self, symbol_name: &str, intrinsic: JitIntrinsic) {
        self.symbol_intrinsics
            .insert(symbol_name.to_string(), intrinsic);
        if let Some(&func_id) = self.symbol_to_function_id.get(symbol_name)
            && let Some(slot) = self.func_intrinsics.get_mut(func_id as usize)
        {
            *slot = Some(intrinsic);
        }
    }

    /// Returns a reference to the `CompiledClass` associated with `vtable_id`, if registered.
    #[must_use]
    pub fn get_class_by_vtable_id(&self, vtable_id: u32) -> Option<&CompiledClass> {
        self.vtable_lookup
            .get(vtable_id as usize)
            .and_then(Option::as_ref)
    }

    /// Returns `true` if instances of `vtable_id` cannot form ownership cycles on the reference graph.
    #[inline(always)]
    #[must_use]
    pub fn is_class_acyclic(&self, vtable_id: u32) -> bool {
        self.class_acyclic
            .get(vtable_id as usize)
            .copied()
            .unwrap_or(false)
    }

    /// Resolves a function's global ID for entry point invocation using exact, package-qualified,
    /// and unqualified fallback lookups.
    ///
    /// # Errors
    /// Returns `RuntimeError::EntryPointNotFound` if the symbol cannot be resolved.
    pub fn resolve_entry_function_id(&self, symbol: &str) -> Result<u32, RuntimeError> {
        // 1. Exact match in symbol_to_function_id
        if let Some(&func_id) = self.symbol_to_function_id.get(symbol) {
            return Ok(func_id);
        }

        // Clean symbol without arity/parameters
        let clean_symbol = symbol.split('(').next().unwrap_or(symbol);
        if let Some(&func_id) = self.symbol_to_function_id.get(clean_symbol) {
            return Ok(func_id);
        }

        let primary_pkg = self
            .options
            .binaries
            .first()
            .map(|primary_binary| primary_binary.package_name.as_str())
            .unwrap_or("");

        // 2. If symbol does not contain "::" (e.g. "main"), probe <pkg>::<symbol> and Main::<symbol>
        if !symbol.contains("::") {
            if !primary_pkg.is_empty() {
                let pkg_qualified = format!("{primary_pkg}::{clean_symbol}");
                if let Some(&func_id) = self.symbol_to_function_id.get(&pkg_qualified) {
                    return Ok(func_id);
                }
            }
            let main_class_qualified = format!("Main::{clean_symbol}");
            if let Some(&func_id) = self.symbol_to_function_id.get(&main_class_qualified) {
                return Ok(func_id);
            }
            if !primary_pkg.is_empty() {
                let pkg_main_qualified = format!("{primary_pkg}::Main::{clean_symbol}");
                if let Some(&func_id) = self.symbol_to_function_id.get(&pkg_main_qualified) {
                    return Ok(func_id);
                }
            }
        } else {
            // 3. If symbol is "<pkg>::<fn_name>" (e.g., "sample_workspace::main"), check if primary package is "<pkg>"
            if !primary_pkg.is_empty()
                && (symbol.starts_with(primary_pkg) || clean_symbol.starts_with(primary_pkg))
            {
                let suffix = clean_symbol
                    .strip_prefix(primary_pkg)
                    .unwrap_or(clean_symbol);
                let fn_name = suffix.strip_prefix("::").unwrap_or(suffix);
                if let Some(&func_id) = self.symbol_to_function_id.get(fn_name) {
                    return Ok(func_id);
                }
                let pkg_main_qualified = format!("{primary_pkg}::Main::{fn_name}");
                if let Some(&func_id) = self.symbol_to_function_id.get(&pkg_main_qualified) {
                    return Ok(func_id);
                }
            }
        }

        // Suffix scan fallback
        for (candidate_sym, &func_id) in &self.symbol_to_function_id {
            let candidate_clean = candidate_sym.split('(').next().unwrap_or(candidate_sym);
            if candidate_clean == symbol
                || candidate_clean == clean_symbol
                || candidate_clean.ends_with(&format!("::{clean_symbol}"))
                || clean_symbol.ends_with(&format!("::{candidate_clean}"))
            {
                return Ok(func_id);
            }
        }

        Err(RuntimeError::EntryPointNotFound {
            symbol: symbol.to_string(),
        })
    }

    /// Resolves the global entry point function ID, preferring exact/primary binary symbols.
    fn resolve_entry_point(
        entry_override: &Option<String>,
        loaded_binaries: &[LoadedBinary],
        all_functions: &[CompiledFunction],
        symbol_to_function_id: &HashMap<String, u32>,
    ) -> Option<u32> {
        let matches_entry_symbol = |candidate_sym: &str, entry_sym: &str| -> bool {
            let sym_base = candidate_sym.split('(').next().unwrap_or(candidate_sym);
            sym_base == entry_sym
                || (sym_base.ends_with(entry_sym)
                    && (sym_base.len() == entry_sym.len()
                        || sym_base.as_bytes()[sym_base.len() - entry_sym.len() - 1] == b'.'
                        || sym_base.as_bytes()[sym_base.len() - entry_sym.len() - 1] == b':'))
        };

        // 1. Explicit override in RuntimeOptions
        if let Some(entry_sym) = entry_override {
            // Search primary binary deterministically first
            if let Some(primary) = loaded_binaries.first() {
                let start_idx = primary.function_id_offset as usize;
                let end_idx = start_idx.saturating_add(primary.function_count);
                if let Some(primary_funcs) = all_functions.get(start_idx..end_idx) {
                    for (local_idx, func) in primary_funcs.iter().enumerate() {
                        if func.symbol == *entry_sym
                            || func.symbol.split('(').next().unwrap_or(&func.symbol) == entry_sym
                        {
                            return Some((start_idx + local_idx) as u32);
                        }
                    }
                    for (local_idx, func) in primary_funcs.iter().enumerate() {
                        if matches_entry_symbol(&func.symbol, entry_sym) {
                            return Some((start_idx + local_idx) as u32);
                        }
                    }
                }
            }

            if let Some(id) = symbol_to_function_id.get(entry_sym) {
                return Some(*id);
            }
            for (func_idx, func) in all_functions.iter().enumerate() {
                if matches_entry_symbol(&func.symbol, entry_sym) {
                    return Some(func_idx as u32);
                }
            }
            return None;
        }

        // 2. Primary binary's entry_point_id
        if let Some(primary) = loaded_binaries.first() {
            if let Some(local_id) = primary.entry_point_id
                && (local_id as usize) < primary.function_count
            {
                return Some(primary.function_id_offset + local_id);
            }

            // 3. Primary binary's entry_point_symbol
            if let Some(ref sym) = primary.entry_point_symbol
                && let Some(id) = symbol_to_function_id.get(sym)
            {
                return Some(*id);
            }
        }

        // 4. Fallback lookup for "main" symbol
        symbol_to_function_id.get("main").copied()
    }

    /// Reads and deserializes a `BinaryProgram` from a disk file path.
    fn load_binary_file(path: &Path) -> Result<BinaryProgram, RuntimeError> {
        let bytes = fs::read(path).map_err(|err| RuntimeError::BinaryLoadError {
            reason: format!("failed to read file '{}': {err}", path.display()),
        })?;
        let program =
            BinaryProgram::from_bytes(&bytes).map_err(|err| RuntimeError::BinaryLoadError {
                reason: format!(
                    "failed to deserialize binary from '{}': {err}",
                    path.display()
                ),
            })?;
        program
            .check_compiler_compatibility()
            .map_err(|err| RuntimeError::BinaryLoadError {
                reason: format!(
                    "incompatible compiler version in '{}': {err}",
                    path.display()
                ),
            })?;
        Ok(program)
    }

    /// Retrieves a reference to a function by its global function ID.
    #[must_use]
    pub fn get_function(&self, id: u32) -> Option<&CompiledFunction> {
        self.all_functions.get(id as usize)
    }

    /// Retrieves a reference to a function by its fully qualified symbol.
    #[must_use]
    pub fn get_function_by_symbol(&self, symbol: &str) -> Option<&CompiledFunction> {
        let id = self.symbol_to_function_id.get(symbol)?;
        self.get_function(*id)
    }

    /// Resolves the effective guest `new Thread()` execution mode:
    /// `RuntimeOptions::guest_thread_mode` overrides the loaded `.slxb` binary preference,
    /// falling back to `ThreadMode::Os`.
    #[must_use]
    pub fn resolve_guest_thread_mode(&self) -> crate::options::ThreadMode {
        if let Some(override_mode) = self.options.guest_thread_mode {
            return override_mode;
        }
        if self
            .loaded_binaries
            .iter()
            .any(|binary| binary.thread_mode == crate::options::ThreadMode::Fiber)
        {
            return crate::options::ThreadMode::Fiber;
        }
        crate::options::ThreadMode::Os
    }

    /// Resolves the effective dynamic heap size in bytes:
    /// an explicit `RuntimeOptions::heap_size` override takes precedence; otherwise the largest
    /// non-zero `recommended_heap_size` across all loaded `.slxb` binaries is selected, falling
    /// back to `RuntimeOptions::heap_size` (`DEFAULT_HEAP_SIZE`).
    #[must_use]
    pub fn resolve_heap_size(&self) -> usize {
        if self.options.heap_size_explicit {
            return self.options.heap_size;
        }
        self.loaded_binaries
            .iter()
            .filter_map(|binary| binary.recommended_heap_size)
            .filter_map(|bytes| usize::try_from(bytes).ok())
            .filter(|&bytes| bytes > 0)
            .max()
            .unwrap_or(self.options.heap_size)
    }

    /// Resolves the effective bytecode rate limit (ops per second):
    /// an explicit `RuntimeOptions::rate_limit` override takes precedence; otherwise the smallest
    /// (most restrictive) non-zero `recommended_rate_limit` across all loaded `.slxb` binaries
    /// is selected, falling back to `RuntimeOptions::rate_limit` (`None`).
    #[must_use]
    pub fn resolve_rate_limit(&self) -> Option<u64> {
        if self.options.rate_limit_explicit {
            return self.options.rate_limit;
        }
        self.loaded_binaries
            .iter()
            .filter_map(|binary| binary.recommended_rate_limit)
            .filter(|&ops| ops > 0)
            .min()
            .or(self.options.rate_limit)
    }

    /// Resolves the global static memory slot for an exported static variable symbol.
    #[must_use]
    pub fn resolve_static_slot(&self, symbol: &str) -> Option<u32> {
        if let Some(&slot) = self.symbol_to_static_slot.get(symbol) {
            return Some(slot);
        }
        if solix_common::parse_hashed_symbol_prefix(symbol).is_some() {
            return None;
        }
        let simple = symbol.rsplit(['.', ':']).next().unwrap_or(symbol);
        if let Some(&slot) = self.symbol_to_static_slot.get(simple) {
            return Some(slot);
        }
        self.symbol_to_static_slot
            .iter()
            .filter(|(sym, _)| has_symbol_suffix(sym, symbol) || has_symbol_suffix(sym, simple))
            .min_by(|(lhs, _), (rhs, _)| lhs.cmp(rhs))
            .map(|(_, &slot)| slot)
    }

    fn resolve_inherited_method_symbol(
        &self,
        class_prefix: &str,
        method_name: &str,
        arity_suffix: &str,
        hashed_scope: Option<(&str, &str, &str)>,
    ) -> Option<u32> {
        let target_binary_id = if let Some((req_pkg, req_hash16, _)) = hashed_scope {
            self.loaded_binaries.iter().position(|binary| {
                binary.package_name == req_pkg
                    && binary
                        .accepted_hash16_prefixes
                        .iter()
                        .any(|prefix| prefix == req_hash16)
            })?
        } else {
            return None;
        };
        let binary = self.loaded_binaries.get(target_binary_id)?;
        let start_class = binary.classes.iter().find(|cls| {
            cls.symbol == class_prefix || has_symbol_suffix(&cls.symbol, class_prefix)
        })?;
        let mut current_vtable_id = start_class.base_vtable_id?;
        for _ in 0..32 {
            let base_class = self.get_class_by_vtable_id(current_vtable_id)?;
            // Resolve the base class's own owning binary package & accepted hash prefix
            // so cross-package inheritance looks up the base binary, not the derived one.
            let base_binary = self.loaded_binaries.iter().find(|bin| {
                bin.classes
                    .iter()
                    .any(|cls| cls.vtable_id == current_vtable_id)
            });
            let (target_pkg, target_hash16) = if let Some(bin) = base_binary
                && !bin.package_name.is_empty()
                && let Some(first_hash) = bin.accepted_hash16_prefixes.first()
            {
                (bin.package_name.as_str(), first_hash.as_str())
            } else {
                let (req_pkg, req_hash16, _) = hashed_scope?;
                (req_pkg, req_hash16)
            };
            let mangled_base =
                solix_common::mangle_external_symbol(target_pkg, target_hash16, &base_class.symbol);
            let candidate = format!("{mangled_base}::{method_name}{arity_suffix}");
            if let Some(&found_id) = self.symbol_to_function_id.get(&candidate) {
                return Some(found_id);
            }
            if arity_suffix == "/0" {
                let instance_candidate = format!("{mangled_base}::{method_name}/1");
                if let Some(&found_id) = self.symbol_to_function_id.get(&instance_candidate)
                    && self
                        .all_functions
                        .get(found_id as usize)
                        .is_some_and(|func| !func.symbol.contains('(') && func.param_count == 1)
                    && (base_class.vtable.is_empty() || base_class.vtable.contains(&found_id))
                {
                    return Some(found_id);
                }
            }
            let next_id = base_class.base_vtable_id?;
            if next_id == current_vtable_id {
                break;
            }
            current_vtable_id = next_id;
        }
        None
    }

    fn function_matches_hashed_scope(
        &self,
        func_idx: usize,
        hashed_scope: Option<(&str, &str, &str)>,
    ) -> bool {
        let Some((req_pkg, req_hash16, _)) = hashed_scope else {
            return true;
        };
        let Some(meta) = self.function_meta.get(func_idx) else {
            return false;
        };
        let Some(binary) = self.loaded_binaries.get(meta.binary_id) else {
            return false;
        };
        binary.package_name == req_pkg
            && binary
                .accepted_hash16_prefixes
                .iter()
                .any(|prefix| prefix == req_hash16)
    }

    /// Returns the loaded binary index matching a `<pkg>#<sha256_16>::...` hashed symbol prefix.
    #[must_use]
    pub fn resolve_binary_id_for_hashed_symbol(&self, symbol: &str) -> Option<usize> {
        let (req_pkg, req_hash16, _) = solix_common::parse_hashed_symbol_prefix(symbol)?;
        self.loaded_binaries.iter().position(|binary| {
            binary.package_name == req_pkg
                && binary
                    .accepted_hash16_prefixes
                    .iter()
                    .any(|prefix| prefix == req_hash16)
        })
    }

    /// Resolves a function's global function ID, preferring `caller_binary_id`'s own functions
    /// for unhashed symbols so side-by-side package versions never cross-bind.
    #[must_use]
    pub fn resolve_function_symbol_for_binary(
        &self,
        caller_binary_id: usize,
        symbol: &str,
    ) -> Option<u32> {
        if solix_common::parse_hashed_symbol_prefix(symbol).is_none()
            && let Some(binary) = self.loaded_binaries.get(caller_binary_id)
        {
            let start = binary.function_id_offset as usize;
            let end = start.saturating_add(binary.function_count);
            if let Some(local_funcs) = self.all_functions.get(start..end) {
                let clean_req = symbol.split('(').next().unwrap_or(symbol);
                for (offset, func) in local_funcs.iter().enumerate() {
                    if func.symbol == symbol {
                        return Some((start + offset) as u32);
                    }
                }
                if clean_req == symbol {
                    for (offset, func) in local_funcs.iter().enumerate() {
                        let func_clean = func.symbol.split('(').next().unwrap_or(&func.symbol);
                        if func_clean == clean_req {
                            return Some((start + offset) as u32);
                        }
                    }
                }
            }
        }
        self.resolve_function_symbol(symbol)
    }

    /// Resolves a function's global function ID by its fully qualified or simple symbol name.
    #[must_use]
    pub fn resolve_function_symbol(&self, symbol: &str) -> Option<u32> {
        if let Some(&found_id) = self.symbol_to_function_id.get(symbol) {
            return Some(found_id);
        }

        let hashed_scope = solix_common::parse_hashed_symbol_prefix(symbol);

        // 1. Parameter-signature-aware resolution when `(params)` is present.
        if let Some((base_symbol, sig_part)) = symbol.split_once('(') {
            let full_sig = format!("({sig_part}");
            let normalized_sig = solix_common::strip_hashed_symbol_prefixes(&full_sig);
            let normalized_base =
                solix_common::strip_hashed_symbol_prefixes(base_symbol).replace('.', "::");
            let params_inner = sig_part.strip_suffix(')').unwrap_or(sig_part).trim();
            let param_list = solix_common::split_signature_parameters(params_inner);
            let call_arity = param_list.len();

            if call_arity == 0
                && let Some(&found_id) = self.symbol_to_function_id.get(&format!("{base_symbol}/0"))
            {
                return Some(found_id);
            }
            if call_arity == 0
                && hashed_scope.is_none()
                && let Some(&found_id) = self
                    .symbol_to_function_id
                    .get(&format!("{normalized_base}/0"))
            {
                return Some(found_id);
            }

            // Exact normalized signature match across registered functions (deterministic order).
            for (func_idx, func) in self.all_functions.iter().enumerate() {
                if !self.function_matches_hashed_scope(func_idx, hashed_scope) {
                    continue;
                }
                let func_sym = func.symbol.replace('.', "::");
                let Some((cand_base, cand_sig_rest)) = func_sym.split_once('(') else {
                    if call_arity == 0
                        && (cand_base_matches(&func_sym, &normalized_base)
                            || has_symbol_suffix(&normalized_base, &func_sym))
                    {
                        let is_ctor = solix_common::is_ctor_symbol(&func_sym);
                        let fn_arity = if is_ctor {
                            func.param_count.saturating_sub(1) as usize
                        } else {
                            func.param_count as usize
                        };
                        if fn_arity == 0 {
                            return Some(func_idx as u32);
                        }
                    }
                    continue;
                };
                let cand_sig = format!("({cand_sig_rest}");
                if (cand_sig == full_sig || cand_sig == normalized_sig)
                    && cand_base_matches(cand_base, &normalized_base)
                {
                    return Some(func_idx as u32);
                }
            }

            // Exact stripped/simple-name parameter match (e.g. `solix::core::String` -> `String`)
            // before considering widening conversions so distinct overloads never cross-bind.
            for (func_idx, func) in self.all_functions.iter().enumerate() {
                if !self.function_matches_hashed_scope(func_idx, hashed_scope) {
                    continue;
                }
                let func_sym = func.symbol.replace('.', "::");
                let Some((cand_base, cand_sig_rest)) = func_sym.split_once('(') else {
                    continue;
                };
                if !cand_base_matches(cand_base, &normalized_base) {
                    continue;
                }
                let cand_inner = cand_sig_rest
                    .strip_suffix(')')
                    .unwrap_or(cand_sig_rest)
                    .trim();
                let cand_params = solix_common::split_signature_parameters(cand_inner);
                if cand_params.len() == param_list.len()
                    && param_list
                        .iter()
                        .zip(cand_params.iter())
                        .all(|(arg_ty, param_ty)| {
                            let arg_clean = solix_common::strip_hashed_symbol_prefixes(arg_ty)
                                .replace('.', "::");
                            let param_clean = solix_common::strip_hashed_symbol_prefixes(param_ty)
                                .replace('.', "::");
                            let arg_simple = simple_type_name(&arg_clean);
                            let param_simple = simple_type_name(&param_clean);
                            arg_clean.trim() == param_clean.trim()
                                || arg_simple == param_simple
                                || (param_simple == "args" && arg_clean.trim().starts_with('('))
                        })
                {
                    return Some(func_idx as u32);
                }
            }

            // Numeric-widening / compatible signature match for matching arity.
            for (func_idx, func) in self.all_functions.iter().enumerate() {
                if !self.function_matches_hashed_scope(func_idx, hashed_scope) {
                    continue;
                }
                let func_sym = func.symbol.replace('.', "::");
                let Some((cand_base, cand_sig_rest)) = func_sym.split_once('(') else {
                    continue;
                };
                if !cand_base_matches(cand_base, &normalized_base) {
                    continue;
                }
                let cand_inner = cand_sig_rest
                    .strip_suffix(')')
                    .unwrap_or(cand_sig_rest)
                    .trim();
                let cand_params = solix_common::split_signature_parameters(cand_inner);
                if cand_params.len() == param_list.len()
                    && param_list
                        .iter()
                        .zip(cand_params.iter())
                        .all(|(arg_ty, param_ty)| {
                            Self::is_signature_type_compatible(arg_ty, param_ty)
                        })
                {
                    return Some(func_idx as u32);
                }
            }

            // Fallback to arity match (strictly scoped when hashed).
            if let Some(&found_id) = self
                .symbol_to_function_id
                .get(&format!("{base_symbol}/{call_arity}"))
            {
                return Some(found_id);
            }
            if hashed_scope.is_none()
                && let Some(&found_id) = self
                    .symbol_to_function_id
                    .get(&format!("{normalized_base}/{call_arity}"))
            {
                return Some(found_id);
            }
            // Fallback to arity-aware base match for symbols stored without `(params)` (e.g. `@op_+`)
            // or generic template methods whose parameter signature uses uninstantiated type params.
            for (func_idx, func) in self.all_functions.iter().enumerate() {
                if !self.function_matches_hashed_scope(func_idx, hashed_scope) {
                    continue;
                }
                let func_sym = func.symbol.replace('.', "::");
                let cand_base = func_sym.split('(').next().unwrap_or(&func_sym);
                let is_ctor = solix_common::is_ctor_symbol(cand_base);
                let is_op = cand_base.contains("::@op_");
                let fn_arity = if is_ctor || is_op {
                    func.param_count.saturating_sub(1) as usize
                } else {
                    func.param_count as usize
                };
                let arity_matches = fn_arity == call_arity
                    || (call_arity == 0 && !func_sym.contains('(') && func.param_count <= 1);
                if arity_matches && cand_base_matches(cand_base, &normalized_base) {
                    return Some(func_idx as u32);
                }
            }
            if hashed_scope.is_some() {
                if let Some((class_prefix, method_name)) = normalized_base.rsplit_once("::")
                    && method_name != solix_common::CTOR_SYMBOL
                    && method_name != solix_common::DTOR_SYMBOL
                    && let Some(resolved_inherited) = self.resolve_inherited_method_symbol(
                        class_prefix,
                        method_name,
                        &format!("/{call_arity}"),
                        hashed_scope,
                    )
                {
                    return Some(resolved_inherited);
                }
                return None;
            }
        }

        // 2. Arity-aware resolution when `/arity` is present.
        if let Some((base_symbol, arity_str)) = symbol.rsplit_once('/')
            && let Ok(call_arity) = arity_str.parse::<usize>()
        {
            let normalized_base =
                solix_common::strip_hashed_symbol_prefixes(base_symbol).replace('.', "::");
            for (func_idx, func) in self.all_functions.iter().enumerate() {
                if !self.function_matches_hashed_scope(func_idx, hashed_scope) {
                    continue;
                }
                let func_sym = func.symbol.replace('.', "::");
                let cand_base = func_sym.split('(').next().unwrap_or(&func_sym);
                let is_ctor = solix_common::is_ctor_symbol(cand_base);
                let is_op = cand_base.contains("::@op_");
                let fn_arity = if is_ctor || is_op {
                    func.param_count.saturating_sub(1) as usize
                } else {
                    func.param_count as usize
                };
                let arity_matches = fn_arity == call_arity
                    || (call_arity == 0 && !func_sym.contains('(') && func.param_count <= 1);
                if arity_matches && cand_base_matches(cand_base, &normalized_base) {
                    return Some(func_idx as u32);
                }
            }
            if let Some(&found_id) = self.symbol_to_function_id.get(base_symbol) {
                return Some(found_id);
            }
            if hashed_scope.is_some() {
                if let Some((class_prefix, method_name)) = normalized_base.rsplit_once("::")
                    && method_name != solix_common::CTOR_SYMBOL
                    && method_name != solix_common::DTOR_SYMBOL
                    && let Some(resolved_inherited) = self.resolve_inherited_method_symbol(
                        class_prefix,
                        method_name,
                        &format!("/{call_arity}"),
                        hashed_scope,
                    )
                {
                    return Some(resolved_inherited);
                }
                return None;
            }
            let simple_base = base_symbol.rsplit(['.', ':']).next().unwrap_or(base_symbol);
            if simple_base != solix_common::CTOR_SYMBOL
                && simple_base != solix_common::DTOR_SYMBOL
                && let Some(&found_id) = self.symbol_to_function_id.get(simple_base)
            {
                return Some(found_id);
            }
        }

        if hashed_scope.is_some() {
            return None;
        }

        let clean_symbol = symbol.split(['(', '/']).next().unwrap_or(symbol);
        if let Some(&found_id) = self.symbol_to_function_id.get(clean_symbol) {
            return Some(found_id);
        }
        let simple_clean = clean_symbol
            .rsplit(['.', ':'])
            .next()
            .unwrap_or(clean_symbol);
        if simple_clean != solix_common::CTOR_SYMBOL
            && simple_clean != solix_common::DTOR_SYMBOL
            && let Some(&found_id) = self.symbol_to_function_id.get(simple_clean)
        {
            return Some(found_id);
        }
        self.symbol_to_function_id
            .iter()
            .filter(|(candidate_symbol, _)| {
                let candidate_clean = candidate_symbol
                    .split(['(', '/'])
                    .next()
                    .unwrap_or(candidate_symbol);
                if has_symbol_suffix(candidate_clean, clean_symbol) {
                    return true;
                }
                if clean_symbol.ends_with(&format!("::{}", solix_common::CTOR_SYMBOL)) {
                    let class_prefix = clean_symbol
                        .strip_suffix(&format!("::{}", solix_common::CTOR_SYMBOL))
                        .unwrap_or("");
                    let constructor_alias = format!("{class_prefix}::{class_prefix}");
                    if has_symbol_suffix(candidate_clean, &constructor_alias) {
                        return true;
                    }
                }
                if let Some((class_prefix, method_name)) = clean_symbol.rsplit_once("::")
                    && method_name == class_prefix
                {
                    let constructor_alias =
                        format!("{class_prefix}::{}", solix_common::CTOR_SYMBOL);
                    if has_symbol_suffix(candidate_clean, &constructor_alias) {
                        return true;
                    }
                }
                false
            })
            .min_by(|(lhs, _), (rhs, _)| lhs.cmp(rhs))
            .map(|(_, &found_id)| found_id)
    }

    fn is_signature_type_compatible(arg_ty: &str, param_ty: &str) -> bool {
        let stripped_arg = solix_common::strip_hashed_symbol_prefixes(arg_ty);
        let stripped_param = solix_common::strip_hashed_symbol_prefixes(param_ty);
        if let (Some((arg_ret, arg_rest)), Some((param_ret, param_rest))) = (
            stripped_arg.trim().split_once("(*)("),
            stripped_param.trim().split_once("(*)("),
        ) && let (Some(arg_inner), Some(param_inner)) =
            (arg_rest.strip_suffix(')'), param_rest.strip_suffix(')'))
        {
            let arg_params = solix_common::split_signature_parameters(arg_inner.trim());
            let param_params = solix_common::split_signature_parameters(param_inner.trim());
            return arg_params.len() == param_params.len()
                && Self::is_signature_type_compatible(arg_ret, param_ret)
                && arg_params
                    .iter()
                    .zip(param_params.iter())
                    .all(|(arg_item, param_item)| {
                        Self::is_signature_type_compatible(arg_item, param_item)
                    });
        }
        let arg_simple = stripped_arg
            .rsplit(['.', ':'])
            .next()
            .unwrap_or(&stripped_arg)
            .trim();
        let param_simple = stripped_param
            .rsplit(['.', ':'])
            .next()
            .unwrap_or(&stripped_param)
            .trim();
        if stripped_arg.trim() == stripped_param.trim() || arg_simple == param_simple {
            return true;
        }
        matches!(
            (arg_simple, param_simple),
            (
                "int32" | "i32",
                "int64" | "i64" | "float32" | "f32" | "float64" | "f64"
            ) | ("int64" | "i64", "float64" | "f64")
                | ("float32" | "f32", "float64" | "f64")
                | ("float64" | "f64", "float32" | "f32")
        )
    }

    /// Resolves class virtual table ID and instance size, preferring `caller_binary_id`'s own
    /// classes for unhashed symbols and refusing cross-binary fallback for hashed symbols.
    #[must_use]
    pub fn resolve_vtable_info_for_binary(
        &self,
        caller_binary_id: usize,
        symbol: &str,
    ) -> Option<(u32, usize)> {
        if solix_common::parse_hashed_symbol_prefix(symbol).is_some() {
            return self.resolve_vtable_info(symbol);
        }
        if let Some(binary) = self.loaded_binaries.get(caller_binary_id) {
            if let Some(cls) = binary.classes.iter().find(|cls| cls.symbol == symbol) {
                return Some((cls.vtable_id, cls.instance_size));
            }
            let simple = symbol.rsplit(['.', ':']).next().unwrap_or(symbol);
            if let Some(cls) = binary.classes.iter().find(|cls| {
                has_symbol_suffix(&cls.symbol, symbol) || has_symbol_suffix(&cls.symbol, simple)
            }) {
                return Some((cls.vtable_id, cls.instance_size));
            }
        }
        self.resolve_vtable_info(symbol)
    }

    /// Resolves class virtual table ID and instance size in bytes by class symbol name.
    #[must_use]
    pub fn resolve_vtable_info(&self, symbol: &str) -> Option<(u32, usize)> {
        if let Some(&info) = self.symbol_to_vtable_id.get(symbol) {
            return Some(info);
        }
        if solix_common::parse_hashed_symbol_prefix(symbol).is_some() {
            return None;
        }
        let simple = symbol.rsplit(['.', ':']).next().unwrap_or(symbol);
        if let Some(&info) = self.symbol_to_vtable_id.get(simple) {
            return Some(info);
        }
        self.symbol_to_vtable_id
            .iter()
            .filter(|(sym, _)| has_symbol_suffix(sym, symbol) || has_symbol_suffix(sym, simple))
            .min_by(|(lhs, _), (rhs, _)| lhs.cmp(rhs))
            .map(|(_, &info)| info)
    }

    /// Modifies a compiled instruction in-place for instruction quickening.
    pub fn patch_instruction(&mut self, func_id: u32, pc: usize, new_inst: Instruction) {
        if let Some(func) = self.all_functions.get_mut(func_id as usize)
            && let Some(inst) = func.instructions.get_mut(pc)
        {
            *inst = new_inst;
        }
    }

    /// Returns the constant pool associated with a given binary index.
    #[must_use]
    pub fn get_constant_pool(&self, binary_id: usize) -> Option<&ConstantPool> {
        self.loaded_binaries
            .get(binary_id)
            .map(|binary| &binary.constant_pool)
    }
}

fn binary_satisfies_dependency_req(
    candidate: &BinaryProgram,
    requirement: &solix_common::solver::DependencyRequirement,
    verify_checksums: bool,
) -> bool {
    let cand_pkg = candidate.package_name.trim().replace('.', "::");
    let req_pkg = requirement.name.trim().replace('.', "::");
    if cand_pkg.is_empty() || cand_pkg != req_pkg {
        return false;
    }
    if verify_checksums && !requirement.sha256.is_empty() {
        return candidate.compute_sha256() == requirement.sha256;
    }
    solix_common::solver::PackageVersion::parse(&candidate.package_version)
        .is_ok_and(|ver| ver.is_compatible_with(&requirement.version))
}

fn visit_init_binary_post_order(
    binary_idx: usize,
    binaries: &[BinaryProgram],
    binary_init_ids: &[Vec<u32>],
    verify_checksums: bool,
    visiting: &mut [bool],
    visited: &mut [bool],
    ordered_inits: &mut Vec<u32>,
) {
    if visited[binary_idx] || visiting[binary_idx] {
        return;
    }
    visiting[binary_idx] = true;
    for dep_req in &binaries[binary_idx].export_manifest.dependencies {
        if let Some((dep_idx, _)) = binaries.iter().enumerate().find(|&(cand_idx, cand_bin)| {
            cand_idx != binary_idx
                && binary_satisfies_dependency_req(cand_bin, dep_req, verify_checksums)
        }) {
            visit_init_binary_post_order(
                dep_idx,
                binaries,
                binary_init_ids,
                verify_checksums,
                visiting,
                visited,
                ordered_inits,
            );
        }
    }
    visiting[binary_idx] = false;
    visited[binary_idx] = true;
    ordered_inits.extend_from_slice(&binary_init_ids[binary_idx]);
}

fn compute_topological_init_order(
    binaries: &[BinaryProgram],
    binary_init_ids: &[Vec<u32>],
    verify_checksums: bool,
) -> Vec<u32> {
    let mut visiting = vec![false; binaries.len()];
    let mut visited = vec![false; binaries.len()];
    let mut ordered_inits = Vec::new();
    for binary_idx in 0..binaries.len() {
        visit_init_binary_post_order(
            binary_idx,
            binaries,
            binary_init_ids,
            verify_checksums,
            &mut visiting,
            &mut visited,
            &mut ordered_inits,
        );
    }
    ordered_inits
}

fn has_symbol_suffix(candidate: &str, suffix: &str) -> bool {
    if candidate == suffix {
        return true;
    }
    if let Some(prefix) = candidate.strip_suffix(suffix) {
        return prefix.ends_with("::") || prefix.ends_with('.');
    }
    false
}

/// Returns `true` when `symbol` accesses host filesystem, process, network, environment, or FFI I/O
/// that is prohibited under `RuntimeOptions::sandboxed`.
#[must_use]
pub fn is_sandbox_restricted_symbol(symbol: &str) -> bool {
    let lower = symbol.to_ascii_lowercase();
    let trimmed = lower.split('(').next().unwrap_or(&lower);
    let simple = trimmed.rsplit(['.', ':']).next().unwrap_or(trimmed);
    const RESTRICTED_PREFIXES: &[&str] = &[
        "std::fs",
        "std.fs",
        "std::process",
        "std.process",
        "std::net",
        "std.net",
        "std::env",
        "std.env",
        "std::ffi",
        "std.ffi",
        "fs_",
        "file_",
        "dir_",
        "process_",
        "exec_",
        "shell_",
        "net_",
        "socket_",
        "http_",
        "env_",
        "ffi_",
        "native_",
    ];
    if RESTRICTED_PREFIXES
        .iter()
        .any(|prefix| trimmed.starts_with(prefix) || simple.starts_with(prefix))
    {
        return true;
    }
    matches!(
        simple,
        "read_file"
            | "write_file"
            | "append_file"
            | "delete_file"
            | "remove_file"
            | "read_dir"
            | "create_dir"
            | "system"
            | "exec"
            | "spawn"
            | "getenv"
            | "setenv"
    )
}

fn simple_type_name(type_text: &str) -> String {
    let trimmed = type_text.trim();
    if let Some((head, rest)) = trimmed.split_once('<')
        && let Some(inner) = rest.strip_suffix('>')
    {
        let simple_head = head.trim().rsplit(['.', ':']).next().unwrap_or(head).trim();
        let simple_args = solix_common::split_signature_parameters(inner)
            .into_iter()
            .map(simple_type_name)
            .collect::<Vec<_>>()
            .join(",");
        return format!("{simple_head}<{simple_args}>");
    }
    trimmed
        .rsplit(['.', ':'])
        .next()
        .unwrap_or(trimmed)
        .trim()
        .to_string()
}

fn cand_base_matches(cand_base: &str, normalized_base: &str) -> bool {
    if cand_base == normalized_base
        || normalized_base.ends_with(&format!("::{cand_base}"))
        || cand_base.ends_with(&format!("::{normalized_base}"))
    {
        return true;
    }
    let cand_erased = cand_base.split('<').next().unwrap_or(cand_base);
    let norm_erased = normalized_base.split('<').next().unwrap_or(normalized_base);
    (cand_erased != cand_base || norm_erased != normalized_base)
        && (cand_erased == norm_erased
            || norm_erased.ends_with(&format!("::{cand_erased}"))
            || cand_erased.ends_with(&format!("::{norm_erased}")))
}

fn verify_and_resolve_runtime_dependencies(
    options: &mut RuntimeOptions,
) -> Result<(), RuntimeError> {
    let mut work_queue: std::collections::VecDeque<(
        solix_common::solver::DependencyRequirement,
        String,
    )> = std::collections::VecDeque::new();
    let mut loaded_by_hash: std::collections::HashMap<
        (String, String),
        (solix_common::solver::PackageVersion, usize),
    > = std::collections::HashMap::new();
    let mut loaded_by_name: std::collections::HashMap<
        String,
        Vec<(solix_common::solver::PackageVersion, String, usize)>,
    > = std::collections::HashMap::new();

    for (binary_index, binary) in options.binaries.iter().enumerate() {
        let normalized_pkg = binary.package_name.trim().replace('.', "::");
        if !normalized_pkg.is_empty() {
            let parsed_ver = solix_common::solver::PackageVersion::parse(&binary.package_version)
                .unwrap_or_else(|_| solix_common::solver::PackageVersion::new(0, 1, 0));
            let actual_sha256 = binary.compute_sha256();
            if !actual_sha256.is_empty() {
                loaded_by_hash.insert(
                    (normalized_pkg.clone(), actual_sha256.clone()),
                    (parsed_ver, binary_index),
                );
            }
            loaded_by_name.entry(normalized_pkg).or_default().push((
                parsed_ver,
                actual_sha256,
                binary_index,
            ));
        }
        let requester_name = if !binary.package_name.is_empty() {
            binary.package_name.clone()
        } else {
            "root binary".to_string()
        };
        for requirement in &binary.export_manifest.dependencies {
            work_queue.push_back((requirement.clone(), requester_name.clone()));
        }
    }

    while let Some((requirement, requester_name)) = work_queue.pop_front() {
        let req_pkg = requirement.name.trim().replace('.', "::");

        if !requirement.sha256.is_empty() {
            if let Some((existing_version, _)) =
                loaded_by_hash.get(&(req_pkg.clone(), requirement.sha256.clone()))
            {
                if !existing_version.is_compatible_with(&requirement.version) {
                    return Err(RuntimeError::DependencyError {
                        reason: format!(
                            "Incompatible dependency '{}': package '{requester_name}' requires '{}', but loaded version is '{}'",
                            requirement.name, requirement.version, existing_version
                        ),
                    });
                }
                continue;
            }
            if !options.verify_checksums
                && let Some(entries) = loaded_by_name.get(&req_pkg)
                && entries
                    .iter()
                    .any(|(ver, _, _)| ver.is_compatible_with(&requirement.version))
            {
                continue;
            }
        } else if let Some(entries) = loaded_by_name.get(&req_pkg) {
            if entries
                .iter()
                .any(|(ver, _, _)| ver.is_compatible_with(&requirement.version))
            {
                continue;
            }
            if let Some((incompatible_ver, _, _)) = entries.first() {
                return Err(RuntimeError::DependencyError {
                    reason: format!(
                        "Incompatible dependency '{}': package '{requester_name}' requires '{}', but loaded version is '{}'",
                        requirement.name, requirement.version, incompatible_ver
                    ),
                });
            }
        }

        if let Some(solver) = &options.solver {
            let lookup_name = if let Some(ref target_profile) = requirement.profile {
                format!("{}-{target_profile}", requirement.name)
            } else {
                requirement.name.clone()
            };
            match solver.resolve_by_sha256(&lookup_name, requirement.version, &requirement.sha256) {
                Ok(solved_package) => {
                    if !solved_package
                        .version
                        .is_compatible_with(&requirement.version)
                    {
                        return Err(RuntimeError::DependencyError {
                            reason: format!(
                                "Incompatible dependency '{}': solver returned version '{}' which does not satisfy required '{}' (requested by '{requester_name}')",
                                requirement.name, solved_package.version, requirement.version
                            ),
                        });
                    }

                    let actual_sha256 = solved_package.program.compute_sha256();
                    if options.verify_checksums
                        && !requirement.sha256.is_empty()
                        && requirement.sha256 != actual_sha256
                    {
                        return Err(RuntimeError::DependencyError {
                            reason: format!(
                                "Dependency checksum mismatch for '{}@{}': expected {}, found {}",
                                requirement.name,
                                requirement.version,
                                requirement.sha256,
                                actual_sha256
                            ),
                        });
                    }

                    let new_index = options.binaries.len();
                    if !actual_sha256.is_empty() {
                        loaded_by_hash.insert(
                            (req_pkg.clone(), actual_sha256.clone()),
                            (solved_package.version, new_index),
                        );
                    }
                    loaded_by_name.entry(req_pkg).or_default().push((
                        solved_package.version,
                        actual_sha256,
                        new_index,
                    ));

                    let mut secondary_programs = solved_package.secondary_programs;
                    let native_libraries = solved_package.native_libraries;

                    for transitive in &solved_package.program.export_manifest.dependencies {
                        work_queue.push_back((transitive.clone(), requirement.name.clone()));
                    }

                    options.binaries.push(solved_package.program);
                    for secondary_program in secondary_programs.drain(..) {
                        let sec_index = options.binaries.len();
                        let sec_pkg = secondary_program.package_name.trim().replace('.', "::");
                        if !sec_pkg.is_empty() {
                            let sec_ver = solix_common::solver::PackageVersion::parse(
                                &secondary_program.package_version,
                            )
                            .unwrap_or_else(|_| solix_common::solver::PackageVersion::new(0, 1, 0));
                            let sec_sha = secondary_program.compute_sha256();
                            if !sec_sha.is_empty() {
                                loaded_by_hash.insert(
                                    (sec_pkg.clone(), sec_sha.clone()),
                                    (sec_ver, sec_index),
                                );
                            }
                            loaded_by_name
                                .entry(sec_pkg)
                                .or_default()
                                .push((sec_ver, sec_sha, sec_index));
                        }
                        let sec_requester = if !secondary_program.package_name.is_empty() {
                            secondary_program.package_name.clone()
                        } else {
                            requirement.name.clone()
                        };
                        for transitive in &secondary_program.export_manifest.dependencies {
                            work_queue.push_back((transitive.clone(), sec_requester.clone()));
                        }
                        options.binaries.push(secondary_program);
                    }
                    for native_library_path in native_libraries {
                        let lib_file_name = native_library_path
                            .file_name()
                            .and_then(|name| name.to_str())
                            .unwrap_or("");
                        let owner_binary_id = (new_index..options.binaries.len())
                            .find(|&candidate_idx| {
                                options.binaries.get(candidate_idx).is_some_and(|bin| {
                                    solix_common::project::resolve_expected_native_checksum(
                                        &bin.native_library_checksums,
                                        lib_file_name,
                                        None,
                                    )
                                    .is_some()
                                })
                            })
                            .unwrap_or(new_index);
                        options
                            .native_library_owners
                            .entry(native_library_path.clone())
                            .or_insert(owner_binary_id);
                        if !options.native_libraries.contains(&native_library_path) {
                            options.native_libraries.push(native_library_path);
                        }
                    }
                }
                Err(solver_error) => {
                    return Err(RuntimeError::DependencyError {
                        reason: format!(
                            "Missing required dependency '{}@{}' (requested by '{requester_name}'): {solver_error}",
                            requirement.name, requirement.version
                        ),
                    });
                }
            }
        } else {
            if !requirement.sha256.is_empty()
                && options.verify_checksums
                && let Some(entries) = loaded_by_name.get(&req_pkg)
            {
                if let Some((_, actual_sha256, _)) = entries
                    .iter()
                    .find(|(ver, _, _)| ver.is_compatible_with(&requirement.version))
                {
                    return Err(RuntimeError::DependencyError {
                        reason: format!(
                            "Dependency checksum mismatch for '{}@{}': expected {}, found {}",
                            requirement.name,
                            requirement.version,
                            requirement.sha256,
                            actual_sha256
                        ),
                    });
                } else if let Some((incompatible_ver, _, _)) = entries.first() {
                    return Err(RuntimeError::DependencyError {
                        reason: format!(
                            "Incompatible dependency '{}': package '{requester_name}' requires '{}', but loaded version is '{}'",
                            requirement.name, requirement.version, incompatible_ver
                        ),
                    });
                }
            }
            return Err(RuntimeError::DependencyError {
                reason: format!(
                    "Missing required dependency '{}@{}' (requested by '{requester_name}') and no module solver configured",
                    requirement.name, requirement.version
                ),
            });
        }
    }

    Ok(())
}

/// Computes static acyclicity per `vtable_id`.
///
/// A class is guaranteed acyclic if it has no strong reference fields or every strong reference
/// field strictly targets `String` (tag `13`) or statically acyclic concrete classes without
/// untyped/unknown edges.
fn compute_class_acyclicity(vtable_lookup: &[Option<CompiledClass>]) -> Vec<bool> {
    let class_count = vtable_lookup.len();
    let mut subtypes: Vec<Vec<usize>> = vec![Vec::new(); class_count];
    for (class_idx, class_opt) in vtable_lookup.iter().enumerate() {
        if let Some(class_entry) = class_opt
            && let Some(base_id) = class_entry.base_vtable_id
            && (base_id as usize) < class_count
        {
            subtypes[base_id as usize].push(class_idx);
        }
    }

    let mut edges: Vec<Option<Vec<usize>>> = vec![None; class_count];
    for (class_idx, class_opt) in vtable_lookup.iter().enumerate() {
        let Some(class_entry) = class_opt else {
            continue;
        };
        if class_entry.reference_field_offsets.is_empty() {
            edges[class_idx] = Some(Vec::new());
            continue;
        }
        let mut targets: Vec<usize> = Vec::new();
        let mut all_known = true;
        for &offset in &class_entry.reference_field_offsets {
            match class_entry.get_field_type(offset) {
                Some(13) => {}
                Some(tag_val) if (tag_val & 0x80) != 0 => {
                    let target_vid = (tag_val & 0x7F) as usize;
                    if target_vid < class_count && vtable_lookup[target_vid].is_some() {
                        let mut queue = vec![target_vid];
                        while let Some(subclass_id) = queue.pop() {
                            if !targets.contains(&subclass_id) {
                                targets.push(subclass_id);
                                queue.extend_from_slice(&subtypes[subclass_id]);
                            }
                        }
                    } else {
                        all_known = false;
                        break;
                    }
                }
                _ => {
                    all_known = false;
                    break;
                }
            }
        }
        if all_known {
            edges[class_idx] = Some(targets);
        }
    }

    fn check_acyclic(
        node_idx: usize,
        edges: &[Option<Vec<usize>>],
        memo: &mut [Option<bool>],
        visiting: &mut [bool],
    ) -> bool {
        if let Some(cached) = memo[node_idx] {
            return cached;
        }
        if visiting[node_idx] {
            return false;
        }
        let Some(ref target_list) = edges[node_idx] else {
            memo[node_idx] = Some(false);
            return false;
        };
        visiting[node_idx] = true;
        let mut is_clean = true;
        for &next_idx in target_list {
            if !check_acyclic(next_idx, edges, memo, visiting) {
                is_clean = false;
                break;
            }
        }
        visiting[node_idx] = false;
        memo[node_idx] = Some(is_clean);
        is_clean
    }

    let mut memo: Vec<Option<bool>> = vec![None; class_count];
    let mut visiting = vec![false; class_count];
    let mut acyclic = vec![false; class_count];
    for class_idx in 0..class_count {
        if vtable_lookup[class_idx].is_some() {
            acyclic[class_idx] = check_acyclic(class_idx, &edges, &mut memo, &mut visiting);
        }
    }
    acyclic
}

/// Tags unit-stride backward `ForLoopI32` instructions (`flags & 0xA0 == 0`) with bit `0x10`
/// when their loop body contains strictly non-call, non-heap scalar opcodes and forward-only
/// internal branches within `[loop_start_pc..=loop_end_pc]`.
fn mark_scalar_for_loops(instructions: &mut [Instruction]) {
    for loop_end_pc in 0..instructions.len() {
        let inst = instructions[loop_end_pc];
        if inst.raw_opcode() != OpCode::ForLoopI32 as u8 {
            continue;
        }
        let flags = inst.flags();
        if (flags & 0xB0) != 0 {
            continue;
        }
        let offset = inst.src2() as i16 as i32;
        let signed_start = (loop_end_pc as i32) + offset;
        if offset >= 0 || signed_start < 0 {
            continue;
        }
        let start_pc = signed_start as usize;
        if start_pc >= loop_end_pc || (loop_end_pc - start_pc) > 24 {
            continue;
        }
        let idx_reg = inst.dst();
        let bound_reg = inst.src1();
        if idx_reg == bound_reg {
            continue;
        }

        let mut all_scalar = true;
        for (check_pc, &body_inst) in instructions
            .iter()
            .enumerate()
            .take(loop_end_pc)
            .skip(start_pc)
        {
            let raw = body_inst.raw_opcode();
            let is_pure_alu = raw == OpCode::Mov as u8
                || raw == OpCode::LoadI32 as u8
                || raw == OpCode::AddI32 as u8
                || raw == OpCode::SubI32 as u8
                || raw == OpCode::MulI32 as u8
                || raw == OpCode::Band as u8
                || raw == OpCode::Bor as u8
                || raw == OpCode::Bxor as u8
                || raw == OpCode::Bnot as u8
                || raw == OpCode::Shl as u8
                || raw == OpCode::Shr as u8
                || raw == OpCode::NegI32 as u8
                || raw == OpCode::AddI32Imm as u8
                || raw == OpCode::SubI32Imm as u8
                || raw == OpCode::MulI32Imm as u8
                || raw == OpCode::ModI32Imm as u8
                || raw == OpCode::AddBandI32 as u8
                || raw == OpCode::AddF64 as u8
                || raw == OpCode::SubF64 as u8
                || raw == OpCode::MulF64 as u8
                || raw == OpCode::DivF64 as u8
                || raw == OpCode::ModF64 as u8
                || raw == OpCode::NegF64 as u8
                || raw == OpCode::MulAddF64 as u8;
            if is_pure_alu {
                let dst = body_inst.dst();
                if dst == idx_reg || dst == bound_reg {
                    all_scalar = false;
                    break;
                }
                continue;
            }
            let target_opt = if raw == OpCode::Jump as u8 {
                Some((check_pc as i32) + body_inst.jump_offset())
            } else if raw == OpCode::JumpIfI32Imm as u8
                || (raw >= OpCode::JumpIfLtI32 as u8 && raw <= OpCode::JumpIfNeqI32 as u8)
            {
                Some((check_pc as i32) + (body_inst.src2() as i16 as i32))
            } else {
                None
            };
            let Some(target) = target_opt else {
                all_scalar = false;
                break;
            };
            if target <= (check_pc as i32) || (target as usize) > loop_end_pc {
                all_scalar = false;
                break;
            }
        }

        if all_scalar {
            instructions[loop_end_pc] = inst.with_flags(flags | 0x10);
        }
    }
}

/// Classifies 1- and 2-instruction pure leaf functions eligible for inline frame-free evaluation.
fn classify_trivial_leaf(
    func: &CompiledFunction,
    has_references: bool,
    has_debug_symbols: bool,
    is_native: bool,
) -> (u8, u8, i16) {
    if is_native || has_references || has_debug_symbols || !func.exception_handlers.is_empty() {
        return (0, 0, 0);
    }
    if func.instructions.len() == 1 {
        let ret = func.instructions[0];
        if ret.raw_opcode() == OpCode::ReturnValue as u8 {
            let param = ret.dst();
            if param < func.param_count && param <= u8::MAX as u16 {
                return (1, param as u8, 0);
            }
        }
    } else if func.instructions.len() == 2 {
        let alu = func.instructions[0];
        let ret = func.instructions[1];
        if ret.raw_opcode() == OpCode::ReturnValue as u8 && alu.dst() == ret.dst() {
            let param = alu.src1();
            if param < func.param_count && param <= u8::MAX as u16 {
                let kind = match alu.raw_opcode() {
                    raw if raw == OpCode::AddI32Imm as u8 => 2,
                    raw if raw == OpCode::SubI32Imm as u8 => 3,
                    raw if raw == OpCode::MulI32Imm as u8 => 4,
                    _ => 0,
                };
                if kind != 0 {
                    return (kind, param as u8, alu.src2() as i16);
                }
            }
        }
    }
    (0, 0, 0)
}

/// Returns `true` if `func` can fall through past `func.instructions.len()` or jump to `len`.
fn needs_sentinel_return(func: &CompiledFunction) -> bool {
    let inst_count = func.instructions.len();
    let Some(&last_inst) = func.instructions.last() else {
        return true;
    };
    let last_raw = last_inst.raw_opcode();
    let terminated_at_end = last_raw == OpCode::Return as u8
        || last_raw == OpCode::ReturnValue as u8
        || last_raw == OpCode::Exit as u8
        || last_raw == OpCode::Throw as u8
        || last_raw == OpCode::Jump as u8
        || last_raw == OpCode::Switch as u8;
    if !terminated_at_end {
        return true;
    }

    for (pc_idx, &inst) in func.instructions.iter().enumerate() {
        let raw = inst.raw_opcode();
        let target_opt = if raw == OpCode::Jump as u8
            || raw == OpCode::JumpIfTrue as u8
            || raw == OpCode::JumpIfFalse as u8
            || raw == OpCode::Switch as u8
        {
            Some((pc_idx as i32) + inst.jump_offset())
        } else if (OpCode::JumpIfLtI32 as u8..=OpCode::JumpIfNeqI32 as u8).contains(&raw)
            || raw == OpCode::ForLoopI32 as u8
            || raw == OpCode::JumpIfI32Imm as u8
            || raw == OpCode::GetArrayJumpIfFalse as u8
            || raw == OpCode::GetArrayJumpIfTrue as u8
            || raw == OpCode::JumpIfLtF64 as u8
            || raw == OpCode::JumpIfLteF64 as u8
            || raw == OpCode::JumpIfLtI64 as u8
            || raw == OpCode::JumpIfLteI64 as u8
        {
            Some((pc_idx as i32) + (inst.src2() as i16 as i32))
        } else {
            None
        };
        if target_opt == Some(inst_count as i32) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod merge_policy_tests {
    use super::*;

    #[test]
    fn multi_package_merges_max_heap_size_and_fiber_thread_mode() {
        let mut bin_small_os = BinaryProgram::new();
        bin_small_os.package_name = "pkg_a".to_string();
        bin_small_os.set_recommended_heap_size(Some(64 * 1024 * 1024));
        bin_small_os.set_thread_mode(solix_common::ThreadMode::Os);

        let mut bin_large_fiber = BinaryProgram::new();
        bin_large_fiber.package_name = "pkg_b".to_string();
        bin_large_fiber.set_recommended_heap_size(Some(256 * 1024 * 1024));
        bin_large_fiber.set_thread_mode(solix_common::ThreadMode::Fiber);

        let ctx = RuntimeContext::new(
            RuntimeOptions::new()
                .with_binary(bin_small_os.clone())
                .with_binary(bin_large_fiber.clone()),
        )
        .expect("build context");
        assert_eq!(ctx.resolve_heap_size(), 256 * 1024 * 1024);
        assert_eq!(
            ctx.resolve_guest_thread_mode(),
            crate::options::ThreadMode::Fiber
        );

        let ctx_override = RuntimeContext::new(
            RuntimeOptions::new()
                .with_binary(bin_small_os)
                .with_binary(bin_large_fiber)
                .with_heap_size(16 * 1024 * 1024)
                .with_guest_thread_mode(crate::options::ThreadMode::Os),
        )
        .expect("build overridden context");
        assert_eq!(ctx_override.resolve_heap_size(), 16 * 1024 * 1024);
        assert_eq!(
            ctx_override.resolve_guest_thread_mode(),
            crate::options::ThreadMode::Os
        );
    }

    #[test]
    fn multi_package_merges_min_rate_limit_and_explicit_override() {
        let mut bin_fast = BinaryProgram::new();
        bin_fast.package_name = "pkg_fast".to_string();
        bin_fast.set_recommended_rate_limit(Some(500_000));

        let mut bin_slow = BinaryProgram::new();
        bin_slow.package_name = "pkg_slow".to_string();
        bin_slow.set_recommended_rate_limit(Some(25_000));

        let mut bin_none = BinaryProgram::new();
        bin_none.package_name = "pkg_none".to_string();
        bin_none.set_recommended_rate_limit(None);

        let ctx = RuntimeContext::new(
            RuntimeOptions::new()
                .with_binary(bin_fast.clone())
                .with_binary(bin_slow.clone())
                .with_binary(bin_none.clone()),
        )
        .expect("build context");
        assert_eq!(ctx.resolve_rate_limit(), Some(25_000));

        let ctx_override = RuntimeContext::new(
            RuntimeOptions::new()
                .with_binary(bin_fast)
                .with_binary(bin_slow)
                .with_binary(bin_none)
                .with_rate_limit(100_000),
        )
        .expect("build overridden context");
        assert_eq!(ctx_override.resolve_rate_limit(), Some(100_000));

        let ctx_default = RuntimeContext::new(RuntimeOptions::new()).expect("build default ctx");
        assert_eq!(ctx_default.resolve_rate_limit(), None);
    }
}
