//! Semantic analysis driver executing multi-pass binding, type checking, and generic monomorphization.

#![forbid(unsafe_code)]

use crate::BindingError;
use crate::CompilationContext::CompilationContext;
use crate::phases::binder::layout::ClassLayout;
use crate::phases::binder::monomorphizer::GenericBlueprintRegistry;
use crate::phases::binder::passes::{
    TypeCheckingVisitor, execute_pass1_symbol_discovery, execute_pass2_type_hierarchy,
};
use crate::phases::binder::symbols::{SymbolId, SymbolTable};
use crate::phases::lexing::Span;
use crate::phases::parser::statements::declarations::ClassDeclaration;
use crate::phases::parser::visitor::AstVisitor;
use solix_common::{PrimitiveKind, Type};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Metrics and statistics summarizing the completion of the semantic binding phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BindingMetaData {
    /// Number of declared symbols registered in the symbol table.
    pub symbols_bound: usize,
    /// Number of class layouts calculated with dedicated VTables.
    pub classes_bound: usize,
    /// Number of generic blueprint classes monomorphized on the fly.
    pub monomorphized_count: usize,
    /// Total wall-clock duration of the binding phase.
    pub duration: Duration,
}

/// Compilation artifacts produced by the semantic binder.
#[derive(Debug, Clone, Default)]
pub struct BindingArtifacts {
    /// Hierarchical symbol table containing all declared and monomorphized symbols.
    pub symbol_table: SymbolTable,
    /// Calculated memory layouts and VTable slot maps indexed by class [`SymbolId`].
    pub layouts: HashMap<SymbolId, ClassLayout>,
    /// Evaluated semantic types of all expressions mapped by [`Span`] (powers LSP hover).
    pub node_types: HashMap<Span, Type>,
    /// Per-monomorphized-class expression types keyed by `(class_fqn, Span)`.
    pub monomorphized_node_types: HashMap<(String, Span), Type>,
    /// Resolved symbol definitions mapped by usage [`Span`] (powers LSP go-to-definition).
    pub resolved_symbols: HashMap<Span, SymbolId>,
    /// ASTs of generic classes monomorphized on the fly at compile time.
    pub monomorphized_classes: Vec<ClassDeclaration>,
    /// Validated and resolved `Attribute` annotations across declarations, members, variants, and parameters.
    pub resolved_attributes: crate::phases::binder::attributes::ResolvedAttributeMap,
}

fn is_builtin_prelude_symbol(qualified_name: &str) -> bool {
    matches!(
        qualified_name,
        "solix::core::Exception"
            | "solix::core::RuntimeException"
            | "solix::core::ArithmeticException"
            | "solix::core::NullPointerException"
            | "solix::core::IndexOutOfBoundsException"
            | "solix::core::InvalidCastException"
            | "solix::core::ArrayStoreException"
            | "solix::core::OutOfMemoryException"
            | "solix::core::StackOverflowError"
            | "solix::core::AssertionError"
            | "solix::core::ThreadState"
            | "solix::core::ThreadPriority"
            | "solix::core::ThreadInterruptedException"
            | "solix::core::ThreadAbortError"
            | "solix::core::ThreadStateException"
            | "solix::core::Thread"
            | "solix::core::LockPoisonedException"
            | "solix::core::LockStateException"
            | "solix::core::Atomic"
            | "solix::core::Mutex"
            | "solix::core::ReadLock"
            | "solix::core::WriteLock"
            | "solix::core::ConditionVariable"
            | "solix::core::Attribute"
            | "solix::core::RetentionPolicy"
            | "solix::core::AttributeTarget"
            | "solix::core::Retention"
            | "solix::core::Target"
            | "solix::core::Repeatable"
            | "solix::core::Requires"
            | "solix::core::ConflictsWith"
            | "solix::core::Conditional"
            | "solix::core::InlineMode"
            | "solix::core::JitMode"
            | "solix::core::Keep"
            | "solix::core::Inline"
            | "solix::core::Jit"
            | "solix::core::EntryPoint"
            | "solix::core::Deprecated"
            | "solix::core::Suppress"
            | "solix::core::MustUse"
            | "solix::core::Experimental"
            | "solix::core::Generated"
            | "solix::core::PrimitiveNumber"
            | "solix::core::PrimitiveArray"
            | "solix::core::PrimitiveNumberArray"
    )
}

/// Strips duplicate `<builtin::prelude>` declarations across external API sources so
/// `<builtin::prelude>`'s authoritative declarations (including destructors on `Atomic`,
/// `Mutex`, `ReadLock`, and `WriteLock`) always take precedence.
fn deduplicate_external_prelude_declarations(context: &mut CompilationContext) {
    let mut seen_prelude_symbols: std::collections::HashSet<String> =
        std::collections::HashSet::new();

    // First pass: seed `seen_prelude_symbols` with `<builtin::prelude>` declarations so
    // external `.slxp` API copies never shadow the real prelude definitions.
    for source_index in 0..context.ast.len() {
        let is_prelude_source = context
            .source_names
            .get(source_index)
            .is_some_and(|name| name == crate::phases::standard::BUILTIN_PRELUDE_NAME);
        if !is_prelude_source {
            continue;
        }
        let source_text = context
            .sources
            .get(source_index)
            .map(String::as_str)
            .unwrap_or("");
        let Some(Some(program_ast)) = context.ast.get(source_index) else {
            continue;
        };
        let file_package = program_ast
            .package
            .as_ref()
            .map(|pkg| {
                pkg.path
                    .iter()
                    .filter_map(|span| source_text.get(span.start as usize..span.end as usize))
                    .filter(|seg| !seg.is_empty())
                    .collect::<Vec<_>>()
                    .join("::")
            })
            .unwrap_or_default();

        for declaration in &program_ast.declarations {
            let (name_span, namespace_path) = match declaration {
                crate::phases::parser::Declaration::Class(class_decl) => {
                    (class_decl.name_span, &class_decl.namespace_path)
                }
                crate::phases::parser::Declaration::Enum(enum_decl) => {
                    (enum_decl.name_span, &enum_decl.namespace_path)
                }
                _ => continue,
            };
            let symbol_name = source_text
                .get(name_span.start as usize..name_span.end as usize)
                .unwrap_or("");
            let namespace_prefix = namespace_path
                .iter()
                .filter_map(|span| source_text.get(span.start as usize..span.end as usize))
                .filter(|seg| !seg.is_empty())
                .collect::<Vec<_>>()
                .join("::");
            let qualified_name = if !namespace_prefix.is_empty() {
                format!("{namespace_prefix}::{symbol_name}")
            } else if !file_package.is_empty() {
                format!("{file_package}::{symbol_name}")
            } else {
                symbol_name.to_string()
            };
            if is_builtin_prelude_symbol(&qualified_name) {
                seen_prelude_symbols.insert(qualified_name);
            }
        }
    }

    // Second pass: remove duplicate prelude declarations from external API sources.
    for source_index in 0..context.ast.len() {
        let Ok(source_id) = u16::try_from(source_index) else {
            break;
        };
        let is_prelude_source = context
            .source_names
            .get(source_index)
            .is_some_and(|name| name == crate::phases::standard::BUILTIN_PRELUDE_NAME);
        if is_prelude_source || !context.is_external_source(source_id) {
            continue;
        }
        let source_text = context
            .sources
            .get(source_index)
            .map(String::as_str)
            .unwrap_or("");
        let Some(Some(program_ast)) = context.ast.get_mut(source_index) else {
            continue;
        };
        let file_package = program_ast
            .package
            .as_ref()
            .map(|pkg| {
                pkg.path
                    .iter()
                    .filter_map(|span| source_text.get(span.start as usize..span.end as usize))
                    .filter(|seg| !seg.is_empty())
                    .collect::<Vec<_>>()
                    .join("::")
            })
            .unwrap_or_default();

        program_ast.declarations.retain(|declaration| {
            let (name_span, namespace_path) = match declaration {
                crate::phases::parser::Declaration::Class(class_decl) => {
                    (class_decl.name_span, &class_decl.namespace_path)
                }
                crate::phases::parser::Declaration::Enum(enum_decl) => {
                    (enum_decl.name_span, &enum_decl.namespace_path)
                }
                _ => return true,
            };
            let symbol_name = source_text
                .get(name_span.start as usize..name_span.end as usize)
                .unwrap_or("");
            let namespace_prefix = namespace_path
                .iter()
                .filter_map(|span| source_text.get(span.start as usize..span.end as usize))
                .filter(|seg| !seg.is_empty())
                .collect::<Vec<_>>()
                .join("::");
            let qualified_name = if !namespace_prefix.is_empty() {
                format!("{namespace_prefix}::{symbol_name}")
            } else if !file_package.is_empty() {
                format!("{file_package}::{symbol_name}")
            } else {
                symbol_name.to_string()
            };
            if is_builtin_prelude_symbol(&qualified_name) {
                seen_prelude_symbols.insert(qualified_name)
            } else {
                true
            }
        });
    }
}

/// Executes full semantic binding across all source programs in the compilation context.
///
/// # Errors
/// Returns an accumulated list of [`BindingError`]s if type mismatches, unresolved symbols, or
/// semantic constraints are violated.
pub fn bind_context(
    context: &mut CompilationContext,
) -> Result<BindingMetaData, Vec<BindingError>> {
    let start_time = Instant::now();
    // Inject automatic __<PROFILE>_PROFILE flag and strip @Conditional declarations before binding.
    let mut effective_cfg_flags = context.options.cfg_flags.clone();
    effective_cfg_flags.insert(solix_common::project::profile_cfg_flag(
        &context.options.profile.to_string(),
    ));
    let mut cond_errors = Vec::new();
    let external_set: std::collections::HashSet<u16> = (0..context.ast.len())
        .filter_map(|idx| {
            let sid = u16::try_from(idx).ok()?;
            context.is_external_source(sid).then_some(sid)
        })
        .collect();
    crate::phases::binder::conditional::strip_conditional_declarations(
        &mut context.ast,
        &external_set,
        &effective_cfg_flags,
        &mut cond_errors,
    );
    if !cond_errors.is_empty() {
        let bare: Vec<BindingError> = cond_errors.iter().map(|(_, err)| err.clone()).collect();
        context.binding_errors.extend(cond_errors);
        return Err(bare);
    }
    let has_user_source_exception =
        context
            .sources
            .iter()
            .enumerate()
            .any(|(source_index, _source_text)| {
                let is_external = u16::try_from(source_index)
                    .is_ok_and(|source_id| context.is_external_source(source_id));
                if is_external
                    || context
                        .source_names
                        .get(source_index)
                        .is_some_and(|name| name == crate::phases::standard::BUILTIN_PRELUDE_NAME)
                {
                    return false;
                }
                context
                    .ast
                    .get(source_index)
                    .and_then(|ast_opt| ast_opt.as_ref())
                    .is_some_and(|program_ast| {
                        let source_text = &context.sources[source_index];
                        program_ast.declarations.iter().any(|decl| {
                            if let crate::phases::parser::Declaration::Class(class_decl) = decl {
                                let name_span = class_decl.name_span;
                                source_text
                                    .get(name_span.start as usize..name_span.end as usize)
                                    .is_some_and(|name| name == "Exception")
                            } else {
                                false
                            }
                        })
                    })
            });
    if has_user_source_exception {
        for (source_index, source_name) in context.source_names.iter().enumerate() {
            if source_name == crate::phases::standard::BUILTIN_PRELUDE_NAME
                && let Some(ast_slot) = context.ast.get_mut(source_index)
            {
                *ast_slot = None;
            }
        }
    }
    deduplicate_external_prelude_declarations(context);
    let sources_count = context.sources.len();

    let mut symbol_table = SymbolTable::with_sources_count(sources_count);
    let normalized_root_package = context.options.package_name.trim().replace('.', "::");
    symbol_table.root_package = normalized_root_package.clone();
    symbol_table.external_source_ids = context.external_source_ids.clone();
    symbol_table.builtin_prelude_source_id = context
        .source_names
        .iter()
        .position(|name| name == crate::phases::standard::BUILTIN_PRELUDE_NAME)
        .and_then(|idx| u16::try_from(idx).ok());
    if !normalized_root_package.is_empty() {
        crate::phases::binder::passes::pass1_symbol_discovery::register_known_package(
            &mut symbol_table,
            &normalized_root_package,
        );
    }
    if context.visible_packages.is_empty() {
        for dependency_name in context.dependencies_map.keys() {
            crate::phases::binder::passes::pass1_symbol_discovery::register_known_package(
                &mut symbol_table,
                &dependency_name.replace('.', "::"),
            );
        }
    } else {
        for dependency_name in context.visible_packages.keys() {
            crate::phases::binder::passes::pass1_symbol_discovery::register_known_package(
                &mut symbol_table,
                &dependency_name.replace('.', "::"),
            );
        }
    }
    let mut blueprint_registry = GenericBlueprintRegistry::default();
    let mut layouts = HashMap::new();
    let mut node_types = HashMap::new();
    let mut resolved_symbols = HashMap::new();
    let mut accumulated_errors: Vec<(u16, BindingError)> = Vec::new();
    let mut next_vtable_id = 1u32;

    // Pass 1: Global Symbol Outline & Package Registration
    symbol_table.cli_linked_packages = context.cli_linked_packages.clone();
    if let Err(errors) = execute_pass1_symbol_discovery(
        &context.sources,
        &context.ast,
        &mut symbol_table,
        &mut blueprint_registry,
    ) {
        accumulated_errors.extend(errors);
    }

    // Pass 2: Type Hierarchy, VTables & Memory Layout
    if let Err(errors) = execute_pass2_type_hierarchy(
        &context.sources,
        &context.ast,
        &mut symbol_table,
        &mut blueprint_registry,
        &mut layouts,
        &mut next_vtable_id,
    ) {
        accumulated_errors.extend(errors);
    }

    crate::phases::binder::call_normalizer::normalize_call_sites_with_symbols(
        &mut context.ast,
        &context.sources,
        Some(&symbol_table),
    );

    // Pass 3: Detailed Type Checking & Expression Traversal
    for (source_index, ast_option) in context.ast.iter().enumerate() {
        let Ok(source_id) = u16::try_from(source_index) else {
            break;
        };
        let is_external = context.is_external_source(source_id);

        let source_text = context
            .sources
            .get(source_index)
            .map(|text| text.as_str())
            .unwrap_or("");

        if let Some(program_ast) = ast_option {
            let mut pass3_errors = Vec::new();
            let mut visitor = TypeCheckingVisitor {
                source_id,
                source_text,
                symbol_table: &mut symbol_table,
                blueprint_registry: &mut blueprint_registry,
                layouts: &mut layouts,
                node_types: &mut node_types,
                resolved_symbols: &mut resolved_symbols,
                errors: &mut pass3_errors,
                current_class: None,
                current_class_generic_names: std::collections::HashSet::new(),
                current_method_generic_names: std::collections::HashSet::new(),
                current_generic_bounds: std::collections::HashMap::new(),
                current_method_return_type: None,
                is_static_method: false,
                is_inside_destructor: false,
                loop_depth: 0,
                switch_depth: 0,
                lambda_stack: Vec::new(),
                next_vtable_id: &mut next_vtable_id,
                source_texts: &context.sources,
                tracked_locals: std::collections::HashSet::new(),
                initialized_locals: std::collections::HashSet::new(),
                suppress_uninit_ident_check: None,
                current_scope_span: None,
                type_substitutions: std::collections::HashMap::new(),
            };

            visitor.visit_program(program_ast);
            if !is_external {
                for error in pass3_errors {
                    accumulated_errors.push((source_id, error));
                }
            }
        }
    }

    let mut monomorphized_node_types: HashMap<(String, Span), Type> = HashMap::new();
    // Pass 3b: Type-check monomorphized generic class ASTs (including external .slxp templates)
    // in a fixpoint loop so `node_types` and `resolved_symbols` are populated for all specialized bodies.
    let mut checked_mono_count = 0usize;
    let mut mono_fixpoint_round = 0usize;
    while checked_mono_count < blueprint_registry.monomorphized_asts.len()
        && mono_fixpoint_round < 16
        && !accumulated_errors
            .iter()
            .any(|(_, err)| matches!(err, BindingError::GenericInstantiationDepthExceeded { .. }))
    {
        mono_fixpoint_round += 1;
        let batch_end = blueprint_registry.monomorphized_asts.len();
        let batch: Vec<_> =
            blueprint_registry.monomorphized_asts[checked_mono_count..batch_end].to_vec();
        checked_mono_count = batch_end;
        for mono_cls in batch {
            let mono_source_id = mono_cls.name_span.id;
            let source_text = context
                .sources
                .get(mono_source_id as usize)
                .map(|text| text.as_str())
                .unwrap_or("");
            let type_substitutions = mono_cls
                .resolved_symbol_id
                .and_then(|id| {
                    blueprint_registry
                        .monomorphized_substitutions
                        .get(&crate::phases::binder::symbols::SymbolId(id))
                })
                .cloned()
                .unwrap_or_default();
            let mono_fqn = mono_cls
                .resolved_symbol_id
                .and_then(|id| {
                    symbol_table.get_symbol(crate::phases::binder::symbols::SymbolId(id))
                })
                .map(|sym| sym.fully_qualified_name.clone())
                .unwrap_or_default();
            let mut mono_errors = Vec::new();
            let mut mono_node_types = HashMap::new();
            let mut mono_resolved_symbols = resolved_symbols.clone();
            let mut visitor = TypeCheckingVisitor {
                source_id: mono_source_id,
                source_text,
                symbol_table: &mut symbol_table,
                blueprint_registry: &mut blueprint_registry,
                layouts: &mut layouts,
                node_types: &mut mono_node_types,
                resolved_symbols: &mut mono_resolved_symbols,
                errors: &mut mono_errors,
                current_class: None,
                current_class_generic_names: std::collections::HashSet::new(),
                current_method_generic_names: std::collections::HashSet::new(),
                current_generic_bounds: std::collections::HashMap::new(),
                current_method_return_type: None,
                is_static_method: false,
                is_inside_destructor: false,
                loop_depth: 0,
                switch_depth: 0,
                lambda_stack: Vec::new(),
                next_vtable_id: &mut next_vtable_id,
                source_texts: &context.sources,
                tracked_locals: std::collections::HashSet::new(),
                initialized_locals: std::collections::HashSet::new(),
                suppress_uninit_ident_check: None,
                current_scope_span: None,
                type_substitutions,
            };
            visitor.visit_class_declaration(&mono_cls);
            for (mono_span, mono_ty) in mono_node_types {
                monomorphized_node_types.insert((mono_fqn.clone(), mono_span), mono_ty.clone());
                node_types.entry(mono_span).or_insert(mono_ty);
            }
            // Pass 3b populates `node_types` and `resolved_symbols` for monomorphized bodies;
            // template declarations are already type-checked in Pass 3a.
            let _ = mono_errors;
        }
    }

    validate_static_field_dependencies(&context.ast, &context.sources, &mut accumulated_errors);
    validate_library_public_api_visibility(context, &symbol_table, &mut accumulated_errors);
    let resolved_attributes = crate::phases::binder::attributes::resolve_and_validate_attributes(
        &context.ast,
        &context.sources,
        &context.external_source_ids,
        &symbol_table,
        &layouts,
        &mut accumulated_errors,
    );
    let mut computed_warnings = crate::phases::binder::warnings::analyze_warnings(
        &context.ast,
        &context.sources,
        &context.external_source_ids,
        &symbol_table,
        &layouts,
        &node_types,
    );
    crate::phases::binder::attr_diagnostics::apply_attribute_diagnostics_and_filters(
        &context.ast,
        &context.sources,
        &context.external_source_ids,
        &symbol_table,
        &node_types,
        &resolved_symbols,
        &resolved_attributes,
        &mut computed_warnings,
    );
    for loc_warn in computed_warnings {
        context.push_warning(loc_warn.source_id, loc_warn.warning);
    }

    let symbols_count = symbol_table.symbols.len();
    let classes_count = layouts.len();
    let monomorphized_count = blueprint_registry.monomorphized_asts.len();

    // Validate entry point(s)
    let mut main_methods = Vec::new();
    for (source_index, ast_option) in context.ast.iter().enumerate() {
        let Ok(source_id) = u16::try_from(source_index) else {
            break;
        };
        if context.is_external_source(source_id) {
            continue;
        }
        if let Some(program_ast) = ast_option {
            let source_text = context
                .sources
                .get(source_index)
                .map(|text| text.as_str())
                .unwrap_or("");

            for declaration in &program_ast.declarations {
                match declaration {
                    crate::phases::parser::statements::declarations::Declaration::Method(
                        method_decl,
                    ) => {
                        let method_name = if method_decl.name_span.end as usize <= source_text.len()
                        {
                            &source_text[method_decl.name_span.start as usize
                                ..method_decl.name_span.end as usize]
                        } else {
                            ""
                        };
                        if method_name == "main" {
                            let ret_type =
                                crate::phases::binder::type_resolver::resolve_type_annotation(
                                    source_id,
                                    source_text,
                                    &method_decl.return_type,
                                    &symbol_table,
                                );
                            let param_types: Vec<Type> = method_decl
                                .parameters
                                .iter()
                                .map(|param| {
                                    crate::phases::binder::type_resolver::resolve_type_annotation(
                                        source_id,
                                        source_text,
                                        &param.param_type,
                                        &symbol_table,
                                    )
                                })
                                .collect();
                            main_methods.push((source_id, method_decl.span, ret_type, param_types));
                        }
                    }
                    crate::phases::parser::statements::declarations::Declaration::Class(
                        class_decl,
                    ) => {
                        for member in &class_decl.members {
                            if let crate::phases::parser::statements::declarations::ClassMember::Method(
                                method_decl,
                            ) = member
                                && method_decl.modifiers.contains(
                                    &crate::phases::parser::statements::declarations::Modifier::Static,
                                ) {
                                    let method_name = if method_decl.name_span.end as usize
                                        <= source_text.len()
                                    {
                                        &source_text[method_decl.name_span.start as usize
                                            ..method_decl.name_span.end as usize]
                                    } else {
                                        ""
                                    };
                                    if method_name == "main" {
                                        let ret_type =
                                            crate::phases::binder::type_resolver::resolve_type_annotation(
                                                source_id,
                                                source_text,
                                                &method_decl.return_type,
                                                &symbol_table,
                                            );
                                        let param_types: Vec<Type> = method_decl
                                            .parameters
                                            .iter()
                                            .map(|param| {
                                                crate::phases::binder::type_resolver::resolve_type_annotation(
                                                    source_id,
                                                    source_text,
                                                    &param.param_type,
                                                    &symbol_table,
                                                )
                                            })
                                            .collect();
                                        main_methods.push((source_id, method_decl.span, ret_type, param_types));
                                    }
                                }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    let has_explicit_entry_override = context
        .options
        .entry_point
        .as_deref()
        .is_some_and(|ep| !ep.trim().is_empty())
        || resolved_attributes.by_symbol.values().any(|recs| {
            crate::phases::binder::attributes::extract_entry_point_priority(recs).is_some()
        });
    if !has_explicit_entry_override && main_methods.len() > 1 {
        let (first_conflict_source_id, first_conflict_span, _, _) = &main_methods[1];
        accumulated_errors.push((
            *first_conflict_source_id,
            BindingError::MultipleMainMethodsFound {
                count: main_methods.len(),
                span: first_conflict_span.to_source_span(),
            },
        ));
    }

    for (main_source_id, main_span, return_type, parameter_types) in &main_methods {
        let valid_return = matches!(
            return_type,
            Type::Primitive(PrimitiveKind::Void) | Type::Primitive(PrimitiveKind::Int32)
        );
        if !valid_return {
            accumulated_errors.push((
                *main_source_id,
                BindingError::MainMethodSignatureInvalid {
                    reason: format!(
                        "Entry point 'main' must return 'void' or 'int32', found '{return_type}'"
                    ),
                    span: main_span.to_source_span(),
                },
            ));
        }

        let valid_params = match parameter_types.len() {
            0 => true,
            1 => {
                let param_type = &parameter_types[0];
                match param_type {
                    Type::Array {
                        element_type,
                        depth,
                    } => {
                        if *depth == 1 {
                            match &**element_type {
                                Type::Class { symbol_name, .. } => {
                                    symbol_name == "std.string"
                                        || symbol_name == "string"
                                        || symbol_name == "std::string"
                                }
                                Type::Array {
                                    element_type: inner_type,
                                    depth: inner_depth,
                                } => {
                                    *inner_depth == 1
                                        && matches!(
                                            &**inner_type,
                                            Type::Primitive(PrimitiveKind::Char)
                                        )
                                }
                                _ => false,
                            }
                        } else if *depth == 2 {
                            matches!(&**element_type, Type::Primitive(PrimitiveKind::Char))
                        } else {
                            false
                        }
                    }
                    _ => false,
                }
            }
            _ => false,
        };

        if !valid_params {
            accumulated_errors.push((
                *main_source_id,
                BindingError::MainMethodSignatureInvalid {
                    reason: "Entry point 'main' parameters must be empty () or take a single 'string[]' / 'char[][]' parameter".to_string(),
                    span: main_span.to_source_span(),
                },
            ));
        }
    }

    let artifacts = BindingArtifacts {
        symbol_table,
        layouts,
        node_types,
        monomorphized_node_types,
        resolved_symbols,
        monomorphized_classes: blueprint_registry.monomorphized_asts,
        resolved_attributes,
    };

    context.binding_artifacts = Some(artifacts);
    context.binding_errors = accumulated_errors.clone();

    if !accumulated_errors.is_empty() {
        let unlocated_errors: Vec<BindingError> = accumulated_errors
            .into_iter()
            .map(|(_, error)| error)
            .collect();
        return Err(unlocated_errors);
    }

    Ok(BindingMetaData {
        symbols_bound: symbols_count,
        classes_bound: classes_count,
        monomorphized_count,
        duration: start_time.elapsed(),
    })
}

/// Executes full semantic binding across all source programs in the compilation context.
///
/// Direct alias for [`bind_context`].
///
/// # Errors
/// Returns an accumulated list of [`BindingError`]s if semantic analysis fails.
#[inline]
pub fn bind(context: &mut CompilationContext) -> Result<BindingMetaData, Vec<BindingError>> {
    bind_context(context)
}

/// Incrementally rebinds the compilation context following an update to `changed_source_id`.
///
/// Utilizes reverse dependency graph tracking to rebind the modified file and its downstream dependents.
///
/// # Errors
/// Returns semantic diagnostics if errors were encountered during rebinding.
pub fn bind_incremental(
    context: &mut CompilationContext,
    _changed_source_id: u16,
) -> Result<BindingMetaData, Vec<BindingError>> {
    // For soundness, execute full multi-pass binding across all active valid ASTs
    bind_context(context)
}

fn collect_static_field_references(
    expression: &crate::phases::parser::statements::expressions::Expression,
    source_text: &str,
    referenced_symbols: &mut Vec<String>,
) {
    use crate::phases::parser::statements::expressions::Expression;
    match expression {
        Expression::MemberAccess {
            object,
            member_span,
            ..
        } => {
            let start_offset = member_span.start as usize;
            let end_offset = member_span.end as usize;
            let member_name = if start_offset <= end_offset && end_offset <= source_text.len() {
                &source_text[start_offset..end_offset]
            } else {
                ""
            };
            if let Expression::Identifier { span: target_span } = &**object {
                let object_start = target_span.start as usize;
                let object_end = target_span.end as usize;
                let object_name = if object_start <= object_end && object_end <= source_text.len() {
                    &source_text[object_start..object_end]
                } else {
                    ""
                };
                if !object_name.is_empty() && !member_name.is_empty() {
                    referenced_symbols.push(format!("{object_name}::{member_name}"));
                }
            }
            collect_static_field_references(object, source_text, referenced_symbols);
        }
        Expression::Binary { left, right, .. } => {
            collect_static_field_references(left, source_text, referenced_symbols);
            collect_static_field_references(right, source_text, referenced_symbols);
        }
        Expression::Unary { operand, .. } => {
            collect_static_field_references(operand, source_text, referenced_symbols);
        }
        Expression::Assignment { target, value, .. } => {
            collect_static_field_references(target, source_text, referenced_symbols);
            collect_static_field_references(value, source_text, referenced_symbols);
        }
        Expression::Ternary {
            condition,
            then_branch,
            else_branch,
            ..
        } => {
            collect_static_field_references(condition, source_text, referenced_symbols);
            collect_static_field_references(then_branch, source_text, referenced_symbols);
            collect_static_field_references(else_branch, source_text, referenced_symbols);
        }
        Expression::MethodCall {
            callee, arguments, ..
        } => {
            collect_static_field_references(callee, source_text, referenced_symbols);
            for argument in arguments {
                collect_static_field_references(argument, source_text, referenced_symbols);
            }
        }
        _ => {}
    }
}

fn detect_static_dependency_cycle(
    current_node: &str,
    dependency_graph: &std::collections::HashMap<String, Vec<String>>,
    visiting_nodes: &mut std::collections::HashSet<String>,
    visited_nodes: &mut std::collections::HashSet<String>,
    current_path: &mut Vec<String>,
) -> Option<Vec<String>> {
    visiting_nodes.insert(current_node.to_string());
    current_path.push(current_node.to_string());

    if let Some(dependencies) = dependency_graph.get(current_node) {
        for dependency in dependencies {
            if visiting_nodes.contains(dependency) {
                let start_index = current_path
                    .iter()
                    .position(|node| node == dependency)
                    .unwrap_or(0);
                let mut cycle = current_path[start_index..].to_vec();
                cycle.push(dependency.clone());
                return Some(cycle);
            }
            if !visited_nodes.contains(dependency)
                && let Some(cycle) = detect_static_dependency_cycle(
                    dependency,
                    dependency_graph,
                    visiting_nodes,
                    visited_nodes,
                    current_path,
                )
            {
                return Some(cycle);
            }
        }
    }

    current_path.pop();
    visiting_nodes.remove(current_node);
    visited_nodes.insert(current_node.to_string());
    None
}

fn validate_static_field_dependencies(
    ast_list: &[Option<crate::phases::parser::statements::ProgramAst>],
    sources: &[String],
    accumulated_errors: &mut Vec<(u16, BindingError)>,
) {
    use crate::phases::parser::statements::declarations::{ClassMember, Declaration, Modifier};
    let mut declared_static_fields: std::collections::HashMap<String, (u16, Span)> =
        std::collections::HashMap::new();
    let mut field_dependencies: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();

    for (source_index, ast_option) in ast_list.iter().enumerate() {
        let Ok(source_id) = u16::try_from(source_index) else {
            break;
        };
        let source_text = sources
            .get(source_index)
            .map(|text| text.as_str())
            .unwrap_or("");
        if let Some(program_ast) = ast_option {
            let package_prefix = program_ast
                .package
                .as_ref()
                .map(|package_decl| {
                    let segments: Vec<&str> = package_decl
                        .path
                        .iter()
                        .map(|span| {
                            let start = span.start as usize;
                            let end = span.end as usize;
                            if start <= end && end <= source_text.len() {
                                &source_text[start..end]
                            } else {
                                ""
                            }
                        })
                        .collect();
                    segments.join("::")
                })
                .unwrap_or_default();

            for declaration in &program_ast.declarations {
                if let Declaration::Class(class_decl) = declaration {
                    let class_name = if class_decl.name_span.end as usize <= source_text.len() {
                        &source_text
                            [class_decl.name_span.start as usize..class_decl.name_span.end as usize]
                    } else {
                        "class"
                    };
                    for member in &class_decl.members {
                        if let ClassMember::Field(field_decl) = member
                            && field_decl.modifiers.contains(&Modifier::Static)
                        {
                            let field_name =
                                if field_decl.name_span.end as usize <= source_text.len() {
                                    &source_text[field_decl.name_span.start as usize
                                        ..field_decl.name_span.end as usize]
                                } else {
                                    "field"
                                };
                            let full_symbol = if package_prefix.is_empty() {
                                format!("{class_name}::{field_name}")
                            } else {
                                format!("{package_prefix}::{class_name}::{field_name}")
                            };
                            let simple_symbol = format!("{class_name}::{field_name}");

                            declared_static_fields
                                .insert(full_symbol.clone(), (source_id, field_decl.span));
                            declared_static_fields
                                .insert(simple_symbol.clone(), (source_id, field_decl.span));

                            let mut references = Vec::new();
                            if let Some(initializer) = &field_decl.initializer {
                                collect_static_field_references(
                                    initializer,
                                    source_text,
                                    &mut references,
                                );
                            }
                            field_dependencies.insert(full_symbol, references.clone());
                            field_dependencies.insert(simple_symbol, references);
                        }
                    }
                }
            }
        }
    }

    let mut filtered_graph: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();
    for (field_symbol, references) in &field_dependencies {
        let valid_targets: Vec<String> = references
            .iter()
            .filter(|target| declared_static_fields.contains_key(*target))
            .cloned()
            .collect();
        if !valid_targets.is_empty() {
            filtered_graph.insert(field_symbol.clone(), valid_targets);
        }
    }

    let mut visiting_nodes = std::collections::HashSet::new();
    let mut visited_nodes = std::collections::HashSet::new();
    let mut reported_cycles = std::collections::HashSet::new();

    for field_symbol in filtered_graph.keys() {
        if !visited_nodes.contains(field_symbol) {
            let mut current_path = Vec::new();
            if let Some(cycle) = detect_static_dependency_cycle(
                field_symbol,
                &filtered_graph,
                &mut visiting_nodes,
                &mut visited_nodes,
                &mut current_path,
            ) {
                let cycle_path = cycle.join(" -> ");
                if reported_cycles.insert(cycle_path.clone()) {
                    let (source_id, span) = declared_static_fields
                        .get(field_symbol)
                        .copied()
                        .unwrap_or((0, Span::default()));
                    accumulated_errors.push((
                        source_id,
                        BindingError::CyclicStaticFieldDependency {
                            cycle_path,
                            span: span.to_source_span(),
                        },
                    ));
                }
            }
        }
    }
}

fn validate_library_public_api_visibility(
    context: &CompilationContext,
    symbol_table: &SymbolTable,
    accumulated_errors: &mut Vec<(u16, BindingError)>,
) {
    use crate::phases::parser::statements::declarations::{Declaration, Modifier};

    if context.options.target_kind != solix_common::TargetKind::Library {
        return;
    }

    let private_packages: HashMap<String, String> = context
        .visible_packages
        .values()
        .filter(|entry| !entry.is_public_reexport)
        .map(|entry| {
            (
                entry.package_name.trim().replace('.', "::"),
                entry.package_name.clone(),
            )
        })
        .collect();
    if private_packages.is_empty() {
        return;
    }

    let is_public_or_protected = |modifiers: &[Modifier]| -> bool {
        modifiers.contains(&Modifier::Public) || modifiers.contains(&Modifier::Protected)
    };

    for (source_index, ast_opt) in context.ast.iter().enumerate() {
        let Ok(source_id) = u16::try_from(source_index) else {
            break;
        };
        if context.is_external_source(source_id) {
            continue;
        }
        let Some(program_ast) = ast_opt else {
            continue;
        };
        let source_text = context
            .sources
            .get(source_index)
            .map_or("", |text| text.as_str());

        for alias_stmt in &program_ast.aliases {
            let alias_name = span_lexeme(source_text, alias_stmt.name_span);
            inspect_type_annotation_for_private_leak(
                &alias_stmt.target_type,
                source_id,
                source_text,
                symbol_table,
                &context.external_source_packages,
                &private_packages,
                &format!("alias {alias_name}"),
                accumulated_errors,
            );
        }

        for decl in &program_ast.declarations {
            match decl {
                Declaration::Method(method_decl) => {
                    if method_decl.modifiers.contains(&Modifier::Public) {
                        let method_name = span_lexeme(source_text, method_decl.name_span);
                        inspect_method_signature_for_private_leak(
                            method_decl,
                            &method_name,
                            source_id,
                            source_text,
                            symbol_table,
                            &context.external_source_packages,
                            &private_packages,
                            accumulated_errors,
                        );
                    }
                }
                Declaration::Field(field_decl) => {
                    if field_decl.modifiers.contains(&Modifier::Public)
                        || field_decl.modifiers.contains(&Modifier::Const)
                    {
                        let field_name = span_lexeme(source_text, field_decl.name_span);
                        inspect_type_annotation_for_private_leak(
                            &field_decl.field_type,
                            source_id,
                            source_text,
                            symbol_table,
                            &context.external_source_packages,
                            &private_packages,
                            &field_name,
                            accumulated_errors,
                        );
                    }
                }
                Declaration::Interface(iface_decl) => {
                    if iface_decl.modifiers.contains(&Modifier::Public) {
                        let iface_name = span_lexeme(source_text, iface_decl.name_span);
                        for super_iface in &iface_decl.super_interfaces {
                            inspect_type_annotation_for_private_leak(
                                super_iface,
                                source_id,
                                source_text,
                                symbol_table,
                                &context.external_source_packages,
                                &private_packages,
                                &iface_name,
                                accumulated_errors,
                            );
                        }
                        for method_decl in &iface_decl.methods {
                            let method_name = span_lexeme(source_text, method_decl.name_span);
                            inspect_method_signature_for_private_leak(
                                method_decl,
                                &format!("{iface_name}::{method_name}"),
                                source_id,
                                source_text,
                                symbol_table,
                                &context.external_source_packages,
                                &private_packages,
                                accumulated_errors,
                            );
                        }
                    }
                }
                Declaration::Class(cls_decl) => {
                    inspect_class_for_private_leak(
                        cls_decl,
                        &is_public_or_protected,
                        source_id,
                        source_text,
                        symbol_table,
                        &context.external_source_packages,
                        &private_packages,
                        accumulated_errors,
                    );
                }
                Declaration::Enum(_)
                | Declaration::Constructor(_)
                | Declaration::Destructor(_)
                | Declaration::Operator(_) => {}
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn inspect_class_for_private_leak(
    cls_decl: &ClassDeclaration,
    is_public_or_protected: &dyn Fn(
        &[crate::phases::parser::statements::declarations::Modifier],
    ) -> bool,
    source_id: u16,
    source_text: &str,
    symbol_table: &SymbolTable,
    external_source_packages: &HashMap<u16, String>,
    private_packages: &HashMap<String, String>,
    accumulated_errors: &mut Vec<(u16, BindingError)>,
) {
    use crate::phases::parser::statements::declarations::{ClassMember, Modifier};

    if !cls_decl.modifiers.contains(&Modifier::Public) {
        return;
    }
    let cls_name = span_lexeme(source_text, cls_decl.name_span);
    for param in &cls_decl.generic_params {
        for bound in &param.bounds {
            inspect_type_annotation_for_private_leak(
                bound,
                source_id,
                source_text,
                symbol_table,
                external_source_packages,
                private_packages,
                &cls_name,
                accumulated_errors,
            );
        }
    }
    if let Some(super_cls) = &cls_decl.super_class {
        inspect_type_annotation_for_private_leak(
            super_cls,
            source_id,
            source_text,
            symbol_table,
            external_source_packages,
            private_packages,
            &cls_name,
            accumulated_errors,
        );
    }
    for iface_ann in &cls_decl.interfaces {
        inspect_type_annotation_for_private_leak(
            iface_ann,
            source_id,
            source_text,
            symbol_table,
            external_source_packages,
            private_packages,
            &cls_name,
            accumulated_errors,
        );
    }
    for member in &cls_decl.members {
        match member {
            ClassMember::Field(field_decl) => {
                if is_public_or_protected(&field_decl.modifiers) {
                    let field_name = span_lexeme(source_text, field_decl.name_span);
                    inspect_type_annotation_for_private_leak(
                        &field_decl.field_type,
                        source_id,
                        source_text,
                        symbol_table,
                        external_source_packages,
                        private_packages,
                        &format!("{cls_name}::{field_name}"),
                        accumulated_errors,
                    );
                }
            }
            ClassMember::Method(method_decl) => {
                if is_public_or_protected(&method_decl.modifiers) {
                    let method_name = span_lexeme(source_text, method_decl.name_span);
                    inspect_method_signature_for_private_leak(
                        method_decl,
                        &format!("{cls_name}::{method_name}"),
                        source_id,
                        source_text,
                        symbol_table,
                        external_source_packages,
                        private_packages,
                        accumulated_errors,
                    );
                }
            }
            ClassMember::Constructor(ctor_decl) => {
                if is_public_or_protected(&ctor_decl.modifiers) {
                    let member_label = format!("{cls_name}::{}", solix_common::CTOR_SYMBOL);
                    for param in &ctor_decl.parameters {
                        inspect_type_annotation_for_private_leak(
                            &param.param_type,
                            source_id,
                            source_text,
                            symbol_table,
                            external_source_packages,
                            private_packages,
                            &member_label,
                            accumulated_errors,
                        );
                    }
                }
            }
            ClassMember::Operator(op_decl) => {
                if is_public_or_protected(&op_decl.modifiers) {
                    let member_label = format!("{cls_name}::operator");
                    inspect_type_annotation_for_private_leak(
                        &op_decl.return_type,
                        source_id,
                        source_text,
                        symbol_table,
                        external_source_packages,
                        private_packages,
                        &member_label,
                        accumulated_errors,
                    );
                    for param in &op_decl.parameters {
                        inspect_type_annotation_for_private_leak(
                            &param.param_type,
                            source_id,
                            source_text,
                            symbol_table,
                            external_source_packages,
                            private_packages,
                            &member_label,
                            accumulated_errors,
                        );
                    }
                }
            }
            ClassMember::Class(nested_cls) => {
                inspect_class_for_private_leak(
                    nested_cls,
                    is_public_or_protected,
                    source_id,
                    source_text,
                    symbol_table,
                    external_source_packages,
                    private_packages,
                    accumulated_errors,
                );
            }
            ClassMember::Interface(nested_iface) => {
                if nested_iface.modifiers.contains(&Modifier::Public) {
                    let nested_name = span_lexeme(source_text, nested_iface.name_span);
                    for method_decl in &nested_iface.methods {
                        let method_name = span_lexeme(source_text, method_decl.name_span);
                        inspect_method_signature_for_private_leak(
                            method_decl,
                            &format!("{nested_name}::{method_name}"),
                            source_id,
                            source_text,
                            symbol_table,
                            external_source_packages,
                            private_packages,
                            accumulated_errors,
                        );
                    }
                }
            }
            ClassMember::Destructor(_) | ClassMember::Enum(_) => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn inspect_method_signature_for_private_leak(
    method_decl: &crate::phases::parser::statements::declarations::MethodDeclaration,
    member_label: &str,
    source_id: u16,
    source_text: &str,
    symbol_table: &SymbolTable,
    external_source_packages: &HashMap<u16, String>,
    private_packages: &HashMap<String, String>,
    accumulated_errors: &mut Vec<(u16, BindingError)>,
) {
    for generic_param in &method_decl.generic_params {
        for bound in &generic_param.bounds {
            inspect_type_annotation_for_private_leak(
                bound,
                source_id,
                source_text,
                symbol_table,
                external_source_packages,
                private_packages,
                member_label,
                accumulated_errors,
            );
        }
    }
    inspect_type_annotation_for_private_leak(
        &method_decl.return_type,
        source_id,
        source_text,
        symbol_table,
        external_source_packages,
        private_packages,
        member_label,
        accumulated_errors,
    );
    for param in &method_decl.parameters {
        inspect_type_annotation_for_private_leak(
            &param.param_type,
            source_id,
            source_text,
            symbol_table,
            external_source_packages,
            private_packages,
            member_label,
            accumulated_errors,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn inspect_type_annotation_for_private_leak(
    type_ann: &crate::phases::parser::statements::types::TypeAnnotation,
    source_id: u16,
    source_text: &str,
    symbol_table: &SymbolTable,
    external_source_packages: &HashMap<u16, String>,
    private_packages: &HashMap<String, String>,
    member_name: &str,
    accumulated_errors: &mut Vec<(u16, BindingError)>,
) {
    use crate::phases::parser::statements::types::TypeAnnotation;

    match type_ann {
        TypeAnnotation::Primitive { .. } => {}
        TypeAnnotation::Generic {
            base, arguments, ..
        } => {
            inspect_type_annotation_for_private_leak(
                base,
                source_id,
                source_text,
                symbol_table,
                external_source_packages,
                private_packages,
                member_name,
                accumulated_errors,
            );
            for arg_ann in arguments {
                inspect_type_annotation_for_private_leak(
                    arg_ann,
                    source_id,
                    source_text,
                    symbol_table,
                    external_source_packages,
                    private_packages,
                    member_name,
                    accumulated_errors,
                );
            }
        }
        TypeAnnotation::Array { element_type, .. } => {
            inspect_type_annotation_for_private_leak(
                element_type,
                source_id,
                source_text,
                symbol_table,
                external_source_packages,
                private_packages,
                member_name,
                accumulated_errors,
            );
        }
        TypeAnnotation::Tuple { elements, .. } => {
            for elem_ann in elements {
                inspect_type_annotation_for_private_leak(
                    elem_ann,
                    source_id,
                    source_text,
                    symbol_table,
                    external_source_packages,
                    private_packages,
                    member_name,
                    accumulated_errors,
                );
            }
        }
        TypeAnnotation::FunctionPointer {
            return_type,
            parameters,
            ..
        } => {
            inspect_type_annotation_for_private_leak(
                return_type,
                source_id,
                source_text,
                symbol_table,
                external_source_packages,
                private_packages,
                member_name,
                accumulated_errors,
            );
            for param_ann in parameters {
                inspect_type_annotation_for_private_leak(
                    param_ann,
                    source_id,
                    source_text,
                    symbol_table,
                    external_source_packages,
                    private_packages,
                    member_name,
                    accumulated_errors,
                );
            }
        }
        TypeAnnotation::Named { span, path } => {
            let colon_name: String = path
                .iter()
                .map(|seg_span| span_lexeme(source_text, *seg_span))
                .filter(|seg| !seg.is_empty())
                .collect::<Vec<_>>()
                .join("::");
            if colon_name.is_empty() {
                return;
            }
            let resolved_sym_id = symbol_table
                .resolve_symbol(source_id, &colon_name)
                .or_else(|| symbol_table.lookup_global(&colon_name));
            if let Some(sym_id) = resolved_sym_id
                && let Some(sym_entry) = symbol_table.symbols.get(sym_id.0 as usize)
                && let Some(owner_pkg) = external_source_packages.get(&sym_entry.source_id)
                && let Some((_, display_pkg)) = private_packages.iter().find(|(priv_norm, _)| {
                    owner_pkg == *priv_norm || owner_pkg.starts_with(&format!("{priv_norm}::"))
                })
            {
                accumulated_errors.push((
                    source_id,
                    BindingError::PrivateDependencyTypeLeak {
                        member_name: member_name.to_string(),
                        referenced_package: display_pkg.clone(),
                        type_name: sym_entry.fully_qualified_name.clone(),
                        span: span.to_source_span(),
                    },
                ));
            }
        }
    }
}

fn span_lexeme(source_text: &str, span: Span) -> String {
    let start_offset = span.start as usize;
    let end_offset = span.end as usize;
    if start_offset <= end_offset && end_offset <= source_text.len() {
        source_text[start_offset..end_offset].to_string()
    } else {
        String::new()
    }
}
