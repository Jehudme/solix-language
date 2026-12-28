//! Whole-program call-graph reachability analysis and dead-code elimination (DCE).
//!
//! Milestone 023 Pillar 3: Dual-Mode Linking (`--link dynamic` vs `--link static`).
//! In static mode, reachable functions, classes, static slots, and constant pool entries
//! from dependency binaries are relocated and merged directly into the output binary container,
//! converting `CallExtern` / `AllocObjectExtern` into direct equivalents and pruning
//! all unreachable functions.

#![forbid(unsafe_code)]

use solix_common::bytecode::instruction::FLAG_POD;
use solix_common::bytecode::{
    BinaryProgram, CompiledClass, CompiledFunction, ConstantPoolValue, Instruction, OpCode,
};
use solix_common::types::Type;
use std::collections::{HashMap, HashSet, VecDeque};

fn relocate_constant(
    program: &mut BinaryProgram,
    source_program: &BinaryProgram,
    source_index: u16,
) -> u16 {
    match source_program
        .constant_pool
        .values
        .get(source_index as usize)
    {
        Some(ConstantPoolValue::String(string_value)) => program
            .constant_pool
            .add_string(string_value.as_str())
            .unwrap_or(source_index),
        Some(ConstantPoolValue::Int64(integer_value)) => program
            .constant_pool
            .add_i64(*integer_value)
            .unwrap_or(source_index),
        Some(ConstantPoolValue::Float64(float_bits)) => program
            .constant_pool
            .add_f64(f64::from_bits(*float_bits))
            .unwrap_or(source_index),
        None => source_index,
    }
}

fn relocate_constant_string(
    program: &mut BinaryProgram,
    source_program: &BinaryProgram,
    source_index: u16,
) -> u16 {
    match source_program
        .constant_pool
        .values
        .get(source_index as usize)
    {
        Some(ConstantPoolValue::String(string_value)) => program
            .constant_pool
            .add_string(string_value.as_str())
            .unwrap_or(source_index),
        _ => source_index,
    }
}

fn normalize_symbol(symbol: &str) -> String {
    solix_common::strip_hashed_symbol_prefixes(symbol).replace('.', "::")
}

fn split_call_symbol_arity(symbol: &str) -> (&str, Option<u16>) {
    if let Some((base_part, arity_part)) = symbol.rsplit_once('/')
        && let Ok(parsed_arity) = arity_part.parse::<u16>()
    {
        return (base_part, Some(parsed_arity));
    }
    (symbol, None)
}

fn bare_normalized_symbol(symbol: &str) -> String {
    let normalized = normalize_symbol(symbol);
    let without_sig = normalized.split('(').next().unwrap_or(&normalized);
    let (without_arity, _) = split_call_symbol_arity(without_sig);
    without_arity.to_string()
}

fn class_symbol_matches(candidate_symbol: &str, target_symbol: &str) -> bool {
    let normalized_candidate = normalize_symbol(candidate_symbol);
    let normalized_target = normalize_symbol(target_symbol);
    if normalized_candidate == normalized_target {
        return true;
    }
    let suffix_candidate = format!("::{normalized_candidate}");
    let suffix_target = format!("::{normalized_target}");
    normalized_candidate.ends_with(&suffix_target) || normalized_target.ends_with(&suffix_candidate)
}

fn is_initializer_or_entry_root(symbol: &str) -> bool {
    solix_common::is_init_symbol(symbol)
        || symbol.contains("<init")
        || symbol.contains("<module_init>")
        || symbol == "main"
        || symbol.ends_with("::main")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResolvedFunctionTarget {
    Local(usize),
    Dependency(usize, usize),
}

struct StaticLinker<'program> {
    program: &'program mut BinaryProgram,
    dependency_programs: &'program [BinaryProgram],
    local_function_count: usize,
    reachable_indices: HashSet<usize>,
    work_queue: VecDeque<usize>,
    imported_functions: HashMap<(usize, usize), usize>,
    imported_classes: HashMap<(usize, u32), u32>,
    imported_class_sha256: HashMap<u32, String>,
    dep_sha256_by_idx: Vec<String>,
    visited_type_symbols: HashSet<String>,
    dep_static_bases: HashMap<usize, u32>,
    dep_source_bases: HashMap<usize, u16>,
    next_vtable_id: u32,
    call_extern_rewrites: HashMap<(usize, usize), usize>,
    alloc_extern_rewrites: HashMap<(usize, usize), u32>,
    extern_array_elem_symbols: HashMap<(usize, usize), String>,
    alloc_array_extern_rewrites: HashMap<(usize, usize), u32>,
    call_interface_ifaces: HashMap<(usize, usize), u32>,
    tuple_instanceof_vts: HashMap<(usize, usize), u32>,
}

impl<'program> StaticLinker<'program> {
    fn new(
        program: &'program mut BinaryProgram,
        dependency_programs: &'program [BinaryProgram],
    ) -> Self {
        let local_function_count = program.functions.len();
        let max_vtable_id = program
            .classes
            .iter()
            .map(|class_item| class_item.vtable_id)
            .max()
            .unwrap_or(0);
        let max_iface_id = program
            .classes
            .iter()
            .flat_map(|class_item| class_item.itable.iter().map(|(iface_id, _)| *iface_id))
            .max()
            .unwrap_or(0);
        let next_vtable_id = max_vtable_id.max(max_iface_id).saturating_add(1);
        let dep_sha256_by_idx = dependency_programs
            .iter()
            .map(BinaryProgram::compute_sha256)
            .collect();

        Self {
            program,
            dependency_programs,
            local_function_count,
            reachable_indices: HashSet::new(),
            work_queue: VecDeque::new(),
            imported_functions: HashMap::new(),
            imported_classes: HashMap::new(),
            imported_class_sha256: HashMap::new(),
            dep_sha256_by_idx,
            visited_type_symbols: HashSet::new(),
            dep_static_bases: HashMap::new(),
            dep_source_bases: HashMap::new(),
            next_vtable_id,
            call_extern_rewrites: HashMap::new(),
            alloc_extern_rewrites: HashMap::new(),
            extern_array_elem_symbols: HashMap::new(),
            alloc_array_extern_rewrites: HashMap::new(),
            call_interface_ifaces: HashMap::new(),
            tuple_instanceof_vts: HashMap::new(),
        }
    }

    fn has_executable_entry(&self) -> bool {
        if self.program.target_kind() == solix_common::TargetKind::Library {
            return false;
        }
        if self.program.entry_point_id.is_some() {
            return true;
        }
        if let Some(entry_symbol) = &self.program.entry_point_symbol
            && self
                .program
                .functions
                .iter()
                .take(self.local_function_count)
                .any(|function| function.symbol == *entry_symbol)
        {
            return true;
        }
        self.program
            .functions
            .iter()
            .take(self.local_function_count)
            .any(|function| function.symbol == "main" || function.symbol.ends_with("::main"))
    }

    fn seed_roots(&mut self) {
        if !self.has_executable_entry() {
            // Library builds have no executable entrypoint: keep all local functions and classes
            // reachable while still importing any statically linked dependency targets they use.
            for func_index in 0..self.local_function_count {
                self.enqueue_function_index(func_index);
            }
            return;
        }

        if let Some(entry_id) = self.program.entry_point_id
            && (entry_id as usize) < self.local_function_count
        {
            self.enqueue_function_index(entry_id as usize);
        } else if let Some(entry_symbol) = self.program.entry_point_symbol.clone() {
            for func_index in 0..self.local_function_count {
                if self.program.functions[func_index].symbol == entry_symbol {
                    self.enqueue_function_index(func_index);
                }
            }
        }

        for func_index in 0..self.local_function_count {
            if is_initializer_or_entry_root(&self.program.functions[func_index].symbol) {
                self.enqueue_function_index(func_index);
            }
        }
    }

    fn enqueue_function_index(&mut self, func_index: usize) {
        if func_index < self.program.functions.len() && self.reachable_indices.insert(func_index) {
            self.work_queue.push_back(func_index);
        }
    }

    fn ensure_dep_source_offset(&mut self, dep_idx: usize) -> u16 {
        if let Some(&base_offset) = self.dep_source_bases.get(&dep_idx) {
            return base_offset;
        }
        let base_offset = self.program.source_files.len() as u16;
        if let Some(dep_program) = self.dependency_programs.get(dep_idx) {
            self.program
                .source_files
                .extend(dep_program.source_files.iter().cloned());
        }
        self.dep_source_bases.insert(dep_idx, base_offset);
        base_offset
    }

    fn ensure_dep_static_space(&mut self, dep_idx: usize) -> u32 {
        if let Some(&base_slot) = self.dep_static_bases.get(&dep_idx) {
            return base_slot;
        }
        let base_slot = self.program.static_space_size;
        let dep_program = &self.dependency_programs[dep_idx];
        self.program.static_space_size += dep_program.static_space_size;
        let dep_sha256 = self
            .dep_sha256_by_idx
            .get(dep_idx)
            .map(String::as_str)
            .unwrap_or("");
        let dep_pkg_normalized = dep_program.package_name.trim().replace('.', "::");
        let dep_hash16 = if dep_sha256.is_empty() {
            ""
        } else {
            solix_common::sha256_prefix_16(dep_sha256)
        };

        for (symbol, local_slot) in &dep_program.static_symbols_map {
            let relocated_slot = base_slot + *local_slot;
            if !self
                .program
                .static_symbols_map
                .iter()
                .any(|(existing_sym, _)| existing_sym == symbol)
            {
                self.program
                    .static_symbols_map
                    .push((symbol.clone(), relocated_slot));
            }
            if !dep_pkg_normalized.is_empty() && !dep_hash16.is_empty() {
                let mangled_global =
                    solix_common::mangle_external_symbol(&dep_pkg_normalized, dep_hash16, symbol);
                self.program
                    .static_symbols_map
                    .push((mangled_global, relocated_slot));
            }
        }
        self.dep_static_bases.insert(dep_idx, base_slot);

        // Import dependency initializer functions so relocated static globals are initialized.
        for (dep_func_idx, dep_func) in dep_program.functions.iter().enumerate() {
            if solix_common::is_init_symbol(&dep_func.symbol)
                || dep_func.symbol.contains("<module_init>")
                || dep_func.symbol.contains("<init>")
            {
                let _ = self.import_dep_function(dep_idx, dep_func_idx);
            }
        }

        let static_types: Vec<Type> = dep_program
            .export_manifest
            .exported_statics
            .iter()
            .map(|exported_static| exported_static.var_type.clone())
            .collect();
        for static_type in static_types {
            self.import_dep_classes_for_type(&static_type, Some(dep_idx));
        }

        base_slot
    }

    fn import_dep_class_by_name(&mut self, class_symbol: &str, preferred_dep: Option<usize>) {
        let hashed_dep = self.find_hash_matched_dep(class_symbol).ok().flatten();
        let effective_preferred_dep = hashed_dep.or(preferred_dep);
        let normalized = normalize_symbol(class_symbol);
        let base_symbol = normalized.split('<').next().unwrap_or(&normalized).trim();
        let visited_key = if hashed_dep.is_some() {
            class_symbol.trim().to_string()
        } else if let Some(dep_idx) = effective_preferred_dep {
            format!("dep#{dep_idx}::{normalized}")
        } else {
            normalized.clone()
        };
        if base_symbol.is_empty() || !self.visited_type_symbols.insert(visited_key) {
            return;
        }

        if let Some(dep_idx) = effective_preferred_dep
            && let Some(dep_program) = self.dependency_programs.get(dep_idx)
            && let Some(dep_vt) = dep_program
                .classes
                .iter()
                .find(|candidate| {
                    normalize_symbol(&candidate.symbol) == normalized
                        || normalize_symbol(&candidate.symbol) == base_symbol
                        || class_symbol_matches(&candidate.symbol, base_symbol)
                })
                .map(|candidate| candidate.vtable_id)
            && let Some(new_vt) = self.import_dep_class(dep_idx, dep_vt)
        {
            self.enqueue_class_methods(new_vt);
            return;
        }

        if effective_preferred_dep.is_none()
            && let Some(existing_vt) = self
                .program
                .classes
                .iter()
                .find(|candidate| {
                    normalize_symbol(&candidate.symbol) == normalized
                        || normalize_symbol(&candidate.symbol) == base_symbol
                        || class_symbol_matches(&candidate.symbol, base_symbol)
                })
                .map(|candidate| candidate.vtable_id)
        {
            self.enqueue_class_methods(existing_vt);
            return;
        }

        if let Some((dep_idx, dep_vt)) = self.find_dep_class(class_symbol)
            && let Some(new_vt) = self.import_dep_class(dep_idx, dep_vt)
        {
            self.enqueue_class_methods(new_vt);
        }
    }

    fn import_dep_classes_for_type(&mut self, solix_type: &Type, preferred_dep: Option<usize>) {
        match solix_type {
            Type::Class {
                symbol_name,
                type_arguments,
            }
            | Type::Interface {
                symbol_name,
                type_arguments,
            } => {
                for type_arg in type_arguments {
                    self.import_dep_classes_for_type(type_arg, preferred_dep);
                }
                self.import_dep_class_by_name(symbol_name, preferred_dep);
            }
            Type::Array { element_type, .. } => {
                self.import_dep_classes_for_type(element_type, preferred_dep);
            }
            Type::Tuple(elements) => {
                for element_type in elements {
                    self.import_dep_classes_for_type(element_type, preferred_dep);
                }
            }
            Type::FunctionPointer {
                return_type,
                parameter_types,
            } => {
                self.import_dep_classes_for_type(return_type, preferred_dep);
                for param_type in parameter_types {
                    self.import_dep_classes_for_type(param_type, preferred_dep);
                }
            }
            Type::Alias { target_type, .. } => {
                self.import_dep_classes_for_type(target_type, preferred_dep);
            }
            Type::Unresolved(symbol_name) => {
                self.import_dep_class_by_name(symbol_name, preferred_dep);
            }
            Type::Primitive(_)
            | Type::Enum { .. }
            | Type::GenericParameter { .. }
            | Type::Null
            | Type::Error => {}
        }
    }

    fn import_dep_classes_for_symbol_signature(&mut self, symbol: &str) {
        let target_bare = bare_normalized_symbol(symbol);
        if target_bare.is_empty() {
            return;
        }
        let target_suffix = format!("::{target_bare}");
        let mut matched: Vec<(usize, Type, Vec<Type>)> = Vec::new();
        let candidate_deps: Vec<(usize, &BinaryProgram)> =
            if let Ok(Some(exact_dep_idx)) = self.find_hash_matched_dep(symbol) {
                vec![(exact_dep_idx, &self.dependency_programs[exact_dep_idx])]
            } else {
                self.dependency_programs.iter().enumerate().collect()
            };

        for (dep_idx, dep_program) in candidate_deps {
            for exported_func in &dep_program.export_manifest.exported_functions {
                let fn_bare = bare_normalized_symbol(&exported_func.symbol);
                let fn_simple = bare_normalized_symbol(&exported_func.simple_name);
                if fn_bare == target_bare
                    || fn_simple == target_bare
                    || fn_bare.ends_with(&target_suffix)
                    || target_bare.ends_with(&format!("::{fn_bare}"))
                {
                    let param_types = exported_func
                        .parameters
                        .iter()
                        .map(|param| param.param_type.clone())
                        .collect();
                    matched.push((dep_idx, exported_func.return_type.clone(), param_types));
                }
            }
            for exported_class in &dep_program.export_manifest.exported_classes {
                for exported_method in &exported_class.methods {
                    let method_bare = bare_normalized_symbol(&exported_method.symbol);
                    let method_simple = bare_normalized_symbol(&exported_method.simple_name);
                    if method_bare == target_bare
                        || method_simple == target_bare
                        || method_bare.ends_with(&target_suffix)
                        || target_bare.ends_with(&format!("::{method_bare}"))
                    {
                        let param_types = exported_method
                            .parameters
                            .iter()
                            .map(|param| param.param_type.clone())
                            .collect();
                        matched.push((dep_idx, exported_method.return_type.clone(), param_types));
                    }
                }
            }
        }

        for (dep_idx, return_type, param_types) in matched {
            self.import_dep_classes_for_type(&return_type, Some(dep_idx));
            for param_type in param_types {
                self.import_dep_classes_for_type(&param_type, Some(dep_idx));
            }
        }
    }

    fn reserve_dep_vtable_id(&mut self, dep_idx: usize, dep_vtable_id: u32) -> u32 {
        if dep_vtable_id == 0 {
            return 0;
        }
        if let Some(&mapped_id) = self.imported_classes.get(&(dep_idx, dep_vtable_id)) {
            return mapped_id;
        }
        if let Some(imported_id) = self.import_dep_class(dep_idx, dep_vtable_id) {
            return imported_id;
        }
        let allocated_id = self.next_vtable_id;
        self.next_vtable_id = self.next_vtable_id.saturating_add(1);
        self.imported_classes
            .insert((dep_idx, dep_vtable_id), allocated_id);
        allocated_id
    }

    fn import_dep_class(&mut self, dep_idx: usize, dep_vtable_id: u32) -> Option<u32> {
        if dep_vtable_id == 0 {
            return None;
        }
        if let Some(&existing_id) = self.imported_classes.get(&(dep_idx, dep_vtable_id)) {
            return Some(existing_id);
        }

        let dep_program = self.dependency_programs.get(dep_idx)?;
        let dep_class = dep_program
            .classes
            .iter()
            .find(|candidate| candidate.vtable_id == dep_vtable_id)?;

        // Reuse already-imported class only if it originated from a binary with the identical SHA-256 digest
        // so multiple cohabiting versions/builds with the same class symbol stay isolated with distinct VTables.
        let dep_sha256 = self
            .dep_sha256_by_idx
            .get(dep_idx)
            .map(String::as_str)
            .unwrap_or("");
        let normalized_dep_sym = normalize_symbol(&dep_class.symbol);
        let is_canonical_core = normalized_dep_sym.starts_with("solix::core::");
        if let Some(existing_pos) = self.program.classes.iter().position(|candidate| {
            if normalize_symbol(&candidate.symbol) != normalized_dep_sym {
                return false;
            }
            if is_canonical_core
                && candidate.instance_size == dep_class.instance_size
                && candidate.field_types == dep_class.field_types
            {
                return true;
            }
            self.imported_class_sha256
                .get(&candidate.vtable_id)
                .is_some_and(|existing_sha| !existing_sha.is_empty() && existing_sha == dep_sha256)
        }) {
            let existing_id = self.program.classes[existing_pos].vtable_id;
            self.imported_classes
                .insert((dep_idx, dep_vtable_id), existing_id);

            // When a canonical `solix::core::*` class was emitted locally from `<builtin::prelude>`
            // without compiled method bodies (`u32::MAX` slots), backfill its vtable/itable/dtor
            // slots from the dependency's compiled implementation.
            if is_canonical_core {
                let dep_vtable = dep_class.vtable.clone();
                let dep_itable = dep_class.itable.clone();
                let dep_dtor = dep_class.destructor_id;
                let existing_vtable_len = self.program.classes[existing_pos].vtable.len();
                for (slot_idx, &dep_func_id) in dep_vtable.iter().enumerate() {
                    if dep_func_id == u32::MAX {
                        continue;
                    }
                    let slot_empty = self.program.classes[existing_pos]
                        .vtable
                        .get(slot_idx)
                        .is_none_or(|&existing_fn| existing_fn == u32::MAX);
                    if slot_empty
                        && let Some(relocated_id) =
                            self.import_dep_function(dep_idx, dep_func_id as usize)
                    {
                        if slot_idx < existing_vtable_len {
                            self.program.classes[existing_pos].vtable[slot_idx] =
                                relocated_id as u32;
                        } else {
                            while self.program.classes[existing_pos].vtable.len() < slot_idx {
                                self.program.classes[existing_pos].vtable.push(u32::MAX);
                            }
                            self.program.classes[existing_pos]
                                .vtable
                                .push(relocated_id as u32);
                        }
                    }
                }
                if self.program.classes[existing_pos].destructor_id.is_none()
                    && let Some(dtor_func_id) = dep_dtor
                    && dtor_func_id != u32::MAX
                    && let Some(relocated_dtor) =
                        self.import_dep_function(dep_idx, dtor_func_id as usize)
                {
                    self.program.classes[existing_pos].destructor_id = Some(relocated_dtor as u32);
                }
                for (dep_iface_id, dep_methods) in dep_itable {
                    if dep_iface_id == 0 {
                        continue;
                    }
                    let mapped_iface_id = self.reserve_dep_vtable_id(dep_idx, dep_iface_id);
                    let mut relocated_methods = Vec::with_capacity(dep_methods.len());
                    for method_func_id in dep_methods {
                        if method_func_id == u32::MAX {
                            relocated_methods.push(u32::MAX);
                        } else if let Some(relocated_id) =
                            self.import_dep_function(dep_idx, method_func_id as usize)
                        {
                            relocated_methods.push(relocated_id as u32);
                        } else {
                            relocated_methods.push(u32::MAX);
                        }
                    }
                    if let Some((_, existing_methods)) = self.program.classes[existing_pos]
                        .itable
                        .iter_mut()
                        .find(|(iface_id, _)| *iface_id == mapped_iface_id)
                    {
                        for (slot_idx, &new_fn) in relocated_methods.iter().enumerate() {
                            if new_fn == u32::MAX {
                                continue;
                            }
                            if slot_idx < existing_methods.len() {
                                if existing_methods[slot_idx] == u32::MAX {
                                    existing_methods[slot_idx] = new_fn;
                                }
                            } else {
                                existing_methods.push(new_fn);
                            }
                        }
                    } else {
                        self.program.classes[existing_pos]
                            .itable
                            .push((mapped_iface_id, relocated_methods));
                    }
                }
            }
            return Some(existing_id);
        }

        let new_vtable_id = self.next_vtable_id;
        self.next_vtable_id = self.next_vtable_id.saturating_add(1);
        self.imported_classes
            .insert((dep_idx, dep_vtable_id), new_vtable_id);
        self.imported_class_sha256
            .insert(new_vtable_id, dep_sha256.to_string());

        let mut cloned_class: CompiledClass = dep_class.clone();
        cloned_class.vtable_id = new_vtable_id;

        if let Some(base_id) = dep_class.base_vtable_id {
            cloned_class.base_vtable_id = Some(self.reserve_dep_vtable_id(dep_idx, base_id));
        }

        for slot_func_id in &mut cloned_class.vtable {
            if let Some(relocated_id) = self.import_dep_function(dep_idx, *slot_func_id as usize) {
                *slot_func_id = relocated_id as u32;
            }
        }

        for (iface_id, iface_methods) in &mut cloned_class.itable {
            if *iface_id > 0 {
                *iface_id = self.reserve_dep_vtable_id(dep_idx, *iface_id);
            }
            for method_func_id in iface_methods {
                if let Some(relocated_id) =
                    self.import_dep_function(dep_idx, *method_func_id as usize)
                {
                    *method_func_id = relocated_id as u32;
                }
            }
        }

        if let Some(dtor_func_id) = dep_class.destructor_id {
            cloned_class.destructor_id = self
                .import_dep_function(dep_idx, dtor_func_id as usize)
                .map(|relocated_id| relocated_id as u32);
        }

        let dep_class_symbol = dep_class.symbol.clone();
        let dep_field_type_names: Vec<String> = dep_class
            .field_names
            .iter()
            .filter_map(|(_, _, type_name)| {
                let trimmed = type_name.trim();
                if matches!(
                    trimmed,
                    "" | "object"
                        | "unknown"
                        | "void"
                        | "bool"
                        | "char"
                        | "string"
                        | "int8"
                        | "uint8"
                        | "int16"
                        | "uint16"
                        | "int32"
                        | "uint32"
                        | "int64"
                        | "uint64"
                        | "f32"
                        | "float32"
                        | "f64"
                        | "float64"
                ) {
                    None
                } else {
                    Some(trimmed.to_string())
                }
            })
            .collect();
        let manifest_meta = dep_program
            .export_manifest
            .exported_classes
            .iter()
            .find(|exported_cls| {
                normalize_symbol(&exported_cls.symbol) == normalize_symbol(&dep_class_symbol)
                    || class_symbol_matches(&exported_cls.symbol, &dep_class_symbol)
            })
            .map(|exported_cls| {
                let field_types: Vec<Type> = exported_cls
                    .fields
                    .iter()
                    .map(|field| field.field_type.clone())
                    .collect();
                (
                    exported_cls.base_class.clone(),
                    exported_cls.interfaces.clone(),
                    field_types,
                )
            });

        self.program.classes.push(cloned_class);

        // Preserve dep Class/Field attribute metadata entries relocated to `new_vtable_id`.
        if !dep_program.attributes.entries.is_empty() {
            for entry in &dep_program.attributes.entries {
                if matches!(
                    entry.target_kind,
                    solix_common::bytecode::AttributeTargetKind::Class
                        | solix_common::bytecode::AttributeTargetKind::Field
                ) && entry.target_id == dep_vtable_id
                {
                    let mut relocated = entry.clone();
                    relocated.target_id = new_vtable_id;
                    if !self.program.attributes.entries.contains(&relocated) {
                        self.program.attributes.entries.push(relocated);
                    }
                }
            }
        }

        if let Some((base_class, interfaces, field_types)) = manifest_meta {
            if let Some(base_name) = base_class {
                self.import_dep_class_by_name(&base_name, Some(dep_idx));
            }
            for iface_name in interfaces {
                self.import_dep_class_by_name(&iface_name, Some(dep_idx));
            }
            for field_type in field_types {
                self.import_dep_classes_for_type(&field_type, Some(dep_idx));
            }
        }
        for field_type_name in dep_field_type_names {
            self.import_dep_class_by_name(&field_type_name, Some(dep_idx));
        }

        Some(new_vtable_id)
    }

    fn import_dep_function(&mut self, dep_idx: usize, dep_func_idx: usize) -> Option<usize> {
        if let Some(&existing_index) = self.imported_functions.get(&(dep_idx, dep_func_idx)) {
            self.enqueue_function_index(existing_index);
            return Some(existing_index);
        }

        let dep_program = self.dependency_programs.get(dep_idx)?;
        let dep_function = dep_program.functions.get(dep_func_idx)?;

        let new_index = self.program.functions.len();
        self.imported_functions
            .insert((dep_idx, dep_func_idx), new_index);

        let source_offset = self.ensure_dep_source_offset(dep_idx);
        let mut cloned_function = dep_function.clone();
        cloned_function.source_id = source_offset.saturating_add(dep_function.source_id);

        if solix_common::is_init_symbol(&cloned_function.symbol)
            || cloned_function.symbol == "<module_init>"
        {
            let pkg_prefix = if dep_program.package_name.is_empty() {
                format!("__dep_{dep_idx}")
            } else {
                format!("__dep_{dep_idx}_{}", dep_program.package_name)
            };
            cloned_function.symbol = format!("{pkg_prefix}::{}", solix_common::INIT_SYMBOL);
        }

        // Push placeholder before relocating instructions so mutually recursive dependency calls resolve.
        self.program.functions.push(cloned_function.clone());
        self.enqueue_function_index(new_index);

        // Preserve dep Function/Parameter attribute metadata entries relocated to `new_index`.
        if !dep_program.attributes.entries.is_empty() {
            let Ok(dep_func_u32) = u32::try_from(dep_func_idx) else {
                return Some(new_index);
            };
            let Ok(new_func_u32) = u32::try_from(new_index) else {
                return Some(new_index);
            };
            for entry in &dep_program.attributes.entries {
                if matches!(
                    entry.target_kind,
                    solix_common::bytecode::AttributeTargetKind::Function
                        | solix_common::bytecode::AttributeTargetKind::Parameter
                        | solix_common::bytecode::AttributeTargetKind::Block
                ) && entry.target_id == dep_func_u32
                {
                    let mut relocated = entry.clone();
                    relocated.target_id = new_func_u32;
                    if !self.program.attributes.entries.contains(&relocated) {
                        self.program.attributes.entries.push(relocated);
                    }
                }
            }
        }

        let has_dep_statics = dep_program.static_space_size > 0;
        let dep_static_base = if has_dep_statics {
            let uses_statics = cloned_function.instructions.iter().any(|instruction| {
                let raw_op = instruction.raw_opcode();
                raw_op == OpCode::GetStatic as u8 || raw_op == OpCode::SetStatic as u8
            });
            if uses_statics {
                Some(self.ensure_dep_static_space(dep_idx))
            } else {
                None
            }
        } else {
            None
        };

        for (inst_pc, instruction) in cloned_function.instructions.iter_mut().enumerate() {
            let raw_op = instruction.raw_opcode();
            if raw_op == OpCode::LoadConst as u8 || raw_op == OpCode::LoadF64 as u8 {
                if let Ok(opcode) = instruction.opcode(0) {
                    let new_const =
                        relocate_constant(self.program, dep_program, instruction.imm32() as u16);
                    *instruction = Instruction::format_b(
                        opcode,
                        instruction.flags(),
                        instruction.dst(),
                        u32::from(new_const),
                    );
                }
            } else if raw_op == OpCode::AddF64Imm as u8
                || raw_op == OpCode::SubF64Imm as u8
                || raw_op == OpCode::MulF64Imm as u8
            {
                if let Ok(opcode) = instruction.opcode(0) {
                    let new_const =
                        relocate_constant(self.program, dep_program, instruction.src2());
                    *instruction = Instruction::format_a(
                        opcode,
                        instruction.flags(),
                        instruction.dst(),
                        instruction.src1(),
                        new_const,
                    );
                }
            } else if raw_op == OpCode::CallExtern as u8 || raw_op == OpCode::CallSymbol as u8 {
                if let Ok(opcode) = instruction.opcode(0) {
                    let new_const = relocate_constant_string(
                        self.program,
                        dep_program,
                        instruction.call_target(),
                    );
                    *instruction = Instruction::format_call(
                        opcode,
                        instruction.call_dst(),
                        new_const,
                        instruction.arg_base(),
                        instruction.arg_count(),
                    );
                }
            } else if raw_op == OpCode::AllocObjectExtern as u8
                || raw_op == OpCode::GetStaticGlobal as u8
                || raw_op == OpCode::SetStaticGlobal as u8
            {
                if let Ok(opcode) = instruction.opcode(0) {
                    let new_const = relocate_constant_string(
                        self.program,
                        dep_program,
                        instruction.imm32() as u16,
                    );
                    *instruction = Instruction::format_b(
                        opcode,
                        instruction.flags(),
                        instruction.dst(),
                        u32::from(new_const),
                    );
                }
            } else if (raw_op == OpCode::CallDirect as u8
                || raw_op == OpCode::TailCallDirect as u8
                || raw_op == OpCode::CallVirtualDirect as u8
                || raw_op == OpCode::PackClosure as u8)
                && let Ok(opcode) = instruction.opcode(0)
            {
                let dep_target_idx = instruction.call_target() as usize;
                if let Some(relocated_target) = self.import_dep_function(dep_idx, dep_target_idx) {
                    *instruction = Instruction::format_call(
                        opcode,
                        instruction.call_dst(),
                        relocated_target as u16,
                        instruction.arg_base(),
                        instruction.arg_count(),
                    );
                }
            } else if raw_op == OpCode::AllocObject as u8 {
                let dep_vt = u32::from(instruction.src1());
                if let Some(new_vt) = self.import_dep_class(dep_idx, dep_vt) {
                    *instruction = Instruction::format_a(
                        OpCode::AllocObject,
                        instruction.flags(),
                        instruction.dst(),
                        new_vt as u16,
                        instruction.src2(),
                    );
                }
            } else if (raw_op == OpCode::Instanceof as u8
                || (raw_op == OpCode::CastCheck as u8 && instruction.flags() == 0))
                && instruction.src2() > 0
                && let Ok(opcode) = instruction.opcode(0)
            {
                let new_vt = self.reserve_dep_vtable_id(dep_idx, u32::from(instruction.src2()));
                *instruction = Instruction::format_a(
                    opcode,
                    instruction.flags(),
                    instruction.dst(),
                    instruction.src1(),
                    new_vt as u16,
                );
            } else if raw_op == OpCode::CallInterface as u8 {
                let target = instruction.call_target();
                let old_iface_id = u32::from(target >> 8);
                if old_iface_id > 0 {
                    let slot = target & 0xFF;
                    let new_iface_id = self.reserve_dep_vtable_id(dep_idx, old_iface_id);
                    self.call_interface_ifaces
                        .insert((new_index, inst_pc), new_iface_id);
                    let new_target = ((new_iface_id as u16) << 8) | slot;
                    *instruction = Instruction::format_call(
                        OpCode::CallInterface,
                        instruction.call_dst(),
                        new_target,
                        instruction.arg_base(),
                        instruction.arg_count(),
                    );
                }
            } else if (raw_op == OpCode::TupleInstanceof as u8
                || raw_op == OpCode::AllocArray as u8)
                && (instruction.flags() & 0x80) != 0
                && let Ok(opcode) = instruction.opcode(0)
            {
                let old_vt = if opcode == OpCode::AllocArray && instruction.src2() > 0 {
                    u32::from(instruction.src2())
                } else {
                    u32::from(instruction.flags() & 0x7F)
                };
                if old_vt > 0 {
                    let new_vt = self.reserve_dep_vtable_id(dep_idx, old_vt);
                    if opcode == OpCode::TupleInstanceof {
                        self.tuple_instanceof_vts
                            .insert((new_index, inst_pc), new_vt);
                    }
                    let new_flags = 0x80 | ((new_vt as u8) & 0x7F);
                    let new_src2 = if opcode == OpCode::AllocArray {
                        new_vt as u16
                    } else {
                        instruction.src2()
                    };
                    *instruction = Instruction::format_a(
                        opcode,
                        new_flags,
                        instruction.dst(),
                        instruction.src1(),
                        new_src2,
                    );
                }
            } else if (raw_op == OpCode::GetStatic as u8
                || raw_op == OpCode::SetStatic as u8
                || raw_op == OpCode::GetStaticDirect as u8
                || raw_op == OpCode::SetStaticDirect as u8)
                && let Some(stat_base) = dep_static_base
                && instruction.imm32() < dep_program.static_space_size
                && let Ok(opcode) = instruction.opcode(0)
            {
                *instruction = Instruction::format_b(
                    opcode,
                    instruction.flags(),
                    instruction.dst(),
                    stat_base + instruction.imm32(),
                );
            }
        }

        self.program.functions[new_index] = cloned_function;
        Some(new_index)
    }

    fn enqueue_class_methods(&mut self, vtable_id: u32) {
        let mut visited_vtables = HashSet::new();
        let mut pending_vtable = Some(vtable_id);

        while let Some(active_vt) = pending_vtable {
            if !visited_vtables.insert(active_vt) {
                break;
            }
            let Some(class_snapshot) = self
                .program
                .classes
                .iter()
                .find(|candidate| candidate.vtable_id == active_vt)
                .cloned()
            else {
                break;
            };

            for func_id in class_snapshot.vtable {
                self.enqueue_function_index(func_id as usize);
            }
            for (_, method_ids) in class_snapshot.itable {
                for func_id in method_ids {
                    self.enqueue_function_index(func_id as usize);
                }
            }
            if let Some(dtor_id) = class_snapshot.destructor_id {
                self.enqueue_function_index(dtor_id as usize);
            }

            pending_vtable = class_snapshot.base_vtable_id;
        }
    }

    fn find_hash_matched_dep(
        &self,
        raw_symbol: &str,
    ) -> Result<Option<usize>, solix_common::diagnostics::EmissionError> {
        let Some((target_pkg, target_hash16, _)) =
            solix_common::parse_hashed_symbol_prefix(raw_symbol)
        else {
            return Ok(None);
        };
        let mut saw_pkg = false;
        for (dep_idx, dep_program) in self.dependency_programs.iter().enumerate() {
            let dep_pkg = dep_program.package_name.trim().replace('.', "::");
            if dep_pkg == target_pkg {
                saw_pkg = true;
                if dep_program.sha256_prefix_16() == target_hash16 {
                    return Ok(Some(dep_idx));
                }
            }
        }
        if saw_pkg {
            return Err(solix_common::diagnostics::EmissionError::SymbolNotFound {
                symbol: format!(
                    "{raw_symbol} (SHA-256 verification failed for dependency '{target_pkg}')"
                ),
            });
        }
        Ok(None)
    }

    fn resolve_call_target(
        &self,
        called_symbol: &str,
        call_arg_count: u16,
    ) -> Option<ResolvedFunctionTarget> {
        let matched_dep_opt = self.find_hash_matched_dep(called_symbol).ok().flatten();
        let normalized_full = normalize_symbol(called_symbol);
        let (raw_base, _) = split_call_symbol_arity(called_symbol);
        let target_bare = bare_normalized_symbol(raw_base);
        let target_suffix = format!("::{target_bare}");

        let candidate_programs: Vec<(Option<usize>, &[CompiledFunction])> =
            if let Some(exact_dep_idx) = matched_dep_opt {
                vec![(
                    Some(exact_dep_idx),
                    &self.dependency_programs[exact_dep_idx].functions[..],
                )]
            } else {
                std::iter::once((None, &self.program.functions[..self.local_function_count]))
                    .chain(
                        self.dependency_programs
                            .iter()
                            .enumerate()
                            .map(|(dep_idx, dep_prog)| (Some(dep_idx), &dep_prog.functions[..])),
                    )
                    .collect()
            };

        // Pass 1: Exact normalized full symbol (including signature if present)
        for &(dep_opt, functions) in &candidate_programs {
            for (func_idx, function) in functions.iter().enumerate() {
                let candidate_full = normalize_symbol(&function.symbol);
                if candidate_full == normalized_full
                    || (candidate_full.contains('(')
                        && normalized_full.ends_with(&format!("::{candidate_full}")))
                {
                    return Some(match dep_opt {
                        None => ResolvedFunctionTarget::Local(func_idx),
                        Some(dep_idx) => ResolvedFunctionTarget::Dependency(dep_idx, func_idx),
                    });
                }
            }
        }

        // Pass 2: Arity-matching bare normalized symbol
        for &(dep_opt, functions) in &candidate_programs {
            for (func_idx, function) in functions.iter().enumerate() {
                if function.param_count == call_arg_count
                    && bare_normalized_symbol(&function.symbol) == target_bare
                {
                    return Some(match dep_opt {
                        None => ResolvedFunctionTarget::Local(func_idx),
                        Some(dep_idx) => ResolvedFunctionTarget::Dependency(dep_idx, func_idx),
                    });
                }
            }
        }

        // Pass 3: Arity-matching qualified suffix (e.g. `Raylib::InitWindow` -> `raylib::Raylib::InitWindow`)
        for &(dep_opt, functions) in &candidate_programs {
            for (func_idx, function) in functions.iter().enumerate() {
                if function.param_count != call_arg_count {
                    continue;
                }
                let candidate_bare = bare_normalized_symbol(&function.symbol);
                let candidate_suffix = format!("::{candidate_bare}");
                if candidate_bare.ends_with(&target_suffix)
                    || target_bare.ends_with(&candidate_suffix)
                {
                    return Some(match dep_opt {
                        None => ResolvedFunctionTarget::Local(func_idx),
                        Some(dep_idx) => ResolvedFunctionTarget::Dependency(dep_idx, func_idx),
                    });
                }
            }
        }

        // Pass 4: Fallback requiring matching arity — exact bare first, then qualified suffix
        for &(dep_opt, functions) in &candidate_programs {
            for (func_idx, function) in functions.iter().enumerate() {
                if function.param_count == call_arg_count
                    && bare_normalized_symbol(&function.symbol) == target_bare
                {
                    return Some(match dep_opt {
                        None => ResolvedFunctionTarget::Local(func_idx),
                        Some(dep_idx) => ResolvedFunctionTarget::Dependency(dep_idx, func_idx),
                    });
                }
            }
        }

        for &(dep_opt, functions) in &candidate_programs {
            for (func_idx, function) in functions.iter().enumerate() {
                if function.param_count != call_arg_count {
                    continue;
                }
                let candidate_bare = bare_normalized_symbol(&function.symbol);
                let candidate_suffix = format!("::{candidate_bare}");
                if candidate_bare.ends_with(&target_suffix)
                    || target_bare.ends_with(&candidate_suffix)
                {
                    return Some(match dep_opt {
                        None => ResolvedFunctionTarget::Local(func_idx),
                        Some(dep_idx) => ResolvedFunctionTarget::Dependency(dep_idx, func_idx),
                    });
                }
            }
        }

        None
    }

    fn find_dep_class(&self, class_symbol: &str) -> Option<(usize, u32)> {
        let normalized_target = normalize_symbol(class_symbol);
        if let Some(exact_dep_idx) = self.find_hash_matched_dep(class_symbol).ok().flatten() {
            let dep_program = &self.dependency_programs[exact_dep_idx];
            for dep_class in &dep_program.classes {
                if normalize_symbol(&dep_class.symbol) == normalized_target
                    || class_symbol_matches(&dep_class.symbol, class_symbol)
                {
                    return Some((exact_dep_idx, dep_class.vtable_id));
                }
            }
            return None;
        }
        for (dep_idx, dep_program) in self.dependency_programs.iter().enumerate() {
            for dep_class in &dep_program.classes {
                if normalize_symbol(&dep_class.symbol) == normalized_target {
                    return Some((dep_idx, dep_class.vtable_id));
                }
            }
        }
        for (dep_idx, dep_program) in self.dependency_programs.iter().enumerate() {
            for dep_class in &dep_program.classes {
                if class_symbol_matches(&dep_class.symbol, class_symbol) {
                    return Some((dep_idx, dep_class.vtable_id));
                }
            }
        }
        None
    }

    fn find_dep_static_owner(&self, global_symbol: &str) -> Option<usize> {
        let normalized_target = normalize_symbol(global_symbol);
        let simple_target = normalized_target
            .rsplit("::")
            .next()
            .unwrap_or(&normalized_target);

        if let Some(exact_dep_idx) = self.find_hash_matched_dep(global_symbol).ok().flatten() {
            let dep_program = &self.dependency_programs[exact_dep_idx];
            for (dep_global, _) in &dep_program.static_symbols_map {
                let normalized_candidate = normalize_symbol(dep_global);
                if normalized_candidate == normalized_target
                    || class_symbol_matches(dep_global, global_symbol)
                    || normalized_candidate.rsplit("::").next() == Some(simple_target)
                {
                    return Some(exact_dep_idx);
                }
            }
            return None;
        }

        for (dep_idx, dep_program) in self.dependency_programs.iter().enumerate() {
            for (dep_global, _) in &dep_program.static_symbols_map {
                let normalized_candidate = normalize_symbol(dep_global);
                if normalized_candidate == normalized_target
                    || class_symbol_matches(dep_global, global_symbol)
                    || normalized_candidate.rsplit("::").next() == Some(simple_target)
                {
                    return Some(dep_idx);
                }
            }
        }
        None
    }

    fn discover_reachable(&mut self) -> Result<(), solix_common::diagnostics::EmissionError> {
        while let Some(func_idx) = self.work_queue.pop_front() {
            let return_type = self.program.functions[func_idx].return_type.clone();
            let parameter_types = self.program.functions[func_idx].parameter_types.clone();
            let catch_type_symbols: Vec<String> = self.program.functions[func_idx]
                .exception_handlers
                .iter()
                .filter_map(|handler| handler.catch_type_symbol.clone())
                .collect();
            self.import_dep_classes_for_type(&return_type, None);
            for param_type in parameter_types {
                self.import_dep_classes_for_type(&param_type, None);
            }
            for catch_symbol in catch_type_symbols {
                self.import_dep_class_by_name(&catch_symbol, None);
            }

            let instructions = self.program.functions[func_idx].instructions.clone();
            for (inst_pc, instruction) in instructions.iter().enumerate() {
                let raw_op = instruction.raw_opcode();
                if raw_op == OpCode::CallDirect as u8
                    || raw_op == OpCode::TailCallDirect as u8
                    || raw_op == OpCode::CallVirtualDirect as u8
                    || raw_op == OpCode::PackClosure as u8
                {
                    self.enqueue_function_index(instruction.call_target() as usize);
                } else if raw_op == OpCode::CallSymbol as u8 {
                    let string_index = instruction.call_target() as usize;
                    if let Some(ConstantPoolValue::String(native_symbol)) =
                        self.program.constant_pool.values.get(string_index)
                    {
                        let cloned_symbol = native_symbol.clone();
                        self.import_dep_classes_for_symbol_signature(&cloned_symbol);
                    }
                } else if raw_op == OpCode::CallExtern as u8 {
                    let string_index = instruction.call_target() as usize;
                    let called_symbol = match self.program.constant_pool.values.get(string_index) {
                        Some(ConstantPoolValue::String(sym)) => sym.clone(),
                        _ => continue,
                    };
                    let _ = self.find_hash_matched_dep(&called_symbol)?;
                    self.import_dep_classes_for_symbol_signature(&called_symbol);
                    if let Some(target) =
                        self.resolve_call_target(&called_symbol, u16::from(instruction.arg_count()))
                    {
                        let resolved_idx = match target {
                            ResolvedFunctionTarget::Local(local_idx) => {
                                self.enqueue_function_index(local_idx);
                                Some(local_idx)
                            }
                            ResolvedFunctionTarget::Dependency(dep_idx, dep_func_idx) => {
                                self.import_dep_function(dep_idx, dep_func_idx)
                            }
                        };
                        if let Some(target_idx) = resolved_idx {
                            self.call_extern_rewrites
                                .insert((func_idx, inst_pc), target_idx);
                        }
                    }
                } else if raw_op == OpCode::AllocObject as u8 {
                    self.enqueue_class_methods(u32::from(instruction.src1()));
                } else if raw_op == OpCode::Instanceof as u8
                    || (raw_op == OpCode::CastCheck as u8 && instruction.flags() == 0)
                {
                    if instruction.src2() > 0 {
                        self.enqueue_class_methods(u32::from(instruction.src2()));
                    }
                } else if raw_op == OpCode::TupleInstanceof as u8 {
                    let vtable_id = self
                        .tuple_instanceof_vts
                        .get(&(func_idx, inst_pc))
                        .copied()
                        .unwrap_or_else(|| {
                            if (instruction.flags() & 0x80) != 0 {
                                u32::from(instruction.flags() & 0x7F)
                            } else {
                                0
                            }
                        });
                    if vtable_id > 0 {
                        self.enqueue_class_methods(vtable_id);
                    }
                } else if raw_op == OpCode::AllocArray as u8 && (instruction.flags() & 0x80) != 0 {
                    if let Some(class_symbol) = self
                        .extern_array_elem_symbols
                        .get(&(func_idx, inst_pc))
                        .cloned()
                    {
                        let _ = self.find_hash_matched_dep(&class_symbol)?;
                        let stripped_symbol =
                            solix_common::strip_hashed_symbol_prefixes(&class_symbol);
                        let existing_vt = self
                            .program
                            .classes
                            .iter()
                            .find(|candidate| {
                                class_symbol_matches(&candidate.symbol, &stripped_symbol)
                            })
                            .map(|candidate| candidate.vtable_id);
                        let target_vt = if let Some(vt) = existing_vt {
                            Some(vt)
                        } else if let Some((dep_idx, dep_vt)) = self.find_dep_class(&class_symbol) {
                            self.import_dep_class(dep_idx, dep_vt)
                        } else {
                            None
                        };
                        if let Some(resolved_vt) = target_vt {
                            self.alloc_array_extern_rewrites
                                .insert((func_idx, inst_pc), resolved_vt);
                            self.enqueue_class_methods(resolved_vt);
                        }
                    } else {
                        let vtable_id = if instruction.src2() > 0 {
                            u32::from(instruction.src2())
                        } else {
                            u32::from(instruction.flags() & 0x7F)
                        };
                        if vtable_id > 0 {
                            self.enqueue_class_methods(vtable_id);
                        }
                    }
                } else if raw_op == OpCode::CallInterface as u8 {
                    let iface_id = self
                        .call_interface_ifaces
                        .get(&(func_idx, inst_pc))
                        .copied()
                        .unwrap_or_else(|| u32::from(instruction.call_target() >> 8));
                    if iface_id > 0 {
                        self.enqueue_class_methods(iface_id);
                    }
                } else if raw_op == OpCode::AllocObjectExtern as u8 {
                    let string_index = instruction.imm32() as usize;
                    let class_symbol = match self.program.constant_pool.values.get(string_index) {
                        Some(ConstantPoolValue::String(sym)) => sym.clone(),
                        _ => continue,
                    };
                    let _ = self.find_hash_matched_dep(&class_symbol)?;
                    let existing_vt =
                        if solix_common::parse_hashed_symbol_prefix(&class_symbol).is_some() {
                            None
                        } else {
                            self.program
                                .classes
                                .iter()
                                .find(|candidate| {
                                    class_symbol_matches(&candidate.symbol, &class_symbol)
                                })
                                .map(|candidate| candidate.vtable_id)
                        };
                    let target_vt = if let Some(vt) = existing_vt {
                        Some(vt)
                    } else if let Some((dep_idx, dep_vt)) = self.find_dep_class(&class_symbol) {
                        self.import_dep_class(dep_idx, dep_vt)
                    } else {
                        None
                    };
                    if let Some(resolved_vt) = target_vt {
                        self.alloc_extern_rewrites
                            .insert((func_idx, inst_pc), resolved_vt);
                        self.enqueue_class_methods(resolved_vt);
                    }
                } else if (raw_op == OpCode::GetStaticGlobal as u8
                    || raw_op == OpCode::SetStaticGlobal as u8)
                    && let Some(ConstantPoolValue::String(global_symbol)) = self
                        .program
                        .constant_pool
                        .values
                        .get(instruction.imm32() as usize)
                {
                    let global_sym_cloned = global_symbol.clone();
                    let _ = self.find_hash_matched_dep(&global_sym_cloned)?;
                    let already_present =
                        if solix_common::parse_hashed_symbol_prefix(&global_sym_cloned).is_some() {
                            false
                        } else {
                            self.program
                                .static_symbols_map
                                .iter()
                                .any(|(existing_sym, _)| {
                                    class_symbol_matches(existing_sym, &global_sym_cloned)
                                })
                        };
                    if !already_present
                        && let Some(dep_idx) = self.find_dep_static_owner(&global_sym_cloned)
                    {
                        let _ = self.ensure_dep_static_space(dep_idx);
                    }
                }
            }
        }
        Ok(())
    }

    fn rewrite_external_instructions(&mut self) {
        if self.call_extern_rewrites.is_empty()
            && self.alloc_extern_rewrites.is_empty()
            && self.alloc_array_extern_rewrites.is_empty()
        {
            return;
        }
        let mut class_info_by_vtable: HashMap<u32, (usize, bool)> = HashMap::new();
        for class_item in &self.program.classes {
            class_info_by_vtable.insert(
                class_item.vtable_id,
                (class_item.instance_size, class_item.is_pod()),
            );
        }

        for (&(func_idx, inst_pc), &target_func_id) in &self.call_extern_rewrites {
            if let Some(function) = self.program.functions.get_mut(func_idx)
                && let Some(instruction) = function.instructions.get_mut(inst_pc)
            {
                *instruction = Instruction::format_call(
                    OpCode::CallDirect,
                    instruction.call_dst(),
                    target_func_id as u16,
                    instruction.arg_base(),
                    instruction.arg_count(),
                );
            }
        }

        for (&(func_idx, inst_pc), &target_vt) in &self.alloc_extern_rewrites {
            if let Some(&(instance_size, is_pod)) = class_info_by_vtable.get(&target_vt)
                && let Some(function) = self.program.functions.get_mut(func_idx)
                && let Some(instruction) = function.instructions.get_mut(inst_pc)
            {
                let flags = if is_pod { FLAG_POD } else { 0 };
                *instruction = Instruction::format_a(
                    OpCode::AllocObject,
                    flags,
                    instruction.dst(),
                    target_vt as u16,
                    instance_size as u16,
                );
            }
        }

        for (&(func_idx, inst_pc), &target_vt) in &self.alloc_array_extern_rewrites {
            if let Some(function) = self.program.functions.get_mut(func_idx)
                && let Some(instruction) = function.instructions.get_mut(inst_pc)
            {
                let new_flags = 0x80 | ((target_vt as u8) & 0x7F);
                *instruction = Instruction::format_a(
                    OpCode::AllocArray,
                    new_flags,
                    instruction.dst(),
                    instruction.src1(),
                    target_vt as u16,
                );
            }
        }
    }

    fn prune_and_remap(&mut self) {
        if self.reachable_indices.is_empty()
            || self.reachable_indices.len() == self.program.functions.len()
        {
            return;
        }

        let mut old_to_new_index: HashMap<usize, usize> = HashMap::new();
        let mut pruned_functions: Vec<CompiledFunction> = Vec::new();

        for (old_index, function) in self.program.functions.drain(..).enumerate() {
            if self.reachable_indices.contains(&old_index) {
                let new_index = pruned_functions.len();
                old_to_new_index.insert(old_index, new_index);
                pruned_functions.push(function);
            }
        }

        for function in &mut pruned_functions {
            for instruction in &mut function.instructions {
                let raw_op = instruction.raw_opcode();
                if (raw_op == OpCode::CallDirect as u8
                    || raw_op == OpCode::TailCallDirect as u8
                    || raw_op == OpCode::CallVirtualDirect as u8
                    || raw_op == OpCode::PackClosure as u8)
                    && let Ok(call_op) = instruction.opcode(0)
                {
                    let old_id = instruction.call_target() as usize;
                    if let Some(&new_id) = old_to_new_index.get(&old_id) {
                        *instruction = Instruction::format_call(
                            call_op,
                            instruction.call_dst(),
                            new_id as u16,
                            instruction.arg_base(),
                            instruction.arg_count(),
                        );
                    }
                }
            }
        }

        for compiled_class in &mut self.program.classes {
            for vtable_entry in &mut compiled_class.vtable {
                if let Some(&new_id) = old_to_new_index.get(&(*vtable_entry as usize)) {
                    *vtable_entry = new_id as u32;
                }
            }
            for (_iface_id, itable_entries) in &mut compiled_class.itable {
                for method_entry in itable_entries {
                    if let Some(&new_id) = old_to_new_index.get(&(*method_entry as usize)) {
                        *method_entry = new_id as u32;
                    }
                }
            }
            if let Some(destructor_id) = compiled_class.destructor_id
                && let Some(&new_id) = old_to_new_index.get(&(destructor_id as usize))
            {
                compiled_class.destructor_id = Some(new_id as u32);
            }
        }

        if let Some(old_entry_id) = self.program.entry_point_id
            && let Some(&new_entry_id) = old_to_new_index.get(&(old_entry_id as usize))
        {
            self.program.entry_point_id = Some(new_entry_id as u32);
        }

        self.call_interface_ifaces = std::mem::take(&mut self.call_interface_ifaces)
            .into_iter()
            .filter_map(|((old_idx, inst_pc), iface_id)| {
                old_to_new_index
                    .get(&old_idx)
                    .map(|&new_idx| ((new_idx, inst_pc), iface_id))
            })
            .collect();
        self.tuple_instanceof_vts = std::mem::take(&mut self.tuple_instanceof_vts)
            .into_iter()
            .filter_map(|((old_idx, inst_pc), vt_id)| {
                old_to_new_index
                    .get(&old_idx)
                    .map(|&new_idx| ((new_idx, inst_pc), vt_id))
            })
            .collect();

        self.program.attributes.entries = std::mem::take(&mut self.program.attributes.entries)
            .into_iter()
            .filter_map(|mut entry| {
                if matches!(
                    entry.target_kind,
                    solix_common::bytecode::AttributeTargetKind::Function
                        | solix_common::bytecode::AttributeTargetKind::Parameter
                        | solix_common::bytecode::AttributeTargetKind::Block
                ) {
                    let new_id = old_to_new_index.get(&(entry.target_id as usize))?;
                    entry.target_id = *new_id as u32;
                }
                Some(entry)
            })
            .collect();
        self.program.attributes.init_hooks =
            std::mem::take(&mut self.program.attributes.init_hooks)
                .into_iter()
                .filter_map(|mut hook| {
                    let new_id = old_to_new_index.get(&(hook.func_id as usize))?;
                    hook.func_id = *new_id as u32;
                    Some(hook)
                })
                .collect();
        self.program.attributes.deinit_hooks =
            std::mem::take(&mut self.program.attributes.deinit_hooks)
                .into_iter()
                .filter_map(|mut hook| {
                    let new_id = old_to_new_index.get(&(hook.func_id as usize))?;
                    hook.func_id = *new_id as u32;
                    Some(hook)
                })
                .collect();

        let pruned_count = self
            .program
            .functions
            .len()
            .saturating_sub(pruned_functions.len());
        tracing::debug!(
            functions_before = self.program.functions.len(),
            functions_after = pruned_functions.len(),
            pruned_functions = pruned_count,
            "static linker reachability pruning"
        );
        self.program.functions = pruned_functions;
    }
}

/// Compacts `vtable_id`s across `program` so interfaces and `TupleInstanceof` targets receive the
/// lowest dense IDs (`1..`), preventing `CallInterface` (8-bit `iface_id`) and
/// `TupleInstanceof` (7-bit `vtable_id`) instruction-encoding truncation.
fn compact_program_vtables(
    program: &mut BinaryProgram,
    call_interface_ifaces: &HashMap<(usize, usize), u32>,
    tuple_instanceof_vts: &HashMap<(usize, usize), u32>,
) -> Result<(), solix_common::diagnostics::EmissionError> {
    if program.classes.is_empty()
        && call_interface_ifaces.is_empty()
        && tuple_instanceof_vts.is_empty()
    {
        return Ok(());
    }

    let mut tuple_priority_ids: HashSet<u32> = HashSet::new();
    let mut interface_priority_ids: HashSet<u32> = HashSet::new();
    let mut all_ids: HashSet<u32> = HashSet::new();

    for class_desc in &program.classes {
        if class_desc.vtable_id > 0 {
            all_ids.insert(class_desc.vtable_id);
        }
        if let Some(base_id) = class_desc.base_vtable_id
            && base_id > 0
        {
            all_ids.insert(base_id);
        }
        for (iface_id, _) in &class_desc.itable {
            if *iface_id > 0 {
                interface_priority_ids.insert(*iface_id);
                all_ids.insert(*iface_id);
            }
        }
    }

    for (func_idx, func) in program.functions.iter().enumerate() {
        for (inst_pc, instruction) in func.instructions.iter().enumerate() {
            let raw_op = instruction.raw_opcode();
            if raw_op == OpCode::AllocObject as u8 {
                let vt = u32::from(instruction.src1());
                if vt > 0 {
                    all_ids.insert(vt);
                }
            } else if raw_op == OpCode::Instanceof as u8
                || (raw_op == OpCode::CastCheck as u8 && instruction.flags() == 0)
            {
                let vt = u32::from(instruction.src2());
                if vt > 0 {
                    all_ids.insert(vt);
                }
            } else if raw_op == OpCode::CallInterface as u8 {
                let iface_id = call_interface_ifaces
                    .get(&(func_idx, inst_pc))
                    .copied()
                    .unwrap_or_else(|| u32::from(instruction.call_target() >> 8));
                if iface_id > 0 {
                    interface_priority_ids.insert(iface_id);
                    all_ids.insert(iface_id);
                }
            } else if raw_op == OpCode::TupleInstanceof as u8 && (instruction.flags() & 0x80) != 0 {
                let vt = tuple_instanceof_vts
                    .get(&(func_idx, inst_pc))
                    .copied()
                    .unwrap_or_else(|| u32::from(instruction.flags() & 0x7F));
                if vt > 0 {
                    tuple_priority_ids.insert(vt);
                    all_ids.insert(vt);
                }
            } else if raw_op == OpCode::AllocArray as u8 && instruction.flags() >= 0x80 {
                let vt = if instruction.src2() > 0 {
                    u32::from(instruction.src2())
                } else {
                    u32::from(instruction.flags() & 0x7F)
                };
                if vt > 0 {
                    all_ids.insert(vt);
                }
            }
        }
    }

    let mut tuple_list: Vec<u32> = tuple_priority_ids.iter().copied().collect();
    tuple_list.sort_unstable();

    let mut iface_list: Vec<u32> = interface_priority_ids
        .iter()
        .copied()
        .filter(|id| !tuple_priority_ids.contains(id))
        .collect();
    iface_list.sort_unstable();

    let mut other_list: Vec<u32> = all_ids
        .iter()
        .copied()
        .filter(|id| !tuple_priority_ids.contains(id) && !interface_priority_ids.contains(id))
        .collect();
    other_list.sort_unstable();

    let mut id_remap: HashMap<u32, u32> = HashMap::with_capacity(all_ids.len());
    let mut next_compact_id = 1u32;
    for old_id in tuple_list.into_iter().chain(iface_list).chain(other_list) {
        id_remap.insert(old_id, next_compact_id);
        next_compact_id = next_compact_id.saturating_add(1);
    }

    for class_desc in &mut program.classes {
        if class_desc.vtable_id > 0
            && let Some(&mapped_id) = id_remap.get(&class_desc.vtable_id)
        {
            class_desc.vtable_id = mapped_id;
        }
        if let Some(base_id) = class_desc.base_vtable_id
            && base_id > 0
            && let Some(&mapped_base) = id_remap.get(&base_id)
        {
            class_desc.base_vtable_id = Some(mapped_base);
        }
        for (iface_id, _) in &mut class_desc.itable {
            if *iface_id > 0
                && let Some(&mapped_iface) = id_remap.get(iface_id)
            {
                *iface_id = mapped_iface;
            }
        }
    }

    for (func_idx, func) in program.functions.iter_mut().enumerate() {
        for (inst_pc, instruction) in func.instructions.iter_mut().enumerate() {
            let raw_op = instruction.raw_opcode();
            if raw_op == OpCode::AllocObject as u8 {
                let old_vt = u32::from(instruction.src1());
                if old_vt > 0
                    && let Some(&new_vt) = id_remap.get(&old_vt)
                {
                    let new_vt_u16 = u16::try_from(new_vt).map_err(|_| {
                        solix_common::diagnostics::EmissionError::ContainerSerializationFailed {
                            reason: format!(
                                "Compacted AllocObject vtable ID {new_vt} exceeds 16-bit limit"
                            ),
                        }
                    })?;
                    *instruction = Instruction::format_a(
                        OpCode::AllocObject,
                        instruction.flags(),
                        instruction.dst(),
                        new_vt_u16,
                        instruction.src2(),
                    );
                }
            } else if raw_op == OpCode::Instanceof as u8
                || (raw_op == OpCode::CastCheck as u8 && instruction.flags() == 0)
            {
                let old_vt = u32::from(instruction.src2());
                if old_vt > 0
                    && let Some(&new_vt) = id_remap.get(&old_vt)
                    && let Ok(opcode) = instruction.opcode(inst_pc)
                {
                    let new_vt_u16 = u16::try_from(new_vt).map_err(|_| {
                        solix_common::diagnostics::EmissionError::ContainerSerializationFailed {
                            reason: format!(
                                "Compacted type-check vtable ID {new_vt} exceeds 16-bit limit"
                            ),
                        }
                    })?;
                    *instruction = Instruction::format_a(
                        opcode,
                        instruction.flags(),
                        instruction.dst(),
                        instruction.src1(),
                        new_vt_u16,
                    );
                }
            } else if raw_op == OpCode::CallInterface as u8 {
                let old_iface = call_interface_ifaces
                    .get(&(func_idx, inst_pc))
                    .copied()
                    .unwrap_or_else(|| u32::from(instruction.call_target() >> 8));
                if old_iface > 0
                    && let Some(&new_iface) = id_remap.get(&old_iface)
                {
                    let new_iface_u8 = u8::try_from(new_iface).map_err(|_| {
                        solix_common::diagnostics::EmissionError::ContainerSerializationFailed {
                            reason: format!(
                                "Interface ID {new_iface} exceeds CallInterface 8-bit opcode encoding limit (255)"
                            ),
                        }
                    })?;
                    let slot = instruction.call_target() & 0xFF;
                    let new_target = (u16::from(new_iface_u8) << 8) | slot;
                    *instruction = Instruction::format_call(
                        OpCode::CallInterface,
                        instruction.call_dst(),
                        new_target,
                        instruction.arg_base(),
                        instruction.arg_count(),
                    );
                }
            } else if raw_op == OpCode::TupleInstanceof as u8 && (instruction.flags() & 0x80) != 0 {
                let old_vt = tuple_instanceof_vts
                    .get(&(func_idx, inst_pc))
                    .copied()
                    .unwrap_or_else(|| u32::from(instruction.flags() & 0x7F));
                if old_vt > 0
                    && let Some(&new_vt) = id_remap.get(&old_vt)
                {
                    if new_vt > 0x7F {
                        return Err(
                            solix_common::diagnostics::EmissionError::ContainerSerializationFailed {
                                reason: format!(
                                    "TupleInstanceof class ID {new_vt} exceeds 7-bit type-tag limit (127)"
                                ),
                            },
                        );
                    }
                    let new_flags = 0x80 | ((new_vt as u8) & 0x7F);
                    *instruction = instruction.with_flags(new_flags);
                }
            } else if raw_op == OpCode::AllocArray as u8 && instruction.flags() >= 0x80 {
                let old_vt = if instruction.src2() > 0 {
                    u32::from(instruction.src2())
                } else {
                    u32::from(instruction.flags() & 0x7F)
                };
                if old_vt > 0
                    && let Some(&new_vt) = id_remap.get(&old_vt)
                {
                    let new_vt_u16 = u16::try_from(new_vt).map_err(|_| {
                        solix_common::diagnostics::EmissionError::ContainerSerializationFailed {
                            reason: format!(
                                "Compacted AllocArray class ID {new_vt} exceeds 16-bit limit"
                            ),
                        }
                    })?;
                    let new_flags = 0x80 | ((new_vt as u8) & 0x7F);
                    *instruction = Instruction::format_a(
                        OpCode::AllocArray,
                        new_flags,
                        instruction.dst(),
                        instruction.src1(),
                        new_vt_u16,
                    );
                }
            }
        }
    }

    for entry in &mut program.attributes.entries {
        if matches!(
            entry.target_kind,
            solix_common::bytecode::AttributeTargetKind::Class
                | solix_common::bytecode::AttributeTargetKind::Field
        ) && entry.target_id > 0
            && let Some(&mapped_id) = id_remap.get(&entry.target_id)
        {
            entry.target_id = mapped_id;
        }
    }

    Ok(())
}

/// Applies static whole-program reachability analysis and dead-code elimination.
///
/// In static mode, imports reachable functions, classes, and static globals from
/// `dependency_programs`, rewrites `OpCode::CallExtern` / `OpCode::AllocObjectExtern` to
/// `OpCode::CallDirect` / `OpCode::AllocObject`, and prunes unreachable functions.
///
/// # Errors
/// Returns `EmissionError` if compacted `vtable_id`s exceed opcode encoding bounds.
pub fn apply_reachability_and_static_linking(
    program: &mut BinaryProgram,
    dependency_programs: &[BinaryProgram],
    is_static_mode: bool,
) -> Result<(), solix_common::diagnostics::EmissionError> {
    apply_reachability_and_static_linking_with_extern_arrays(
        program,
        dependency_programs,
        is_static_mode,
        HashMap::new(),
    )
}

/// Applies reachability analysis and static linking, also resolving external `AllocArray` element
/// class symbols emitted for consumer-monomorphized generic arrays of dependency classes.
///
/// # Errors
/// Returns `EmissionError` if compacted `vtable_id`s exceed opcode encoding bounds.
pub fn apply_reachability_and_static_linking_with_extern_arrays(
    program: &mut BinaryProgram,
    dependency_programs: &[BinaryProgram],
    is_static_mode: bool,
    extern_array_elem_symbols: HashMap<(usize, usize), String>,
) -> Result<(), solix_common::diagnostics::EmissionError> {
    if !is_static_mode {
        return Ok(());
    }

    let mut linker = StaticLinker::new(program, dependency_programs);
    linker.extern_array_elem_symbols = extern_array_elem_symbols;
    linker.seed_roots();
    linker.discover_reachable()?;
    linker.rewrite_external_instructions();
    linker.prune_and_remap();
    compact_program_vtables(
        linker.program,
        &linker.call_interface_ifaces,
        &linker.tuple_instanceof_vts,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::apply_reachability_and_static_linking;
    use solix_common::bytecode::{
        BinaryProgram, CompiledClass, CompiledFunction, Instruction, OpCode,
    };

    #[test]
    fn test_static_linker_compacts_interfaces_below_u8_limit_when_many_classes_exist() {
        let mut dep = BinaryProgram::new();
        dep.package_name = "many_classes_dep".to_string();
        let mut dep_impl = CompiledClass::new("DepImpl", 9, None, 8);
        dep_impl.itable.push((10, vec![1]));
        dep.classes.push(dep_impl);
        dep.classes
            .push(CompiledClass::new("DepIface", 10, None, 8));

        let mut dep_entry = CompiledFunction::new("dep_call", 0, 1, 2);
        dep_entry.instructions.push(Instruction::format_call(
            OpCode::CallInterface,
            0,
            10 << 8,
            0,
            1,
        ));
        dep_entry
            .instructions
            .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

        let mut dep_method = CompiledFunction::new("DepImpl::ping", 0, 1, 1);
        dep_method
            .instructions
            .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

        let mut dep_helper = CompiledFunction::new("dep_alloc_all", 0, 1, 2);
        dep_helper
            .instructions
            .push(Instruction::format_a(OpCode::AllocObject, 0, 0, 9, 8));
        dep_helper
            .instructions
            .push(Instruction::format_call(OpCode::CallDirect, 0, 0, 0, 0));
        dep_helper
            .instructions
            .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

        dep.functions.push(dep_entry);
        dep.functions.push(dep_method);
        dep.functions.push(dep_helper);

        let mut program = BinaryProgram::new();
        for class_idx in 1..=260u32 {
            program.classes.push(CompiledClass::new(
                format!("LocalClass{class_idx}"),
                class_idx,
                None,
                8,
            ));
        }
        let ext_idx = program
            .constant_pool
            .add_string("dep_alloc_all")
            .expect("add constant pool string");
        let mut main_fn = CompiledFunction::new("Main::main", 0, 0, 2);
        main_fn
            .instructions
            .push(Instruction::format_a(OpCode::AllocObject, 0, 0, 260, 8));
        main_fn.instructions.push(Instruction::format_call(
            OpCode::CallExtern,
            0,
            ext_idx,
            0,
            0,
        ));
        main_fn
            .instructions
            .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));
        program.functions.push(main_fn);
        program.entry_point = Some("Main::main".to_string());
        program.entry_point_id = Some(0);

        apply_reachability_and_static_linking(&mut program, &[dep], true)
            .expect("compacting interfaces below 255 must succeed");

        let compacted_iface = program
            .classes
            .iter()
            .find(|cls| cls.symbol == "DepIface")
            .expect("DepIface must be imported");
        assert!(
            compacted_iface.vtable_id >= 1 && compacted_iface.vtable_id <= 255,
            "DepIface must receive compact low ID <= 255, got {}",
            compacted_iface.vtable_id
        );
        let call_iface_inst = program
            .functions
            .iter()
            .flat_map(|func| func.instructions.iter())
            .find(|inst| inst.raw_opcode() == OpCode::CallInterface as u8)
            .copied()
            .expect("CallInterface instruction must exist");
        assert_eq!(
            u32::from(call_iface_inst.call_target() >> 8),
            compacted_iface.vtable_id,
            "CallInterface target high byte must match compacted interface ID"
        );
    }

    #[test]
    fn test_static_linker_backfills_canonical_core_stubs_and_rejects_layout_mismatch() {
        let mut dep = BinaryProgram::new();
        dep.package_name = "core_dep".to_string();
        let mut dep_cv = CompiledClass::new("solix::core::ConditionVariable", 10, None, 16);
        dep_cv.field_types = vec![(8, 7)];
        dep_cv.vtable = vec![1, 2];
        dep_cv.destructor_id = Some(3);
        dep.classes.push(dep_cv);

        let mut dep_thread = CompiledClass::new("solix::core::Thread", 11, None, 72);
        dep_thread.field_types = vec![(8, 7), (16, 11), (24, 7)];
        dep.classes.push(dep_thread);

        let mut dep_entry = CompiledFunction::new("dep_use_core", 0, 0, 2);
        dep_entry
            .instructions
            .push(Instruction::format_a(OpCode::AllocObject, 0, 0, 10, 16));
        dep_entry
            .instructions
            .push(Instruction::format_a(OpCode::AllocObject, 1, 0, 11, 72));
        dep_entry
            .instructions
            .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

        let mut cv_wait = CompiledFunction::new("solix::core::ConditionVariable::wait", 0, 1, 1);
        cv_wait
            .instructions
            .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));
        let mut cv_notify =
            CompiledFunction::new("solix::core::ConditionVariable::notify_one", 0, 1, 1);
        cv_notify
            .instructions
            .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));
        let mut cv_dtor = CompiledFunction::new("solix::core::ConditionVariable::@dtor", 0, 1, 1);
        cv_dtor
            .instructions
            .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

        dep.functions.push(dep_entry);
        dep.functions.push(cv_wait);
        dep.functions.push(cv_notify);
        dep.functions.push(cv_dtor);

        let mut program = BinaryProgram::new();
        let mut local_cv = CompiledClass::new("solix::core::ConditionVariable", 1, None, 16);
        local_cv.field_types = vec![(8, 7)];
        local_cv.vtable = vec![u32::MAX, u32::MAX];
        program.classes.push(local_cv);

        let mut local_thread = CompiledClass::new("solix::core::Thread", 2, None, 68);
        local_thread.field_types = vec![(8, 7), (16, 11), (20, 7)];
        program.classes.push(local_thread);

        let ext_idx = program
            .constant_pool
            .add_string("dep_use_core")
            .expect("add dep_use_core");
        let mut main_fn = CompiledFunction::new("Main::main", 0, 0, 1);
        main_fn.instructions.push(Instruction::format_call(
            OpCode::CallExtern,
            0,
            ext_idx,
            0,
            0,
        ));
        main_fn
            .instructions
            .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));
        program.functions.push(main_fn);
        program.entry_point = Some("Main::main".to_string());
        program.entry_point_id = Some(0);

        apply_reachability_and_static_linking(&mut program, &[dep], true)
            .expect("linking canonical core stubs must succeed");

        let merged_cv = program
            .classes
            .iter()
            .find(|cls| cls.symbol == "solix::core::ConditionVariable")
            .expect("ConditionVariable present");
        assert_eq!(merged_cv.vtable_id, 1, "matching layout must deduplicate");
        assert_eq!(merged_cv.vtable.len(), 2);
        assert!(
            merged_cv
                .vtable
                .iter()
                .all(|&id| id != u32::MAX && (id as usize) < program.functions.len()),
            "ConditionVariable stub vtable slots must be backfilled: {:?}",
            merged_cv.vtable
        );
        assert!(
            merged_cv.destructor_id.is_some_and(|id| id != u32::MAX),
            "ConditionVariable missing destructor must be backfilled"
        );

        let thread_classes: Vec<_> = program
            .classes
            .iter()
            .filter(|cls| cls.symbol == "solix::core::Thread")
            .collect();
        assert_eq!(
            thread_classes.len(),
            2,
            "layout-mismatched 68B vs 72B Thread must NOT be deduplicated together"
        );
    }
}
