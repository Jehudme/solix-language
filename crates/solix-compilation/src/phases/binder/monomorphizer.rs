//! On-the-fly generic template monomorphization and AST synthesis engine.

#![forbid(unsafe_code)]

use crate::BindingError;
use crate::phases::binder::layout::ClassLayout;
use crate::phases::binder::symbols::{SymbolEntry, SymbolId, SymbolTable};
use crate::phases::binder::type_resolver::resolve_type_annotation;
use crate::phases::parser::statements::declarations::{ClassDeclaration, ClassMember, Modifier};
use crate::phases::parser::statements::types::TypeAnnotation;
use crate::phases::parser::statements::{Expression, LambdaBody, Statement};
use solix_common::{PrimitiveKind, Type};
use std::collections::{HashMap, HashSet};

/// Checks whether `concrete_type` satisfies one of the compiler-enforced prelude marker bounds
/// (`solix.core.PrimitiveNumber`, `solix.core.PrimitiveArray`, `solix.core.PrimitiveNumberArray`).
#[must_use]
pub(crate) fn satisfies_builtin_marker_bound(concrete_type: &Type, bound_type: &Type) -> bool {
    let symbol_name = match bound_type.unwrap_alias() {
        Type::Class { symbol_name, .. } | Type::Unresolved(symbol_name) => symbol_name.as_str(),
        _ => return false,
    };
    let normalized = symbol_name.replace('.', "::");
    let unwrapped = concrete_type.unwrap_alias();
    let is_primitive_number = |candidate: &Type| {
        matches!(
            candidate,
            Type::Primitive(
                PrimitiveKind::Int8
                    | PrimitiveKind::Int16
                    | PrimitiveKind::Int32
                    | PrimitiveKind::Int64
                    | PrimitiveKind::UInt8
                    | PrimitiveKind::UInt16
                    | PrimitiveKind::UInt32
                    | PrimitiveKind::UInt64
                    | PrimitiveKind::Float32
                    | PrimitiveKind::Float64
            )
        )
    };
    match normalized.as_str() {
        "PrimitiveNumber" | "solix::core::PrimitiveNumber" => is_primitive_number(unwrapped),
        "PrimitiveArray" | "solix::core::PrimitiveArray" => matches!(unwrapped, Type::Array { .. }),
        "PrimitiveNumberArray" | "solix::core::PrimitiveNumberArray" => matches!(
            unwrapped,
            Type::Array { element_type, .. } if is_primitive_number(element_type.unwrap_alias())
        ),
        _ => false,
    }
}

/// Registered AST blueprint for a generic type or method.
#[derive(Debug, Clone)]
pub struct GenericBlueprint {
    /// Source file ID where the blueprint was declared.
    pub source_id: u16,
    /// Package prefix where the blueprint was declared.
    pub package_prefix: String,
    /// Unqualified blueprint name (e.g., `"MasterContainer"`).
    pub name: String,
    /// Fully qualified blueprint name (e.g., `"solix.tests.master.MasterContainer"`).
    pub fully_qualified_name: String,
    /// Declared generic parameter names (e.g., `["K", "V"]`).
    pub parameter_names: Vec<String>,
    /// The original AST class declaration.
    pub class_ast: ClassDeclaration,
}

/// Registry storing generic blueprints and tracking instantiated concrete classes.
#[derive(Debug, Clone, Default)]
pub struct GenericBlueprintRegistry {
    /// Blueprints indexed by fully qualified name (e.g., `"solix.tests.master.MasterContainer"`).
    pub blueprints: HashMap<String, GenericBlueprint>,
    /// Unique blueprints indexed by simple class name when not declared in multiple namespaces.
    pub simple_blueprints: HashMap<String, GenericBlueprint>,
    /// Set of simple class names declared in multiple namespaces (ambiguous).
    pub ambiguous_simple_names: HashSet<String>,
    /// Instantiated monomorphized class symbol IDs indexed by mangled name.
    pub instantiated_classes: HashMap<String, SymbolId>,
    /// Instantiated monomorphized class ASTs synthesized at compile time.
    pub monomorphized_asts: Vec<ClassDeclaration>,
    /// Concrete generic parameter substitutions keyed by monomorphized class symbol ID.
    pub monomorphized_substitutions: HashMap<SymbolId, HashMap<String, Type>>,
    /// Current instantiation recursion depth to prevent compiler stack overflow.
    pub current_instantiation_depth: usize,
}

impl GenericBlueprintRegistry {
    /// Registers a new generic class blueprint.
    pub fn register_blueprint(&mut self, blueprint: GenericBlueprint) {
        let fully_qualified = blueprint.fully_qualified_name.clone();
        let dot_qualified = fully_qualified.replace("::", ".");
        let colon_qualified = fully_qualified.replace('.', "::");

        self.blueprints.insert(fully_qualified, blueprint.clone());
        self.blueprints.insert(dot_qualified, blueprint.clone());
        self.blueprints.insert(colon_qualified, blueprint.clone());

        if self.ambiguous_simple_names.contains(&blueprint.name) {
            // Already identified as ambiguous across namespaces.
        } else if let Some(existing_blueprint) = self.simple_blueprints.get(&blueprint.name) {
            if existing_blueprint.fully_qualified_name != blueprint.fully_qualified_name {
                self.simple_blueprints.remove(&blueprint.name);
                self.ambiguous_simple_names.insert(blueprint.name.clone());
            }
        } else {
            self.simple_blueprints
                .insert(blueprint.name.clone(), blueprint);
        }
    }

    /// Checks if a blueprint exists for the given name.
    #[must_use]
    pub fn has_blueprint(&self, name: &str) -> bool {
        self.blueprints.contains_key(name)
            || self.blueprints.contains_key(&name.replace("::", "."))
            || self.blueprints.contains_key(&name.replace('.', "::"))
            || self.simple_blueprints.contains_key(name)
    }

    /// Mangles a generic template name with its concrete type arguments.
    ///
    /// Example: `("solix.collections.List", [int32])` -> `"solix.collections.List<int32>"`
    #[must_use]
    pub fn mangle_name(base_name: &str, type_arguments: &[Type]) -> String {
        let mut mangled = String::with_capacity(base_name.len() + 16);
        mangled.push_str(base_name);
        mangled.push('<');
        for (index, argument) in type_arguments.iter().enumerate() {
            if index > 0 {
                mangled.push_str(", ");
            }
            mangled.push_str(&argument.to_string());
        }
        mangled.push('>');
        mangled
    }

    /// Monomorphizes a generic class blueprint on the fly for the specified concrete type arguments.
    ///
    /// # Errors
    /// Returns [`BindingError`] if arity mismatches or blueprint is unknown.
    pub fn monomorphize_class(
        &mut self,
        base_name: &str,
        type_arguments: &[Type],
        symbol_table: &mut SymbolTable,
        layouts: &mut HashMap<SymbolId, ClassLayout>,
        source_texts: &[String],
        next_vtable_id: &mut u32,
    ) -> Result<SymbolId, Vec<BindingError>> {
        let mangled_name = Self::mangle_name(base_name, type_arguments);
        let dot_mangled = mangled_name.replace("::", ".");
        let colon_mangled = mangled_name.replace('.', "::");

        // Check if already monomorphized
        if let Some(&existing_id) = self
            .instantiated_classes
            .get(&mangled_name)
            .or_else(|| self.instantiated_classes.get(&dot_mangled))
            .or_else(|| self.instantiated_classes.get(&colon_mangled))
        {
            return Ok(existing_id);
        }

        const MAXIMUM_GENERIC_INSTANTIATION_DEPTH: usize = 64;
        if self.current_instantiation_depth >= MAXIMUM_GENERIC_INSTANTIATION_DEPTH {
            return Err(vec![BindingError::GenericInstantiationDepthExceeded {
                class_name: mangled_name,
                maximum_depth: MAXIMUM_GENERIC_INSTANTIATION_DEPTH,
                span: miette::SourceSpan::new(0.into(), 0),
            }]);
        }

        self.current_instantiation_depth += 1;
        let monomorphize_result = self.monomorphize_class_inner(
            base_name,
            type_arguments,
            symbol_table,
            layouts,
            source_texts,
            next_vtable_id,
        );
        self.current_instantiation_depth -= 1;
        monomorphize_result
    }

    fn monomorphize_class_inner(
        &mut self,
        base_name: &str,
        type_arguments: &[Type],
        symbol_table: &mut SymbolTable,
        layouts: &mut HashMap<SymbolId, ClassLayout>,
        source_texts: &[String],
        next_vtable_id: &mut u32,
    ) -> Result<SymbolId, Vec<BindingError>> {
        let mangled_name = Self::mangle_name(base_name, type_arguments);
        let dot_mangled = mangled_name.replace("::", ".");
        let colon_mangled = mangled_name.replace('.', "::");

        // Check if already monomorphized
        if let Some(&existing_id) = self
            .instantiated_classes
            .get(&mangled_name)
            .or_else(|| self.instantiated_classes.get(&dot_mangled))
            .or_else(|| self.instantiated_classes.get(&colon_mangled))
        {
            return Ok(existing_id);
        }

        let simple_base = base_name.rsplit(['.', ':']).next().unwrap_or(base_name);
        let blueprint = self
            .blueprints
            .get(base_name)
            .or_else(|| {
                let dot_name = base_name.replace("::", ".");
                self.blueprints.get(&dot_name)
            })
            .or_else(|| {
                let colon_name = base_name.replace('.', "::");
                self.blueprints.get(&colon_name)
            })
            .or_else(|| self.simple_blueprints.get(simple_base))
            .cloned()
            .ok_or_else(|| {
                vec![BindingError::UndefinedSymbol {
                    symbol_name: base_name.to_string(),
                    span: miette::SourceSpan::new(0.into(), 0),
                }]
            })?;

        let fqn_mangled = Self::mangle_name(&blueprint.fully_qualified_name, type_arguments);
        let fqn_dot = fqn_mangled.replace("::", ".");
        let fqn_colon = fqn_mangled.replace('.', "::");

        if let Some(&existing_id) = self
            .instantiated_classes
            .get(&fqn_mangled)
            .or_else(|| self.instantiated_classes.get(&fqn_dot))
            .or_else(|| self.instantiated_classes.get(&fqn_colon))
        {
            return Ok(existing_id);
        }

        if blueprint.parameter_names.len() != type_arguments.len() {
            return Err(vec![BindingError::GenericArityMismatch {
                template_name: base_name.to_string(),
                expected: blueprint.parameter_names.len(),
                found: type_arguments.len(),
                span: blueprint.class_ast.span.to_source_span(),
            }]);
        }

        let mut constraint_errors = Vec::new();
        for (generic_param, concrete_type) in blueprint
            .class_ast
            .generic_params
            .iter()
            .zip(type_arguments)
        {
            for bound_annot in &generic_param.bounds {
                let bound_type = crate::phases::binder::type_resolver::resolve_type_annotation(
                    blueprint.source_id,
                    &source_texts[blueprint.source_id as usize],
                    bound_annot,
                    symbol_table,
                );
                let satisfies = satisfies_builtin_marker_bound(concrete_type, &bound_type)
                    || concrete_type == &bound_type
                    || concrete_type.is_assignable_to(&bound_type, &|src_name, tgt_name| {
                        let find_layout = |name: &str| {
                            symbol_table
                                .resolve_symbol(blueprint.source_id, name)
                                .and_then(|sym_id| layouts.get(&sym_id))
                                .or_else(|| {
                                    let normalized = name.replace('.', "::");
                                    layouts.values().find(|layout| {
                                        layout.class_name == name
                                            || layout.class_name == normalized
                                            || layout.class_name.rsplit("::").next() == Some(name)
                                    })
                                })
                        };
                        let Some(src_layout) = find_layout(src_name) else {
                            return false;
                        };
                        if src_layout.itable_methods.contains_key(tgt_name) {
                            return true;
                        }
                        if let Some(tgt_layout) = find_layout(tgt_name) {
                            let target_vtable_id = tgt_layout.vtable_id;
                            let mut current_vtable_id = Some(src_layout.vtable_id);
                            let mut steps = 0usize;
                            while let Some(vtable_id) = current_vtable_id {
                                if vtable_id == target_vtable_id {
                                    return true;
                                }
                                steps += 1;
                                if steps > layouts.len() {
                                    break;
                                }
                                current_vtable_id = layouts
                                    .values()
                                    .find(|candidate| candidate.vtable_id == vtable_id)
                                    .and_then(|candidate| candidate.base_vtable_id);
                            }
                        }
                        false
                    });
                if !satisfies && bound_type != Type::Error {
                    let param_name = if generic_param.name_span.end as usize
                        <= source_texts[blueprint.source_id as usize].len()
                    {
                        &source_texts[blueprint.source_id as usize][generic_param.name_span.start
                            as usize
                            ..generic_param.name_span.end as usize]
                    } else {
                        "T"
                    };
                    constraint_errors.push(BindingError::GenericTypeConstraintViolation {
                        type_param: param_name.to_string(),
                        expected: bound_type.to_string(),
                        actual: concrete_type.to_string(),
                        span: generic_param.span.to_source_span(),
                    });
                }
            }
        }
        if !constraint_errors.is_empty() {
            return Err(constraint_errors);
        }

        // Build substitution map: "T" -> Type
        let mut substitutions = HashMap::new();
        for (param_name, concrete_type) in
            blueprint.parameter_names.iter().zip(type_arguments.iter())
        {
            substitutions.insert(param_name.clone(), concrete_type.clone());
        }

        // Clone and substitute the class AST
        let mut monomorphized_ast = blueprint.class_ast.clone();
        monomorphized_ast.generic_params.clear();
        monomorphized_ast
            .modifiers
            .retain(|modifier| *modifier != Modifier::Extern);
        for member in &mut monomorphized_ast.members {
            match member {
                ClassMember::Method(method_decl) => {
                    method_decl
                        .modifiers
                        .retain(|modifier| *modifier != Modifier::Extern);
                }
                ClassMember::Constructor(constructor_decl) => {
                    constructor_decl
                        .modifiers
                        .retain(|modifier| *modifier != Modifier::Extern);
                }
                ClassMember::Operator(operator_decl) => {
                    operator_decl
                        .modifiers
                        .retain(|modifier| *modifier != Modifier::Extern);
                }
                _ => {}
            }
        }

        let resolved_parent_symbol =
            blueprint
                .class_ast
                .super_class
                .as_ref()
                .and_then(|super_annot| {
                    let source_text = source_texts
                        .get(blueprint.source_id as usize)
                        .map(|text| text.as_str())
                        .unwrap_or("");
                    let super_type = resolve_type_annotation_with_subs(
                        blueprint.source_id,
                        source_text,
                        super_annot,
                        symbol_table,
                        &substitutions,
                    );
                    if let Type::Class {
                        ref symbol_name,
                        ref type_arguments,
                    } = super_type
                    {
                        if type_arguments.is_empty() {
                            symbol_table.resolve_symbol(blueprint.source_id, symbol_name)
                        } else {
                            let super_mangled = Self::mangle_name(symbol_name, type_arguments);
                            self.instantiated_classes
                                .get(&super_mangled)
                                .copied()
                                .or_else(|| {
                                    if type_arguments.iter().all(|arg| {
                                        !matches!(
                                            arg,
                                            Type::GenericParameter { .. } | Type::Unresolved(_)
                                        )
                                    }) {
                                        match self.monomorphize_class(
                                            symbol_name,
                                            type_arguments,
                                            symbol_table,
                                            layouts,
                                            source_texts,
                                            next_vtable_id,
                                        ) {
                                            Ok(id) => Some(id),
                                            Err(err) => {
                                                tracing::warn!(
                                                    superclass = symbol_name,
                                                    error = ?err,
                                                    "Superclass monomorphization failed"
                                                );
                                                None
                                            }
                                        }
                                    } else {
                                        None
                                    }
                                })
                                .or_else(|| {
                                    symbol_table.resolve_symbol(blueprint.source_id, &super_mangled)
                                })
                                .or_else(|| {
                                    symbol_table.resolve_symbol(blueprint.source_id, symbol_name)
                                })
                        }
                    } else {
                        None
                    }
                });

        // Register class symbol
        let class_symbol_entry = SymbolEntry {
            id: SymbolId(0),
            name: mangled_name.clone(),
            fully_qualified_name: mangled_name.clone(),
            source_id: blueprint.source_id,
            span: monomorphized_ast.span,
            modifiers: monomorphized_ast.modifiers.clone(),
            symbol_type: Type::Class {
                symbol_name: blueprint.fully_qualified_name.replace('.', "::"),
                type_arguments: type_arguments.to_vec(),
            },
            parent_symbol: resolved_parent_symbol,
            members: Vec::new(),
            is_static: false,
            is_const: false,
            slot_index: None,
            parameter_names: Vec::new(),
        };

        let class_symbol_id = symbol_table.insert_symbol(class_symbol_entry);
        self.instantiated_classes
            .insert(mangled_name.clone(), class_symbol_id);
        self.instantiated_classes
            .insert(dot_mangled, class_symbol_id);
        self.instantiated_classes
            .insert(colon_mangled, class_symbol_id);
        self.instantiated_classes
            .insert(fqn_mangled.clone(), class_symbol_id);
        self.instantiated_classes.insert(fqn_dot, class_symbol_id);
        self.instantiated_classes.insert(fqn_colon, class_symbol_id);
        if !self.ambiguous_simple_names.contains(&blueprint.name) {
            let simple_mangled = Self::mangle_name(&blueprint.name, type_arguments);
            self.instantiated_classes
                .insert(simple_mangled, class_symbol_id);
        }

        let current_vtable_id = *next_vtable_id;
        *next_vtable_id += 1;

        let mut class_layout =
            ClassLayout::new(class_symbol_id, mangled_name.clone(), current_vtable_id);
        let mut current_field_offset = 8usize; // After 8-byte vtable pointer / header
        if let Some(super_id) = resolved_parent_symbol
            && let Some(super_layout) = layouts.get(&super_id).cloned()
        {
            class_layout.base_vtable_id = Some(super_layout.vtable_id);
            class_layout.field_offsets = super_layout.field_offsets;
            class_layout.field_types = super_layout.field_types;
            class_layout.reference_field_offsets = super_layout.reference_field_offsets;
            class_layout.weak_field_offsets = super_layout.weak_field_offsets;
            class_layout.vtable_methods = super_layout.vtable_methods;
            class_layout.method_slots = super_layout.method_slots;
            class_layout.itable_methods = super_layout.itable_methods;
            current_field_offset = super_layout.instance_size_bytes.max(8);
        }
        let mut child_symbol_ids = Vec::new();

        let source_text = source_texts
            .get(blueprint.source_id as usize)
            .map(|text| text.as_str())
            .unwrap_or("");

        // Process members
        for member in &mut monomorphized_ast.members {
            match member {
                ClassMember::Field(field_decl) => {
                    let field_name = if field_decl.name_span.end as usize <= source_text.len() {
                        &source_text
                            [field_decl.name_span.start as usize..field_decl.name_span.end as usize]
                    } else {
                        "field"
                    };

                    let field_type = resolve_type_annotation_with_subs(
                        blueprint.source_id,
                        source_text,
                        &field_decl.field_type,
                        symbol_table,
                        &substitutions,
                    );

                    let is_static = field_decl.modifiers.contains(&Modifier::Static);
                    if !is_static {
                        let unwrapped_field_type = field_type.unwrap_alias();
                        let is_gc_managed_ref = unwrapped_field_type.is_gc_managed_reference_type();
                        let field_size = match unwrapped_field_type {
                            Type::Primitive(prim) => prim.byte_size(),
                            Type::Enum { .. } => 4,
                            _ => 8,
                        };
                        let field_align = field_size.clamp(4, 8);
                        current_field_offset =
                            (current_field_offset + field_align - 1) & !(field_align - 1);

                        class_layout
                            .field_offsets
                            .insert(field_name.to_string(), current_field_offset);
                        if field_decl.modifiers.contains(&Modifier::Weak) {
                            class_layout.weak_field_offsets.push(current_field_offset);
                        } else if is_gc_managed_ref {
                            class_layout
                                .reference_field_offsets
                                .push(current_field_offset);
                        }

                        let field_type_tag: u8 = match unwrapped_field_type {
                            Type::Primitive(prim) => match prim {
                                PrimitiveKind::Int8 => 1,
                                PrimitiveKind::UInt8 | PrimitiveKind::Char => 2,
                                PrimitiveKind::Int16 => 3,
                                PrimitiveKind::UInt16 => 4,
                                PrimitiveKind::Int32 => 5,
                                PrimitiveKind::UInt32 => 6,
                                PrimitiveKind::Int64 => 7,
                                PrimitiveKind::UInt64 => 8,
                                PrimitiveKind::Float32 => 9,
                                PrimitiveKind::Float64 => 10,
                                PrimitiveKind::Bool => 11,
                                PrimitiveKind::TuplePrimitive => 12,
                                PrimitiveKind::Void => 0,
                            },
                            Type::Enum { .. } => 5,
                            _ => 12,
                        };
                        class_layout
                            .field_types
                            .insert(current_field_offset, field_type_tag);

                        current_field_offset += field_size.max(4); // 4-byte or 8-byte alignment
                    }

                    let field_symbol = SymbolEntry {
                        id: SymbolId(0),
                        name: field_name.to_string(),
                        fully_qualified_name: format!("{mangled_name}::{field_name}"),
                        source_id: blueprint.source_id,
                        span: field_decl.span,
                        modifiers: field_decl.modifiers.clone(),
                        symbol_type: field_type,
                        parent_symbol: Some(class_symbol_id),
                        members: Vec::new(),
                        is_static,
                        is_const: field_decl.modifiers.contains(&Modifier::Const),
                        slot_index: None,
                        parameter_names: Vec::new(),
                    };
                    let field_id = symbol_table.insert_symbol(field_symbol);
                    child_symbol_ids.push(field_id);
                    field_decl.resolved_symbol_id = Some(field_id.0);
                }
                ClassMember::Method(method_decl) => {
                    let method_name = source_text
                        .get(
                            method_decl.name_span.start as usize
                                ..method_decl.name_span.end as usize,
                        )
                        .unwrap_or("method");

                    let return_type = resolve_type_annotation_with_subs(
                        blueprint.source_id,
                        source_text,
                        &method_decl.return_type,
                        symbol_table,
                        &substitutions,
                    );

                    let parameter_types: Vec<Type> = method_decl
                        .parameters
                        .iter()
                        .map(|parameter| {
                            resolve_type_annotation_with_subs(
                                blueprint.source_id,
                                source_text,
                                &parameter.param_type,
                                symbol_table,
                                &substitutions,
                            )
                        })
                        .collect();

                    let param_sig = parameter_types
                        .iter()
                        .map(|param_type| param_type.to_string())
                        .collect::<Vec<_>>()
                        .join(",");
                    let parameter_names: Vec<String> = method_decl
                        .parameters
                        .iter()
                        .map(|parameter| {
                            let span = parameter.name_span;
                            source_text
                                .get(span.start as usize..span.end as usize)
                                .unwrap_or("")
                                .to_string()
                        })
                        .collect();
                    let method_symbol = SymbolEntry {
                        id: SymbolId(0),
                        name: method_name.to_string(),
                        fully_qualified_name: format!("{mangled_name}::{method_name}({param_sig})"),
                        source_id: blueprint.source_id,
                        span: method_decl.span,
                        modifiers: method_decl.modifiers.clone(),
                        symbol_type: Type::FunctionPointer {
                            return_type: Box::new(return_type),
                            parameter_types: parameter_types.clone(),
                        },
                        parent_symbol: Some(class_symbol_id),
                        members: Vec::new(),
                        is_static: method_decl.modifiers.contains(&Modifier::Static),
                        is_const: false,
                        slot_index: None,
                        parameter_names,
                    };
                    let method_id = symbol_table.insert_symbol(method_symbol);
                    child_symbol_ids.push(method_id);
                    method_decl.resolved_symbol_id = Some(method_id.0);

                    if !method_decl.modifiers.contains(&Modifier::Static) {
                        let sig_key = format!(
                            "{method_name}({})",
                            parameter_types
                                .iter()
                                .map(ToString::to_string)
                                .collect::<Vec<_>>()
                                .join(",")
                        );
                        let arity_key = format!("{method_name}/{}", parameter_types.len());
                        let slot_idx = if let Some(&existing_slot) =
                            class_layout.method_slots.get(&sig_key)
                        {
                            class_layout.vtable_methods[existing_slot] = method_id;
                            existing_slot
                        } else {
                            let new_slot = class_layout.vtable_methods.len();
                            class_layout.vtable_methods.push(method_id);
                            new_slot
                        };
                        class_layout.method_slots.insert(sig_key, slot_idx);
                        class_layout
                            .method_slots
                            .entry(arity_key)
                            .or_insert(slot_idx);
                        class_layout
                            .method_slots
                            .entry(method_name.to_string())
                            .or_insert(slot_idx);
                    }
                }
                ClassMember::Constructor(constructor_decl) => {
                    let parameter_types: Vec<Type> = constructor_decl
                        .parameters
                        .iter()
                        .map(|parameter| {
                            resolve_type_annotation_with_subs(
                                blueprint.source_id,
                                source_text,
                                &parameter.param_type,
                                symbol_table,
                                &substitutions,
                            )
                        })
                        .collect();
                    let param_sig = parameter_types
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(",");
                    let parameter_names: Vec<String> = constructor_decl
                        .parameters
                        .iter()
                        .map(|parameter| {
                            let span = parameter.name_span;
                            source_text
                                .get(span.start as usize..span.end as usize)
                                .unwrap_or("")
                                .to_string()
                        })
                        .collect();
                    let fully_qualified_ctor = if param_sig.is_empty() {
                        format!("{mangled_name}::{}", solix_common::CTOR_SYMBOL)
                    } else {
                        format!("{mangled_name}::{}({param_sig})", solix_common::CTOR_SYMBOL)
                    };
                    let constructor_symbol = SymbolEntry {
                        id: SymbolId(0),
                        name: solix_common::CTOR_SYMBOL.to_string(),
                        fully_qualified_name: fully_qualified_ctor,
                        source_id: blueprint.source_id,
                        span: constructor_decl.span,
                        modifiers: constructor_decl.modifiers.clone(),
                        symbol_type: Type::FunctionPointer {
                            parameter_types,
                            return_type: Box::new(Type::Primitive(PrimitiveKind::Void)),
                        },
                        parent_symbol: Some(class_symbol_id),
                        members: Vec::new(),
                        is_static: false,
                        is_const: false,
                        slot_index: None,
                        parameter_names,
                    };
                    let constructor_id = symbol_table.insert_symbol(constructor_symbol);
                    child_symbol_ids.push(constructor_id);
                }
                ClassMember::Destructor(destructor_decl) => {
                    let destructor_symbol = SymbolEntry {
                        id: SymbolId(0),
                        name: solix_common::DTOR_SYMBOL.to_string(),
                        fully_qualified_name: format!(
                            "{mangled_name}::{}",
                            solix_common::DTOR_SYMBOL
                        ),
                        source_id: blueprint.source_id,
                        span: destructor_decl.span,
                        modifiers: Vec::new(),
                        symbol_type: Type::Primitive(PrimitiveKind::Void),
                        parent_symbol: Some(class_symbol_id),
                        members: Vec::new(),
                        is_static: false,
                        is_const: false,
                        slot_index: None,
                        parameter_names: Vec::new(),
                    };
                    let destructor_id = symbol_table.insert_symbol(destructor_symbol);
                    child_symbol_ids.push(destructor_id);
                }
                ClassMember::Operator(operator_decl) => {
                    let return_type = resolve_type_annotation_with_subs(
                        blueprint.source_id,
                        source_text,
                        &operator_decl.return_type,
                        symbol_table,
                        &substitutions,
                    );
                    let parameter_types: Vec<Type> = operator_decl
                        .parameters
                        .iter()
                        .map(|parameter| {
                            resolve_type_annotation_with_subs(
                                blueprint.source_id,
                                source_text,
                                &parameter.param_type,
                                symbol_table,
                                &substitutions,
                            )
                        })
                        .collect();
                    let param_sig = parameter_types
                        .iter()
                        .map(|param_type| param_type.to_string())
                        .collect::<Vec<_>>()
                        .join(",");
                    let parameter_names: Vec<String> = operator_decl
                        .parameters
                        .iter()
                        .map(|parameter| {
                            let span = parameter.name_span;
                            source_text
                                .get(span.start as usize..span.end as usize)
                                .unwrap_or("")
                                .to_string()
                        })
                        .collect();
                    let op_name =
                        solix_common::op_member_name(operator_decl.operator_token.as_static_str());
                    let operator_symbol = SymbolEntry {
                        id: SymbolId(0),
                        name: op_name.clone(),
                        fully_qualified_name: format!("{mangled_name}::{op_name}({param_sig})"),
                        source_id: blueprint.source_id,
                        span: operator_decl.span,
                        modifiers: operator_decl.modifiers.clone(),
                        symbol_type: Type::FunctionPointer {
                            return_type: Box::new(return_type),
                            parameter_types: parameter_types.clone(),
                        },
                        parent_symbol: Some(class_symbol_id),
                        members: Vec::new(),
                        is_static: false,
                        is_const: false,
                        slot_index: None,
                        parameter_names,
                    };
                    let operator_id = symbol_table.insert_symbol(operator_symbol);
                    child_symbol_ids.push(operator_id);

                    let sig_key = format!("{op_name}({param_sig})");
                    let arity_key = format!("{op_name}/{}", parameter_types.len());
                    let slot_idx = if let Some(&existing_slot) =
                        class_layout.method_slots.get(&sig_key)
                    {
                        class_layout.vtable_methods[existing_slot] = operator_id;
                        existing_slot
                    } else {
                        let new_slot = class_layout.vtable_methods.len();
                        class_layout.vtable_methods.push(operator_id);
                        new_slot
                    };
                    class_layout.method_slots.insert(sig_key, slot_idx);
                    class_layout
                        .method_slots
                        .entry(arity_key)
                        .or_insert(slot_idx);
                    class_layout
                        .method_slots
                        .entry(op_name)
                        .or_insert(slot_idx);
                }
                ClassMember::Enum(_) | ClassMember::Class(_) | ClassMember::Interface(_) => {}
            }
        }

        // Register implemented interfaces (and their super-interface chain) in exact interface slot order.
        for iface_annotation in &monomorphized_ast.interfaces {
            let resolved_iface = resolve_type_annotation_with_subs(
                blueprint.source_id,
                source_text,
                iface_annotation,
                symbol_table,
                &substitutions,
            );
            if let Type::Interface {
                ref symbol_name, ..
            } = resolved_iface
            {
                let simple_root = symbol_name
                    .rsplit(['.', ':'])
                    .next()
                    .unwrap_or(symbol_name)
                    .to_string();
                let mut cur_iface_opt = symbol_table
                    .resolve_symbol(blueprint.source_id, symbol_name)
                    .or_else(|| symbol_table.resolve_symbol(blueprint.source_id, &simple_root));
                let mut visited_iface_ids = HashSet::new();
                while let Some(iface_sym_id) = cur_iface_opt {
                    if !visited_iface_ids.insert(iface_sym_id) {
                        break;
                    }
                    let iface_full_name = symbol_table
                        .get_symbol(iface_sym_id)
                        .map(|sym| sym.name.clone())
                        .unwrap_or_else(|| symbol_name.clone());
                    let iface_simple = iface_full_name
                        .rsplit(['.', ':'])
                        .next()
                        .unwrap_or(&iface_full_name)
                        .to_string();
                    let iface_methods = if let Some(iface_layout) = layouts.get(&iface_sym_id) {
                        let slot_count = iface_layout
                            .method_slots
                            .values()
                            .copied()
                            .max()
                            .map_or(0, |max_slot| max_slot + 1);
                        let mut ordered = Vec::with_capacity(slot_count);
                        for slot_idx in 0..slot_count {
                            let mut keys_for_slot: Vec<&String> = iface_layout
                                .method_slots
                                .iter()
                                .filter_map(|(key, &slot_val)| {
                                    (slot_val == slot_idx).then_some(key)
                                })
                                .collect();
                            // Prefer signature keys `(params)` over `/arity` over bare name.
                            keys_for_slot.sort_by_key(|key| {
                                if key.contains('(') {
                                    0
                                } else if key.contains('/') {
                                    1
                                } else {
                                    2
                                }
                            });
                            let resolved_cls_sym = keys_for_slot
                                .iter()
                                .find_map(|key| class_layout.method_slots.get(*key).copied())
                                .and_then(|cls_slot| {
                                    class_layout.vtable_methods.get(cls_slot).copied()
                                })
                                .unwrap_or_else(|| {
                                    tracing::warn!(
                                        interface = %iface_full_name,
                                        slot = slot_idx,
                                        "Missing interface method implementation in monomorphized class"
                                    );
                                    SymbolId(u32::MAX)
                                });
                            ordered.push(resolved_cls_sym);
                        }
                        ordered
                    } else {
                        class_layout.vtable_methods.clone()
                    };
                    class_layout
                        .itable_methods
                        .insert(iface_full_name, iface_methods.clone());
                    class_layout
                        .itable_methods
                        .insert(iface_simple, iface_methods);
                    cur_iface_opt = symbol_table
                        .get_symbol(iface_sym_id)
                        .and_then(|sym| sym.parent_symbol);
                }
            }
        }

        class_layout.instance_size_bytes = current_field_offset;
        layouts.insert(class_symbol_id, class_layout);

        if let Some(class_entry) = symbol_table.get_symbol_mut(class_symbol_id) {
            class_entry.members = child_symbol_ids;
        }

        monomorphized_ast.resolved_symbol_id = Some(class_symbol_id.0);
        self.monomorphized_substitutions
            .insert(class_symbol_id, substitutions.clone());
        self.monomorphized_asts.push(monomorphized_ast);

        let mut collected_annotations = Vec::new();
        collect_type_annotations_from_class(&blueprint.class_ast, &mut collected_annotations);

        for type_annotation in collected_annotations {
            let resolved_type = resolve_type_annotation_with_subs(
                blueprint.source_id,
                source_text,
                &type_annotation,
                symbol_table,
                &substitutions,
            );
            let mut dependent_instantiations = Vec::new();
            extract_concrete_generic_instantiations(&resolved_type, &mut dependent_instantiations);
            for (dependent_name, dependent_arguments) in dependent_instantiations {
                let simple_dep_name = dependent_name
                    .rsplit(['.', ':'])
                    .next()
                    .unwrap_or(&dependent_name);
                if self.blueprints.contains_key(&dependent_name)
                    || self.blueprints.contains_key(simple_dep_name)
                {
                    self.monomorphize_class(
                        &dependent_name,
                        &dependent_arguments,
                        symbol_table,
                        layouts,
                        source_texts,
                        next_vtable_id,
                    )?;
                }
            }
        }

        Ok(class_symbol_id)
    }
}

/// Helper that resolves a [`TypeAnnotation`] while substituting generic parameter names with concrete types.
#[must_use]
pub fn resolve_type_annotation_with_subs(
    source_id: u16,
    source_text: &str,
    annotation: &TypeAnnotation,
    symbol_table: &SymbolTable,
    substitutions: &HashMap<String, Type>,
) -> Type {
    fn substitute(ty: Type, substitutions: &HashMap<String, Type>) -> Type {
        match ty {
            Type::GenericParameter { name, .. } | Type::Unresolved(name) => substitutions
                .get(&name)
                .cloned()
                .unwrap_or(Type::Unresolved(name)),
            Type::Class {
                symbol_name,
                type_arguments,
            } => Type::Class {
                symbol_name,
                type_arguments: type_arguments
                    .into_iter()
                    .map(|arg| substitute(arg, substitutions))
                    .collect(),
            },
            Type::Interface {
                symbol_name,
                type_arguments,
            } => Type::Interface {
                symbol_name,
                type_arguments: type_arguments
                    .into_iter()
                    .map(|arg| substitute(arg, substitutions))
                    .collect(),
            },
            Type::Array {
                element_type,
                depth,
            } => match substitute(*element_type, substitutions) {
                Type::Array {
                    element_type: inner_element,
                    depth: inner_depth,
                } => Type::Array {
                    element_type: inner_element,
                    depth: depth + inner_depth,
                },
                substituted_element => Type::Array {
                    element_type: Box::new(substituted_element),
                    depth,
                },
            },
            Type::Tuple(elements) => Type::Tuple(
                elements
                    .into_iter()
                    .map(|element| substitute(element, substitutions))
                    .collect(),
            ),
            Type::FunctionPointer {
                return_type,
                parameter_types,
            } => Type::FunctionPointer {
                return_type: Box::new(substitute(*return_type, substitutions)),
                parameter_types: parameter_types
                    .into_iter()
                    .map(|parameter| substitute(parameter, substitutions))
                    .collect(),
            },
            Type::Alias {
                alias_name,
                target_type,
            } => Type::Alias {
                alias_name,
                target_type: Box::new(substitute(*target_type, substitutions)),
            },
            other => other,
        }
    }

    let resolved = resolve_type_annotation(source_id, source_text, annotation, symbol_table);
    substitute(resolved, substitutions)
}

fn collect_type_annotations_from_class(
    class_decl: &ClassDeclaration,
    collected_annotations: &mut Vec<TypeAnnotation>,
) {
    collected_annotations.extend(class_decl.interfaces.clone());
    for member in &class_decl.members {
        match member {
            ClassMember::Field(field_decl) => {
                collected_annotations.push(field_decl.field_type.clone());
                if let Some(initializer) = &field_decl.initializer {
                    collect_type_annotations_from_expression(initializer, collected_annotations);
                }
            }
            ClassMember::Method(method_decl) => {
                collected_annotations.push(method_decl.return_type.clone());
                for parameter in &method_decl.parameters {
                    collected_annotations.push(parameter.param_type.clone());
                }
                if let Some(body) = &method_decl.body {
                    for statement in &body.statements {
                        collect_type_annotations_from_statement(statement, collected_annotations);
                    }
                }
            }
            ClassMember::Constructor(constructor_decl) => {
                for parameter in &constructor_decl.parameters {
                    collected_annotations.push(parameter.param_type.clone());
                }
                for statement in &constructor_decl.body.statements {
                    collect_type_annotations_from_statement(statement, collected_annotations);
                }
            }
            ClassMember::Destructor(destructor_decl) => {
                for statement in &destructor_decl.body.statements {
                    collect_type_annotations_from_statement(statement, collected_annotations);
                }
            }
            ClassMember::Operator(operator_decl) => {
                collected_annotations.push(operator_decl.return_type.clone());
                for parameter in &operator_decl.parameters {
                    collected_annotations.push(parameter.param_type.clone());
                }
                for statement in &operator_decl.body.statements {
                    collect_type_annotations_from_statement(statement, collected_annotations);
                }
            }
            ClassMember::Enum(_) | ClassMember::Class(_) | ClassMember::Interface(_) => {}
        }
    }
}

fn collect_type_annotations_from_statement(
    statement: &Statement,
    collected_annotations: &mut Vec<TypeAnnotation>,
) {
    match statement {
        Statement::Block(block_statement) => {
            for inner_statement in &block_statement.statements {
                collect_type_annotations_from_statement(inner_statement, collected_annotations);
            }
        }
        Statement::If(if_statement) => {
            collect_type_annotations_from_expression(
                &if_statement.condition,
                collected_annotations,
            );
            collect_type_annotations_from_statement(
                &if_statement.then_branch,
                collected_annotations,
            );
            if let Some(else_branch) = &if_statement.else_branch {
                collect_type_annotations_from_statement(else_branch, collected_annotations);
            }
        }
        Statement::While(while_statement) => {
            collect_type_annotations_from_expression(
                &while_statement.condition,
                collected_annotations,
            );
            collect_type_annotations_from_statement(&while_statement.body, collected_annotations);
        }
        Statement::DoWhile(do_while_statement) => {
            collect_type_annotations_from_statement(
                &do_while_statement.body,
                collected_annotations,
            );
            collect_type_annotations_from_expression(
                &do_while_statement.condition,
                collected_annotations,
            );
        }
        Statement::For(for_statement) => {
            if let Some(initializer) = &for_statement.initializer {
                collect_type_annotations_from_statement(initializer, collected_annotations);
            }
            if let Some(condition) = &for_statement.condition {
                collect_type_annotations_from_expression(condition, collected_annotations);
            }
            if let Some(update) = &for_statement.update {
                collect_type_annotations_from_expression(update, collected_annotations);
            }
            collect_type_annotations_from_statement(&for_statement.body, collected_annotations);
        }
        Statement::Switch(switch_statement) => {
            collect_type_annotations_from_expression(
                &switch_statement.discriminant,
                collected_annotations,
            );
            for case_clause in &switch_statement.cases {
                collect_type_annotations_from_expression(
                    &case_clause.case_value,
                    collected_annotations,
                );
                for inner_statement in &case_clause.statements {
                    collect_type_annotations_from_statement(inner_statement, collected_annotations);
                }
            }
            if let Some(default_statements) = &switch_statement.default_case {
                for inner_statement in default_statements {
                    collect_type_annotations_from_statement(inner_statement, collected_annotations);
                }
            }
        }
        Statement::Try(try_statement) => {
            for inner_statement in &try_statement.try_block.statements {
                collect_type_annotations_from_statement(inner_statement, collected_annotations);
            }
            for catch_clause in &try_statement.catch_clauses {
                collected_annotations.push(catch_clause.exception_type.clone());
                for inner_statement in &catch_clause.block.statements {
                    collect_type_annotations_from_statement(inner_statement, collected_annotations);
                }
            }
            if let Some(finally_block) = &try_statement.finally_block {
                for inner_statement in &finally_block.statements {
                    collect_type_annotations_from_statement(inner_statement, collected_annotations);
                }
            }
        }
        Statement::Throw(throw_statement) => {
            collect_type_annotations_from_expression(
                &throw_statement.expression,
                collected_annotations,
            );
        }
        Statement::Return(return_statement) => {
            if let Some(value_expression) = &return_statement.value {
                collect_type_annotations_from_expression(value_expression, collected_annotations);
            }
        }
        Statement::VariableDeclaration(variable_declaration) => {
            collected_annotations.push(variable_declaration.var_type.clone());
            if let Some(initializer) = &variable_declaration.initializer {
                collect_type_annotations_from_expression(initializer, collected_annotations);
            }
        }
        Statement::Expression(expression_statement) => {
            collect_type_annotations_from_expression(
                &expression_statement.expression,
                collected_annotations,
            );
        }
        Statement::Assert(assert_statement) => {
            collect_type_annotations_from_expression(
                &assert_statement.condition,
                collected_annotations,
            );
            if let Some(message) = &assert_statement.message {
                collect_type_annotations_from_expression(message, collected_annotations);
            }
        }
        Statement::Break(_)
        | Statement::Continue(_)
        | Statement::Exit(_)
        | Statement::Declaration(_) => {}
    }
}

fn collect_type_annotations_from_expression(
    expression: &Expression,
    collected_annotations: &mut Vec<TypeAnnotation>,
) {
    match expression {
        Expression::Literal { .. } | Expression::Identifier { .. } => {}
        Expression::Binary { left, right, .. } => {
            collect_type_annotations_from_expression(left, collected_annotations);
            collect_type_annotations_from_expression(right, collected_annotations);
        }
        Expression::Unary { operand, .. } => {
            collect_type_annotations_from_expression(operand, collected_annotations);
        }
        Expression::Assignment { target, value, .. } => {
            collect_type_annotations_from_expression(target, collected_annotations);
            collect_type_annotations_from_expression(value, collected_annotations);
        }
        Expression::MemberAccess { object, .. } => {
            collect_type_annotations_from_expression(object, collected_annotations);
        }
        Expression::MethodCall {
            callee,
            generic_arguments,
            arguments,
            ..
        } => {
            collect_type_annotations_from_expression(callee, collected_annotations);
            collected_annotations.extend(generic_arguments.clone());
            for argument in arguments {
                collect_type_annotations_from_expression(argument, collected_annotations);
            }
        }
        Expression::ArrayAccess { array, index, .. } => {
            collect_type_annotations_from_expression(array, collected_annotations);
            collect_type_annotations_from_expression(index, collected_annotations);
        }
        Expression::ArrayCreation {
            element_type, size, ..
        } => {
            collected_annotations.push(element_type.clone());
            collect_type_annotations_from_expression(size, collected_annotations);
        }
        Expression::ArrayLiteral { elements, .. } => {
            for element in elements {
                collect_type_annotations_from_expression(element, collected_annotations);
            }
        }
        Expression::NewInstance {
            instance_type,
            arguments,
            ..
        } => {
            collected_annotations.push(instance_type.clone());
            for argument in arguments {
                collect_type_annotations_from_expression(argument, collected_annotations);
            }
        }
        Expression::Cast {
            expression: inner_expression,
            target_type,
            ..
        } => {
            collected_annotations.push(target_type.clone());
            collect_type_annotations_from_expression(inner_expression, collected_annotations);
        }
        Expression::Instanceof {
            expression: inner_expression,
            target_type,
            ..
        } => {
            collected_annotations.push(target_type.clone());
            collect_type_annotations_from_expression(inner_expression, collected_annotations);
        }
        Expression::Ternary {
            condition,
            then_branch,
            else_branch,
            ..
        } => {
            collect_type_annotations_from_expression(condition, collected_annotations);
            collect_type_annotations_from_expression(then_branch, collected_annotations);
            collect_type_annotations_from_expression(else_branch, collected_annotations);
        }
        Expression::Lambda { body, .. } => match body {
            LambdaBody::Expression(expression_body) => {
                collect_type_annotations_from_expression(expression_body, collected_annotations);
            }
            LambdaBody::Block(block_body) => {
                for inner_statement in &block_body.statements {
                    collect_type_annotations_from_statement(inner_statement, collected_annotations);
                }
            }
        },
        Expression::Sizeof { target_type, .. } | Expression::Default { target_type, .. } => {
            collected_annotations.push(target_type.clone());
        }
        Expression::TupleCreation { elements, .. } => {
            for element in elements {
                collect_type_annotations_from_expression(element, collected_annotations);
            }
        }
        Expression::Block {
            statements, result, ..
        } => {
            for inner_statement in statements {
                collect_type_annotations_from_statement(inner_statement, collected_annotations);
            }
            if let Some(result_expression) = result {
                collect_type_annotations_from_expression(result_expression, collected_annotations);
            }
        }
    }
}

fn extract_concrete_generic_instantiations(
    target_type: &Type,
    output: &mut Vec<(String, Vec<Type>)>,
) {
    match target_type {
        Type::Class {
            symbol_name,
            type_arguments,
        } => {
            if !type_arguments.is_empty() {
                let has_unresolved_parameters = type_arguments.iter().any(|argument| {
                    matches!(
                        argument,
                        Type::GenericParameter { .. } | Type::Unresolved(_)
                    )
                });
                if !has_unresolved_parameters {
                    output.push((symbol_name.clone(), type_arguments.clone()));
                }
            }
            for argument in type_arguments {
                extract_concrete_generic_instantiations(argument, output);
            }
        }
        Type::Array { element_type, .. } => {
            extract_concrete_generic_instantiations(element_type, output);
        }
        Type::Tuple(elements) => {
            for element in elements {
                extract_concrete_generic_instantiations(element, output);
            }
        }
        Type::FunctionPointer {
            parameter_types,
            return_type,
        } => {
            for param in parameter_types {
                extract_concrete_generic_instantiations(param, output);
            }
            extract_concrete_generic_instantiations(return_type, output);
        }
        Type::Interface {
            symbol_name,
            type_arguments,
        } => {
            if !type_arguments.is_empty() {
                let has_unresolved = type_arguments.iter().any(|arg| {
                    matches!(arg, Type::GenericParameter { .. } | Type::Unresolved(_))
                });
                if !has_unresolved {
                    output.push((symbol_name.clone(), type_arguments.clone()));
                }
            }
            for arg in type_arguments {
                extract_concrete_generic_instantiations(arg, output);
            }
        }
        Type::Alias { target_type, .. } => {
            extract_concrete_generic_instantiations(target_type, output);
        }
        _ => {}
    }
}
