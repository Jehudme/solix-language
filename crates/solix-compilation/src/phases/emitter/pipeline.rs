//! Full compilation pipeline driver for register bytecode emission and SLXB container generation.

#![forbid(unsafe_code)]

use crate::CompilationContext::CompilationContext;
use crate::phases::binder::SymbolId;
use crate::phases::binder::layout::ClassLayout;
use crate::phases::binder::passes::pass1_symbol_discovery::{
    compute_effective_package, extract_namespace_path,
};
use crate::phases::binder::symbols::SymbolTable;
use crate::phases::binder::type_resolver::resolve_type_annotation;
use crate::phases::emitter::constant_pool::ConstantPoolBuilder;
use crate::phases::emitter::control_flow::LoopContext;
use crate::phases::emitter::emitter::Emitter;
use crate::phases::emitter::external_mangler::ExternalSymbolMangler;
use crate::phases::emitter::object_model::compile_class_layout;
use crate::phases::emitter::register_allocator::RegisterAllocator;
use crate::phases::emitter::static_layout::{
    StaticLayout, StaticVariableDecl, synthesize_module_init_with_options,
};
use crate::phases::lexing::TokenKind;
use crate::phases::parser::statements::declarations::{
    ClassDeclaration, ClassMember, ConstructorDeclaration, Declaration, DestructorDeclaration,
    MethodDeclaration, Modifier, OperatorDeclaration,
};
use crate::phases::parser::statements::expressions::{Expression, LiteralValue};
use crate::phases::parser::statements::types::TypeAnnotation;
use crate::phases::parser::statements::{ProgramAst, Statement};
use solix_common::bytecode::{
    BinaryProgram, CTOR_SYMBOL, CompiledFunction, DTOR_SYMBOL, DeclarationModifier, ExportManifest,
    ExportedClass, ExportedEnum, ExportedField, ExportedFunction, ExportedGenericTemplate,
    ExportedParameter, ExportedStatic, INIT_SYMBOL, Instruction, OpCode, op_member_name,
    qualify_with_package,
};
use solix_common::diagnostics::EmissionError;
use solix_common::span::Span;
use solix_common::types::{PrimitiveKind, Type};
use std::collections::{HashMap, HashSet};

fn ensure_function_count_fits_call_targets(function_count: usize) -> Result<(), EmissionError> {
    let highest_function_id = function_count.saturating_sub(1);
    if highest_function_id > u16::MAX as usize {
        return Err(EmissionError::FunctionIdOverflow {
            function_id: u32::try_from(highest_function_id).unwrap_or(u32::MAX),
            max: u16::MAX as usize,
        });
    }
    Ok(())
}

/// Shared read-only compilation tables threaded through every `Emitter` constructed by `pipeline`.
struct PipelineEmitEnv<'ctx> {
    root_package: &'ctx str,
    sources: &'ctx [String],
    class_layouts: &'ctx HashMap<String, ClassLayout>,
    function_ids: &'ctx HashMap<String, u32>,
    direct_method_targets: &'ctx HashMap<(u32, usize), u32>,
    resolved_call_targets: &'ctx HashMap<Span, u32>,
    enum_variants: &'ctx HashMap<String, u32>,
    static_layout: &'ctx StaticLayout,
    node_types: &'ctx HashMap<Span, Type>,
    monomorphized_node_types: &'ctx HashMap<(String, Span), Type>,
    external_mangler: &'ctx ExternalSymbolMangler,
    import_aliases_by_source: &'ctx HashMap<u16, HashMap<String, String>>,
    extern_array_elem_symbols: &'ctx std::cell::RefCell<HashMap<(String, usize), String>>,
    block_index_by_span: &'ctx HashMap<(u16, Span), u32>,
}

impl<'ctx> PipelineEmitEnv<'ctx> {
    fn configure_emitter<'func>(
        &'ctx self,
        function: &'func mut CompiledFunction,
        allocator: &'func mut RegisterAllocator,
        pool: &'func mut ConstantPoolBuilder,
        synthesized_lambdas: &'func mut Vec<CompiledFunction>,
        enclosing_class: Option<&str>,
        package_override: Option<&str>,
    ) -> Emitter<'func>
    where
        'ctx: 'func,
    {
        let function_source_id = function.source_id;
        let mut emitter = Emitter::new(function, allocator, pool)
            .with_sources(self.sources)
            .with_class_layouts(self.class_layouts)
            .with_function_ids(self.function_ids)
            .with_direct_method_targets(self.direct_method_targets)
            .with_resolved_call_targets(self.resolved_call_targets)
            .with_enum_variants(self.enum_variants)
            .with_static_layout(self.static_layout)
            .with_node_types(self.node_types)
            .with_monomorphized_node_types(self.monomorphized_node_types)
            .with_synthesized_functions(synthesized_lambdas)
            .with_external_mangler(self.external_mangler)
            .with_extern_array_elem_symbols(self.extern_array_elem_symbols)
            .with_block_index_by_span(self.block_index_by_span);
        if let Some(aliases) = self.import_aliases_by_source.get(&function_source_id) {
            emitter = emitter.with_import_aliases(aliases);
        }
        if let Some(cls) = enclosing_class.filter(|name| !name.is_empty()) {
            emitter = emitter.with_enclosing_class(cls);
        }
        let active_package = package_override
            .filter(|pkg| !pkg.is_empty())
            .unwrap_or(self.root_package);
        if !active_package.is_empty() {
            emitter = emitter.with_package_prefix(active_package);
        }
        emitter
    }
}

fn effective_source_package(ast: &ProgramAst, source_code: &str, root_package: &str) -> String {
    if let Some(package_stmt) = &ast.package {
        let joined = package_stmt
            .path
            .iter()
            .map(|span| get_span_text(*span, source_code))
            .filter(|segment| !segment.is_empty())
            .collect::<Vec<_>>()
            .join("::");
        if !joined.is_empty() {
            return joined;
        }
    }
    root_package.to_string()
}

fn collect_local_symbol_names(context: &CompilationContext, root_package: &str) -> HashSet<String> {
    let mut local_symbols = HashSet::new();
    for (source_idx, ast_opt) in context.ast.iter().enumerate() {
        let Ok(source_id) = u16::try_from(source_idx) else {
            break;
        };
        if context.is_external_source(source_id) {
            continue;
        }
        let Some(ast) = ast_opt else {
            continue;
        };
        let Some(code) = context.sources.get(source_idx) else {
            continue;
        };
        let file_pkg = effective_source_package(ast, code, root_package);
        for decl in &ast.declarations {
            match decl {
                Declaration::Class(cls) if !cls.modifiers.contains(&Modifier::Extern) => {
                    let cls_name = get_span_text(cls.name_span, code);
                    let decl_ns = extract_namespace_path(&cls.namespace_path, code);
                    let eff_pkg = compute_effective_package(&file_pkg, &decl_ns);
                    let qual_cls = qualify_with_package(&eff_pkg, cls_name);
                    local_symbols.insert(cls_name.to_string());
                    local_symbols.insert(qual_cls.clone());
                    for member in &cls.members {
                        match member {
                            ClassMember::Field(field) => {
                                let fname = get_span_text(field.name_span, code);
                                local_symbols.insert(format!("{cls_name}::{fname}"));
                                local_symbols.insert(format!("{qual_cls}::{fname}"));
                            }
                            ClassMember::Method(method) => {
                                let mname = get_span_text(method.name_span, code);
                                local_symbols.insert(format!("{cls_name}::{mname}"));
                                local_symbols.insert(format!("{qual_cls}::{mname}"));
                            }
                            ClassMember::Constructor(_) => {
                                local_symbols.insert(format!("{cls_name}::{CTOR_SYMBOL}"));
                                local_symbols.insert(format!("{qual_cls}::{CTOR_SYMBOL}"));
                            }
                            _ => {}
                        }
                    }
                }
                Declaration::Interface(iface) if !iface.modifiers.contains(&Modifier::Extern) => {
                    let iface_name = get_span_text(iface.name_span, code);
                    local_symbols.insert(iface_name.to_string());
                    local_symbols.insert(qualify_with_package(&file_pkg, iface_name));
                }
                Declaration::Enum(enum_decl)
                    if !enum_decl.modifiers.contains(&Modifier::Extern) =>
                {
                    let enum_name = get_span_text(enum_decl.name_span, code);
                    local_symbols.insert(enum_name.to_string());
                    local_symbols.insert(qualify_with_package(&file_pkg, enum_name));
                }
                Declaration::Method(method) if !method.modifiers.contains(&Modifier::Extern) => {
                    let mname = get_span_text(method.name_span, code);
                    let decl_ns = extract_namespace_path(&method.namespace_path, code);
                    let eff_pkg = compute_effective_package(&file_pkg, &decl_ns);
                    local_symbols.insert(mname.to_string());
                    local_symbols.insert(qualify_with_package(&eff_pkg, mname));
                }
                Declaration::Field(field) if !field.modifiers.contains(&Modifier::Extern) => {
                    let fname = get_span_text(field.name_span, code);
                    local_symbols.insert(fname.to_string());
                    local_symbols.insert(qualify_with_package(&file_pkg, fname));
                }
                _ => {}
            }
        }
    }
    local_symbols
}

/// Emitted artifacts container capturing per-source function metadata and the final binary program.
#[derive(Debug, Clone, PartialEq)]
pub struct EmissionArtifacts {
    /// Compiled functions partitioned by source file index: `functions_by_source[source_id]`
    /// contains the list of compiled function metadata for that specific source file.
    pub functions_by_source: Vec<Vec<CompiledFunction>>,
    /// Hermetic serialized virtual register executable binary program container (`SLXB`).
    pub program: BinaryProgram,
}

const fn to_decl_modifier(modifier: Modifier) -> Option<DeclarationModifier> {
    match modifier {
        Modifier::Public => Some(DeclarationModifier::Public),
        Modifier::Protected => Some(DeclarationModifier::Protected),
        Modifier::Private => Some(DeclarationModifier::Private),
        Modifier::Static => Some(DeclarationModifier::Static),
        Modifier::Const => Some(DeclarationModifier::Const),
        Modifier::Virtual => Some(DeclarationModifier::Virtual),
        Modifier::Override => Some(DeclarationModifier::Override),
        Modifier::Abstract => Some(DeclarationModifier::Abstract),
        Modifier::Weak => Some(DeclarationModifier::Weak),
        Modifier::Inline => Some(DeclarationModifier::Inline),
        Modifier::Final => Some(DeclarationModifier::Final),
        Modifier::Extern => Some(DeclarationModifier::Extern),
        Modifier::Internal => Some(DeclarationModifier::Private),
        Modifier::Native => None,
    }
}

fn evaluate_integer_constant(expression: &Expression) -> Option<i64> {
    match expression {
        Expression::Literal {
            value: LiteralValue::Int(literal_value),
            ..
        } => Some(*literal_value),
        Expression::Literal {
            value: LiteralValue::UInt(literal_value),
            ..
        } => i64::try_from(*literal_value).ok(),
        Expression::Unary {
            operator: TokenKind::OperatorMinus,
            operand,
            ..
        } => {
            evaluate_integer_constant(operand).and_then(|operand_value| operand_value.checked_neg())
        }
        Expression::Unary {
            operator: TokenKind::OperatorPlus,
            operand,
            ..
        } => evaluate_integer_constant(operand),
        Expression::Unary {
            operator: TokenKind::OperatorBitwiseNot,
            operand,
            ..
        } => evaluate_integer_constant(operand).map(|operand_value| !operand_value),
        Expression::Binary {
            operator,
            left,
            right,
            ..
        } => {
            let left_value = evaluate_integer_constant(left)?;
            let right_value = evaluate_integer_constant(right)?;
            match operator {
                TokenKind::OperatorPlus => left_value.checked_add(right_value),
                TokenKind::OperatorMinus => left_value.checked_sub(right_value),
                TokenKind::OperatorMultiply => left_value.checked_mul(right_value),
                TokenKind::OperatorDivide => {
                    if right_value == 0 {
                        None
                    } else {
                        left_value.checked_div(right_value)
                    }
                }
                TokenKind::OperatorModulo => {
                    if right_value == 0 {
                        None
                    } else {
                        left_value.checked_rem(right_value)
                    }
                }
                TokenKind::OperatorShiftLeft => {
                    if !(0..64).contains(&right_value) {
                        None
                    } else {
                        left_value.checked_shl(right_value as u32)
                    }
                }
                TokenKind::OperatorShiftRight => {
                    if !(0..64).contains(&right_value) {
                        None
                    } else {
                        left_value.checked_shr(right_value as u32)
                    }
                }
                TokenKind::PunctuationAmpersand => Some(left_value & right_value),
                TokenKind::OperatorBitwiseOr => Some(left_value | right_value),
                TokenKind::OperatorBitwiseXor => Some(left_value ^ right_value),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Executes full register bytecode emission across all registered source files in the context.
///
/// # Errors
/// Returns `EmissionError` if constant pool limits, register allocation limits, or binary
/// encoding constraints are violated.
pub fn emit_context(context: &mut CompilationContext) -> Result<EmissionArtifacts, EmissionError> {
    // Ensure semantic binding artifacts are available
    if context.binding_artifacts.is_none() {
        let _ = crate::phases::binder::bind_context(context);
    }

    // Enforce entrypoint presence (when executable or strip_dead_code) and prune dead AST nodes.
    super::ast_dce::enforce_and_prune_ast(context)?;

    let sources_count = context.sources.len();
    let mut functions_by_source: Vec<Vec<CompiledFunction>> = vec![Vec::new(); sources_count];
    let mut synthesized_lambdas: Vec<CompiledFunction> = Vec::new();
    let root_package = context.options.package_name.trim().replace('.', "::");
    let local_symbol_names = collect_local_symbol_names(context, &root_package);
    let visible_dependencies: Vec<BinaryProgram>;
    let mangler_dependencies = if context.visible_packages.is_empty() {
        &context.options.dependency_binaries
    } else {
        visible_dependencies = context
            .options
            .dependency_binaries
            .iter()
            .filter(|dep| {
                let dep_pkg = if !dep.package_name.is_empty() {
                    dep.package_name.as_str()
                } else {
                    dep.export_manifest.package_name.as_str()
                };
                context.visible_packages.get(dep_pkg).is_some_and(|entry| {
                    if !entry.sha256.is_empty() {
                        dep.compute_sha256() == entry.sha256
                    } else {
                        true
                    }
                })
            })
            .cloned()
            .collect();
        &visible_dependencies
    };
    let external_mangler =
        ExternalSymbolMangler::from_dependencies(mangler_dependencies, local_symbol_names);

    // 1. Collect static fields across local compilation units only.
    // External statics belong to their owning dependency module and are accessed via
    // GetStaticGlobal / SetStaticGlobal instead of occupying local static slots.
    let mut static_decls = Vec::new();
    for (source_id, ast) in context
        .ast
        .iter()
        .enumerate()
        .filter_map(|(idx, maybe_ast)| maybe_ast.as_ref().map(|ast| (idx as u16, ast)))
    {
        if context.is_external_source(source_id) {
            continue;
        }
        collect_static_declarations(ast, &context.sources, &root_package, &mut static_decls);
    }

    let mut static_layout = StaticLayout::new();
    for decl in &static_decls {
        let slot = static_layout.assign_static(&decl.symbol);
        if let Some((_, short_suffix)) = decl.symbol.rsplit_once("::") {
            let dot_variant = decl.symbol.replace("::", ".");
            static_layout.alias_slot(dot_variant, slot);
            let segment_count = decl.symbol.split("::").count();
            if segment_count >= 3 {
                let parts: Vec<&str> = decl.symbol.split("::").collect();
                let class_field = format!("{}::{}", parts[parts.len() - 2], parts[parts.len() - 1]);
                static_layout.alias_slot(class_field, slot);
                if decl.is_top_level {
                    static_layout.alias_slot(short_suffix, slot);
                }
            } else {
                static_layout.alias_slot(short_suffix, slot);
            }
        }
    }

    let mut pool = ConstantPoolBuilder::new();

    let node_types = context
        .binding_artifacts
        .as_ref()
        .map(|artifacts| artifacts.node_types.clone())
        .unwrap_or_default();
    let monomorphized_node_types = context
        .binding_artifacts
        .as_ref()
        .map(|artifacts| artifacts.monomorphized_node_types.clone())
        .unwrap_or_default();

    // 2. Collect class layouts and function symbols to allocate IDs
    let class_layouts: HashMap<String, ClassLayout> = context
        .binding_artifacts
        .as_ref()
        .map(|artifacts| {
            artifacts
                .layouts
                .values()
                .flat_map(|layout| {
                    let base_name = layout
                        .class_name
                        .split('<')
                        .next()
                        .unwrap_or(&layout.class_name);
                    let simple_base = base_name.rsplit(['.', ':']).next().unwrap_or(base_name);
                    let generic_part = layout
                        .class_name
                        .split_once('<')
                        .map(|(_, args)| format!("<{args}"))
                        .unwrap_or_default();
                    let simple = format!("{simple_base}{generic_part}");
                    vec![
                        (layout.class_name.clone(), layout.clone()),
                        (simple, layout.clone()),
                    ]
                })
                .collect()
        })
        .unwrap_or_default();

    let mut function_ids: HashMap<String, u32> = HashMap::new();
    let init_symbol = if root_package.is_empty() {
        INIT_SYMBOL.to_string()
    } else {
        qualify_with_package(&root_package, INIT_SYMBOL)
    };
    function_ids.insert(init_symbol, 0);
    function_ids.insert(INIT_SYMBOL.to_string(), 0);
    let mut next_func_id = 1u32;

    let mut generic_invocations: HashMap<(String, String), Vec<String>> = HashMap::new();
    for ast in context.ast.iter().flatten() {
        collect_generic_calls_in_ast(ast, &context.sources, &node_types, &mut generic_invocations);
    }
    if let Some(artifacts) = &context.binding_artifacts {
        for mono_cls in &artifacts.monomorphized_classes {
            collect_generic_calls_in_monomorphized_class(
                mono_cls,
                &artifacts.symbol_table,
                &context.sources,
                &node_types,
                &mut generic_invocations,
            );
        }
    }

    // Index function symbols to allocate deterministic function IDs
    for ast in context.ast.iter().flatten() {
        index_function_symbols(
            ast,
            &context.sources,
            &root_package,
            &mut function_ids,
            &mut next_func_id,
            &generic_invocations,
        );
    }

    if let Some(artifacts) = &context.binding_artifacts {
        for mono_cls in &artifacts.monomorphized_classes {
            index_monomorphized_class_symbols(
                mono_cls,
                &artifacts.symbol_table,
                &context.sources,
                &mut function_ids,
                &mut next_func_id,
                &generic_invocations,
            );
        }
    }
    ensure_function_count_fits_call_targets(next_func_id as usize)?;

    // Precompute symbol->func mapping and safe devirtualized concrete method targets
    let sym_to_func = if let Some(artifacts) = &context.binding_artifacts {
        build_sym_to_func_map(&artifacts.symbol_table, &function_ids)
    } else {
        HashMap::new()
    };
    let direct_method_targets = if let Some(artifacts) = &context.binding_artifacts {
        build_direct_method_targets(&artifacts.layouts, &artifacts.symbol_table, &sym_to_func)
    } else {
        HashMap::new()
    };
    let resolved_call_targets: HashMap<Span, u32> = context
        .binding_artifacts
        .as_ref()
        .map(|artifacts| {
            artifacts
                .resolved_symbols
                .iter()
                .filter_map(|(&call_span, &symbol_id)| {
                    sym_to_func
                        .get(&symbol_id)
                        .map(|&func_id| (call_span, func_id))
                })
                .collect()
        })
        .unwrap_or_default();

    // 3. Synthesize Module Static Initializer (@init - Function ID 0)
    let init_func = synthesize_module_init_with_options(
        &static_decls,
        &static_layout,
        &mut pool,
        Some(&node_types),
        Some(&context.sources),
        Some(&function_ids),
        Some(&class_layouts),
        (!root_package.is_empty()).then_some(root_package.as_str()),
        Some(&external_mangler),
    )?;

    let mut enum_variants: HashMap<String, u32> = HashMap::new();
    for ast in context.ast.iter().flatten() {
        let source_index = ast.source_id as usize;
        if source_index < context.sources.len() {
            let code = &context.sources[source_index];
            let file_pkg = effective_source_package(ast, code, &root_package);
            for declaration in &ast.declarations {
                match declaration {
                    Declaration::Enum(enum_decl) => {
                        let enum_name = get_span_text(enum_decl.name_span, code);
                        let mut current_variant_value = 0i64;
                        for (variant_index, variant) in enum_decl.variants.iter().enumerate() {
                            let variant_name = get_span_text(variant.name_span, code);
                            if let Some(explicit) = &variant.explicit_value {
                                if let Some(integer_value) = evaluate_integer_constant(explicit) {
                                    current_variant_value = integer_value;
                                }
                            } else if variant_index > 0 {
                                current_variant_value = current_variant_value.wrapping_add(1);
                            }
                            let full_symbol = format!("{enum_name}::{variant_name}");
                            enum_variants.insert(full_symbol, current_variant_value as u32);
                            if !file_pkg.is_empty() {
                                enum_variants.insert(
                                    format!("{file_pkg}::{enum_name}::{variant_name}"),
                                    current_variant_value as u32,
                                );
                                enum_variants.insert(
                                    format!(
                                        "{}.{enum_name}::{variant_name}",
                                        file_pkg.replace("::", ".")
                                    ),
                                    current_variant_value as u32,
                                );
                            }
                        }
                    }
                    Declaration::Class(class_decl) => {
                        let class_name = get_span_text(class_decl.name_span, code);
                        for member in &class_decl.members {
                            if let ClassMember::Enum(enum_decl) = member {
                                let enum_name = get_span_text(enum_decl.name_span, code);
                                let mut current_variant_value = 0i64;
                                for (variant_index, variant) in
                                    enum_decl.variants.iter().enumerate()
                                {
                                    let variant_name = get_span_text(variant.name_span, code);
                                    if let Some(explicit) = &variant.explicit_value {
                                        if let Some(integer_value) =
                                            evaluate_integer_constant(explicit)
                                        {
                                            current_variant_value = integer_value;
                                        }
                                    } else if variant_index > 0 {
                                        current_variant_value =
                                            current_variant_value.wrapping_add(1);
                                    }
                                    let full_symbol =
                                        format!("{class_name}::{enum_name}::{variant_name}");
                                    enum_variants.insert(full_symbol, current_variant_value as u32);
                                    enum_variants.insert(
                                        format!("{enum_name}::{variant_name}"),
                                        current_variant_value as u32,
                                    );
                                    if !file_pkg.is_empty() {
                                        enum_variants.insert(
                                            format!(
                                                "{file_pkg}::{class_name}::{enum_name}::{variant_name}"
                                            ),
                                            current_variant_value as u32,
                                        );
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    let mut import_aliases_by_source: HashMap<u16, HashMap<String, String>> = HashMap::new();
    for source_id in 0..sources_count as u16 {
        if context.is_external_source(source_id) {
            continue;
        }
        if let Some(Some(ast)) = context.ast.get(source_id as usize)
            && let Some(source_code) = context.sources.get(source_id as usize)
        {
            let mut file_aliases = HashMap::new();
            for import_stmt in &ast.imports {
                if import_stmt.is_wildcard || import_stmt.path.len() < 2 {
                    continue;
                }
                let full_path: String = import_stmt
                    .path
                    .iter()
                    .map(|span| get_span_text(*span, source_code))
                    .filter(|seg| !seg.is_empty())
                    .collect::<Vec<_>>()
                    .join("::");
                if full_path.is_empty() {
                    continue;
                }
                if let Some(alias_span) = import_stmt.alias {
                    let alias_name = get_span_text(alias_span, source_code);
                    if !alias_name.is_empty() {
                        file_aliases.insert(alias_name.to_string(), full_path);
                    }
                } else if let Some(last_span) = import_stmt.path.last() {
                    let leaf_name = get_span_text(*last_span, source_code);
                    if !leaf_name.is_empty() {
                        file_aliases
                            .entry(leaf_name.to_string())
                            .or_insert(full_path);
                    }
                }
            }
            if !file_aliases.is_empty() {
                import_aliases_by_source.insert(source_id, file_aliases);
            }
        }
    }

    let dummy_attrs = crate::phases::binder::attributes::ResolvedAttributeMap::default();
    let resolved_attrs = context
        .binding_artifacts
        .as_ref()
        .map(|ba| &ba.resolved_attributes)
        .unwrap_or(&dummy_attrs);
    let extern_array_elem_symbols_by_name = std::cell::RefCell::new(HashMap::new());
    let emit_env = PipelineEmitEnv {
        root_package: &root_package,
        sources: &context.sources,
        class_layouts: &class_layouts,
        function_ids: &function_ids,
        direct_method_targets: &direct_method_targets,
        resolved_call_targets: &resolved_call_targets,
        enum_variants: &enum_variants,
        static_layout: &static_layout,
        node_types: &node_types,
        monomorphized_node_types: &monomorphized_node_types,
        external_mangler: &external_mangler,
        import_aliases_by_source: &import_aliases_by_source,
        extern_array_elem_symbols: &extern_array_elem_symbols_by_name,
        block_index_by_span: &resolved_attrs.block_index_by_span,
    };

    // 4. Compile functions for each source file
    for source_id in 0..sources_count as u16 {
        if let Some(ast) = context
            .ast
            .get(source_id as usize)
            .and_then(|ast_opt| ast_opt.as_ref())
        {
            compile_source_functions(
                ast,
                &emit_env,
                &mut pool,
                &mut functions_by_source[source_id as usize],
                &mut synthesized_lambdas,
                &generic_invocations,
            )?;
        }
    }

    let mut monomorphized_functions = Vec::new();
    if let Some(artifacts) = &context.binding_artifacts {
        for mono_cls in &artifacts.monomorphized_classes {
            compile_monomorphized_class_functions(
                mono_cls,
                &artifacts.symbol_table,
                &emit_env,
                &mut pool,
                &mut monomorphized_functions,
                &mut synthesized_lambdas,
                &generic_invocations,
            )?;
        }
    }

    // 5. Compile class descriptors
    let mut compiled_classes = Vec::new();
    let surviving_local_class_names: Option<HashSet<String>> = if context.options.strip_dead_code {
        let mut surviving = HashSet::new();
        for (source_index, ast_opt) in context.ast.iter().enumerate() {
            if context.is_external_source(source_index as u16) {
                continue;
            }
            if let Some(ast) = ast_opt
                && let Some(source_text) = context.sources.get(source_index)
            {
                let package_prefix = effective_source_package(ast, source_text, &root_package);
                for decl in &ast.declarations {
                    if let Declaration::Class(cls) = decl {
                        let cls_name = get_span_text(cls.name_span, source_text);
                        surviving.insert(cls_name.to_string());
                        if !package_prefix.is_empty() {
                            surviving.insert(qualify_with_package(&package_prefix, cls_name));
                        }
                    }
                }
            }
        }
        Some(surviving)
    } else {
        None
    };

    if let Some(artifacts) = &context.binding_artifacts {
        let mut ordered_layouts: Vec<&ClassLayout> = artifacts.layouts.values().collect();
        ordered_layouts.sort_by_key(|layout| {
            let is_interface = artifacts
                .symbol_table
                .get_symbol(layout.class_symbol_id)
                .is_some_and(|entry| matches!(entry.symbol_type, Type::Interface { .. }));
            (u8::from(!is_interface), layout.vtable_id)
        });
        let mut iface_to_id = HashMap::new();
        for layout in &ordered_layouts {
            let simple = extract_simple_class_name(&layout.class_name);
            iface_to_id.insert(layout.class_name.clone(), layout.vtable_id);
            iface_to_id.entry(simple).or_insert(layout.vtable_id);
        }

        for layout in ordered_layouts {
            if let Some(entry) = artifacts.symbol_table.get_symbol(layout.class_symbol_id)
                && (entry.modifiers.contains(&Modifier::Extern)
                    || (context.is_external_source(entry.source_id)
                        && artifacts.symbol_table.builtin_prelude_source_id
                            != Some(entry.source_id)
                        && matches!(entry.symbol_type, Type::Interface { .. })
                        && !layout.class_name.contains('<')))
            {
                continue;
            }
            if let Some(surviving_classes) = &surviving_local_class_names {
                let is_interface = artifacts
                    .symbol_table
                    .get_symbol(layout.class_symbol_id)
                    .is_some_and(|entry| matches!(entry.symbol_type, Type::Interface { .. }));
                let is_monomorphized = layout.class_name.contains('<');
                let is_prelude_class = artifacts
                    .symbol_table
                    .get_symbol(layout.class_symbol_id)
                    .is_some_and(|entry| {
                        artifacts.symbol_table.builtin_prelude_source_id == Some(entry.source_id)
                    });
                let simple_name = extract_simple_class_name(&layout.class_name);
                if !is_interface
                    && !is_monomorphized
                    && !is_prelude_class
                    && !surviving_classes.contains(&layout.class_name)
                    && !surviving_classes.contains(&simple_name)
                {
                    continue;
                }
            }
            let dtor_id =
                resolve_inherited_destructor_id(layout, &artifacts.layouts, &function_ids);
            compiled_classes.push(compile_class_layout(
                layout,
                &sym_to_func,
                &iface_to_id,
                dtor_id,
            ));
        }
    }

    // 6. Assemble complete flat functions list for the binary container
    let mut all_functions = Vec::new();
    all_functions.push(init_func);

    for file_funcs in &functions_by_source {
        all_functions.extend(file_funcs.clone());
    }
    all_functions.extend(monomorphized_functions);
    all_functions.extend(synthesized_lambdas);

    // 7. Collect public export manifest and metadata
    let mut exported_classes = Vec::new();
    let mut exported_enums = Vec::new();
    let mut exported_functions = Vec::new();
    let mut exported_statics = Vec::new();
    let mut generic_templates = Vec::new();
    let dummy_sym_table = SymbolTable::with_sources_count(0);
    let sym_table = context
        .binding_artifacts
        .as_ref()
        .map(|ba| &ba.symbol_table)
        .unwrap_or(&dummy_sym_table);
    let retained_attrs_for = |src_id: u16, span: solix_common::span::Span| {
        resolved_attrs
            .by_decl_span
            .get(&(src_id, span))
            .map(|recs| {
                recs.iter()
                    .filter(|rec| {
                        rec.retention != solix_common::bytecode::AttributeRetention::Source
                    })
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };

    for (source_index, ast_opt) in context.ast.iter().enumerate() {
        let source_id = source_index as u16;
        if context.is_external_source(source_id) {
            continue;
        }
        if context.options.package_name != "solix"
            && context
                .source_names
                .get(source_index)
                .is_some_and(|name| name == crate::phases::standard::BUILTIN_PRELUDE_NAME)
        {
            continue;
        }
        if let Some(ast) = ast_opt {
            let code = &context.sources[source_index];
            let current_package_prefix = effective_source_package(ast, code, &root_package);

            for decl in &ast.declarations {
                match decl {
                    Declaration::Class(cls) => {
                        if cls.modifiers.contains(&Modifier::Extern) {
                            continue;
                        }
                        let cls_name = get_span_text(cls.name_span, code);
                        let decl_namespace = extract_namespace_path(&cls.namespace_path, code);
                        let effective_class_package =
                            compute_effective_package(&current_package_prefix, &decl_namespace);
                        let qualified_class_symbol =
                            qualify_with_package(&effective_class_package, cls_name);
                        if !cls.generic_params.is_empty() {
                            let template_src = get_span_text(cls.span, code).to_string();
                            let param_names = cls
                                .generic_params
                                .iter()
                                .map(|param_node| {
                                    get_span_text(param_node.name_span, code).to_string()
                                })
                                .collect();
                            generic_templates.push(ExportedGenericTemplate {
                                name: qualified_class_symbol,
                                parameter_names: param_names,
                                template_source: template_src,
                            });
                        } else {
                            let mut fields = Vec::new();
                            let mut methods = Vec::new();

                            let layout_opt = context.binding_artifacts.as_ref().and_then(|ba| {
                                ba.layouts.values().find(|layout| {
                                    layout.class_name == qualified_class_symbol
                                        || layout.class_name == cls_name
                                })
                            });

                            for member in &cls.members {
                                match member {
                                    ClassMember::Field(field_decl) => {
                                        let field_name =
                                            get_span_text(field_decl.name_span, code).to_string();
                                        let f_type = resolve_type_annotation(
                                            ast.source_id,
                                            code,
                                            &field_decl.field_type,
                                            sym_table,
                                        );
                                        let offset = layout_opt
                                            .and_then(|layout| {
                                                layout.field_offsets.get(&field_name)
                                            })
                                            .copied()
                                            .unwrap_or(8);
                                        let mods = field_decl
                                            .modifiers
                                            .iter()
                                            .filter_map(|&modifier| to_decl_modifier(modifier))
                                            .collect();
                                        fields.push(ExportedField {
                                            name: field_name,
                                            field_type: f_type,
                                            modifiers: mods,
                                            offset,
                                            attributes: retained_attrs_for(
                                                ast.source_id,
                                                field_decl.span,
                                            ),
                                        });
                                    }
                                    ClassMember::Method(method_declaration) => {
                                        let method_name =
                                            get_span_text(method_declaration.name_span, code)
                                                .to_string();

                                        // Skip private methods — they are implementation details
                                        // and must not appear in the extern class header.
                                        if method_declaration.modifiers.contains(&Modifier::Private)
                                        {
                                            continue;
                                        }

                                        // Skip destructor-named methods from extern headers;
                                        // destructors are not callable from extern code.
                                        if method_name.starts_with('~') {
                                            continue;
                                        }

                                        // Generic or variadic methods cannot be expressed as
                                        // bodiless extern prototypes — skip them from the class
                                        // stub and emit the whole class source as a generic
                                        // template so callers can use them via monomorphization.
                                        let has_variadic_param = method_declaration
                                            .parameters
                                            .iter()
                                            .any(|param| param.is_variadic);
                                        if !method_declaration.generic_params.is_empty()
                                            || has_variadic_param
                                        {
                                            continue;
                                        }

                                        let full_sym =
                                            format!("{qualified_class_symbol}::{method_name}");
                                        let ret_type = resolve_type_annotation(
                                            ast.source_id,
                                            code,
                                            &method_declaration.return_type,
                                            sym_table,
                                        );
                                        let params = method_declaration
                                            .parameters
                                            .iter()
                                            .map(|param| {
                                                let param_name =
                                                    get_span_text(param.name_span, code)
                                                        .to_string();
                                                let param_type = resolve_type_annotation(
                                                    ast.source_id,
                                                    code,
                                                    &param.param_type,
                                                    sym_table,
                                                );
                                                ExportedParameter {
                                                    name: param_name,
                                                    param_type,
                                                    default_value: param
                                                        .default_value
                                                        .as_ref()
                                                        .map(|expr| {
                                                            get_span_text(expr.span(), code)
                                                                .to_string()
                                                        }),
                                                    attributes: retained_attrs_for(
                                                        ast.source_id,
                                                        param.span,
                                                    ),
                                                }
                                            })
                                            .collect();
                                        let mods = method_declaration
                                            .modifiers
                                            .iter()
                                            .filter_map(|&modifier| to_decl_modifier(modifier))
                                            .collect();
                                        methods.push(ExportedFunction {
                                            symbol: full_sym,
                                            simple_name: method_name,
                                            modifiers: mods,
                                            parameters: params,
                                            return_type: ret_type,
                                            is_constructor: false,
                                            is_destructor: false,
                                            is_operator: false,
                                            attributes: retained_attrs_for(
                                                ast.source_id,
                                                method_declaration.span,
                                            ),
                                        });
                                    }
                                    ClassMember::Constructor(ctor) => {
                                        let arity = ctor.parameters.len();
                                        let full_sym = format!(
                                            "{qualified_class_symbol}::{CTOR_SYMBOL}/{arity}"
                                        );
                                        let params = ctor
                                            .parameters
                                            .iter()
                                            .map(|param| {
                                                let p_name = get_span_text(param.name_span, code)
                                                    .to_string();
                                                let p_type = resolve_type_annotation(
                                                    ast.source_id,
                                                    code,
                                                    &param.param_type,
                                                    sym_table,
                                                );
                                                ExportedParameter {
                                                    name: p_name,
                                                    param_type: p_type,
                                                    default_value: param
                                                        .default_value
                                                        .as_ref()
                                                        .map(|expr| {
                                                            get_span_text(expr.span(), code)
                                                                .to_string()
                                                        }),
                                                    attributes: retained_attrs_for(
                                                        ast.source_id,
                                                        param.span,
                                                    ),
                                                }
                                            })
                                            .collect();
                                        let mods = ctor
                                            .modifiers
                                            .iter()
                                            .filter_map(|&modifier| to_decl_modifier(modifier))
                                            .collect();
                                        methods.push(ExportedFunction {
                                            symbol: full_sym,
                                            simple_name: CTOR_SYMBOL.to_string(),
                                            modifiers: mods,
                                            parameters: params,
                                            return_type: Type::Primitive(PrimitiveKind::Void),
                                            is_constructor: true,
                                            is_destructor: false,
                                            is_operator: false,
                                            attributes: retained_attrs_for(
                                                ast.source_id,
                                                ctor.span,
                                            ),
                                        });
                                    }
                                    ClassMember::Destructor(_) => {
                                        // Destructors are implementation details and must not be
                                        // exported into extern class headers — they are not
                                        // callable from external code and would cause syntax
                                        // errors if emitted as bodiless extern declarations.
                                    }
                                    ClassMember::Operator(operator_declaration) => {
                                        let operator_text =
                                            get_span_text(operator_declaration.operator_span, code)
                                                .to_string();
                                        let op_name = op_member_name(&operator_text);
                                        let arity = operator_declaration.parameters.len();
                                        let full_sym =
                                            format!("{qualified_class_symbol}::{op_name}/{arity}");
                                        let ret_type = resolve_type_annotation(
                                            ast.source_id,
                                            code,
                                            &operator_declaration.return_type,
                                            sym_table,
                                        );
                                        let params = operator_declaration
                                            .parameters
                                            .iter()
                                            .map(|param| {
                                                let param_name =
                                                    get_span_text(param.name_span, code)
                                                        .to_string();
                                                let param_type = resolve_type_annotation(
                                                    ast.source_id,
                                                    code,
                                                    &param.param_type,
                                                    sym_table,
                                                );
                                                ExportedParameter {
                                                    name: param_name,
                                                    param_type,
                                                    default_value: param
                                                        .default_value
                                                        .as_ref()
                                                        .map(|expr| {
                                                            get_span_text(expr.span(), code)
                                                                .to_string()
                                                        }),
                                                    attributes: retained_attrs_for(
                                                        ast.source_id,
                                                        param.span,
                                                    ),
                                                }
                                            })
                                            .collect();
                                        let mods = operator_declaration
                                            .modifiers
                                            .iter()
                                            .filter_map(|&modifier| to_decl_modifier(modifier))
                                            .collect();
                                        methods.push(ExportedFunction {
                                            symbol: full_sym,
                                            simple_name: op_name,
                                            modifiers: mods,
                                            parameters: params,
                                            return_type: ret_type,
                                            is_constructor: false,
                                            is_destructor: false,
                                            is_operator: true,
                                            attributes: retained_attrs_for(
                                                ast.source_id,
                                                operator_declaration.span,
                                            ),
                                        });
                                    }
                                    _ => {}
                                }
                            }

                            let base_class = cls
                                .super_class
                                .as_ref()
                                .map(|sc| get_span_text(sc.span(), code).to_string());
                            let ifaces = cls
                                .interfaces
                                .iter()
                                .map(|iface| get_span_text(iface.span(), code).to_string())
                                .collect();
                            let mods = cls
                                .modifiers
                                .iter()
                                .filter_map(|&modifier| to_decl_modifier(modifier))
                                .collect();

                            exported_classes.push(ExportedClass {
                                symbol: qualified_class_symbol,
                                name: cls_name.to_string(),
                                modifiers: mods,
                                is_interface: false,
                                base_class,
                                interfaces: ifaces,
                                generic_parameters: Vec::new(),
                                fields,
                                methods,
                                attributes: retained_attrs_for(ast.source_id, cls.span),
                            });
                        }
                    }
                    Declaration::Method(method_declaration) => {
                        if method_declaration.modifiers.contains(&Modifier::Extern) {
                            continue;
                        }
                        // Skip private top-level functions from the export manifest.
                        if method_declaration.modifiers.contains(&Modifier::Private) {
                            continue;
                        }
                        let func_name =
                            get_span_text(method_declaration.name_span, code).to_string();
                        let arity = method_declaration.parameters.len();
                        let full_sym = if current_package_prefix.is_empty() {
                            format!("{func_name}/{arity}")
                        } else {
                            format!("{current_package_prefix}::{func_name}/{arity}")
                        };
                        let ret_type = resolve_type_annotation(
                            ast.source_id,
                            code,
                            &method_declaration.return_type,
                            sym_table,
                        );
                        let params = method_declaration
                            .parameters
                            .iter()
                            .map(|param_node| {
                                let param_name =
                                    get_span_text(param_node.name_span, code).to_string();
                                let param_type = resolve_type_annotation(
                                    ast.source_id,
                                    code,
                                    &param_node.param_type,
                                    sym_table,
                                );
                                ExportedParameter {
                                    name: param_name,
                                    param_type,
                                    default_value: param_node
                                        .default_value
                                        .as_ref()
                                        .map(|expr| get_span_text(expr.span(), code).to_string()),
                                    attributes: retained_attrs_for(ast.source_id, param_node.span),
                                }
                            })
                            .collect();
                        let mods = method_declaration
                            .modifiers
                            .iter()
                            .filter_map(|&modifier| to_decl_modifier(modifier))
                            .collect();
                        exported_functions.push(ExportedFunction {
                            symbol: full_sym,
                            simple_name: func_name,
                            modifiers: mods,
                            parameters: params,
                            return_type: ret_type,
                            is_constructor: false,
                            is_destructor: false,
                            is_operator: false,
                            attributes: retained_attrs_for(ast.source_id, method_declaration.span),
                        });
                    }
                    Declaration::Field(field_declaration) => {
                        if field_declaration.modifiers.contains(&Modifier::Extern) {
                            continue;
                        }
                        let var_name = get_span_text(field_declaration.name_span, code).to_string();
                        let var_type = resolve_type_annotation(
                            ast.source_id,
                            code,
                            &field_declaration.field_type,
                            sym_table,
                        );
                        let qualified_static_symbol = if current_package_prefix.is_empty() {
                            var_name.clone()
                        } else {
                            format!("{current_package_prefix}::{var_name}")
                        };
                        let slot = static_layout
                            .lookup_slot(&qualified_static_symbol)
                            .or_else(|| static_layout.lookup_slot(&var_name))
                            .unwrap_or(0);
                        let mods = field_declaration
                            .modifiers
                            .iter()
                            .filter_map(|&modifier| to_decl_modifier(modifier))
                            .collect();
                        exported_statics.push(ExportedStatic {
                            symbol: qualified_static_symbol,
                            name: var_name,
                            var_type,
                            modifiers: mods,
                            slot,
                        });
                    }
                    Declaration::Interface(interface_declaration) => {
                        if interface_declaration.modifiers.contains(&Modifier::Extern) {
                            continue;
                        }
                        let iface_name =
                            get_span_text(interface_declaration.name_span, code).to_string();

                        // Generic interfaces (e.g. IIterator<T>, IMap<K,V>) cannot be represented
                        // as non-generic extern class stubs — emit their full source as a generic
                        // template so downstream consumers can monomorphize them correctly.
                        if !interface_declaration.generic_params.is_empty() {
                            let template_source =
                                get_span_text(interface_declaration.span, code).to_string();
                            let parameter_names = interface_declaration
                                .generic_params
                                .iter()
                                .map(|generic_param| {
                                    get_span_text(generic_param.name_span, code).to_string()
                                })
                                .collect();
                            let qualified_template_name = if current_package_prefix.is_empty() {
                                iface_name.clone()
                            } else {
                                format!("{current_package_prefix}::{iface_name}")
                            };
                            generic_templates.push(ExportedGenericTemplate {
                                name: qualified_template_name,
                                parameter_names,
                                template_source,
                            });
                            continue;
                        }

                        let mut methods = Vec::new();
                        for method_declaration in &interface_declaration.methods {
                            let func_name =
                                get_span_text(method_declaration.name_span, code).to_string();
                            let arity = method_declaration.parameters.len();
                            let full_sym = format!("{iface_name}::{func_name}/{arity}");
                            let ret_type = resolve_type_annotation(
                                ast.source_id,
                                code,
                                &method_declaration.return_type,
                                sym_table,
                            );
                            let params = method_declaration
                                .parameters
                                .iter()
                                .map(|param| {
                                    let param_name =
                                        get_span_text(param.name_span, code).to_string();
                                    let param_type = resolve_type_annotation(
                                        ast.source_id,
                                        code,
                                        &param.param_type,
                                        sym_table,
                                    );
                                    ExportedParameter {
                                        name: param_name,
                                        param_type,
                                        default_value: param.default_value.as_ref().map(|expr| {
                                            get_span_text(expr.span(), code).to_string()
                                        }),
                                        attributes: retained_attrs_for(ast.source_id, param.span),
                                    }
                                })
                                .collect();
                            let mods = method_declaration
                                .modifiers
                                .iter()
                                .filter_map(|&modifier| to_decl_modifier(modifier))
                                .collect();
                            methods.push(ExportedFunction {
                                symbol: full_sym,
                                simple_name: func_name,
                                modifiers: mods,
                                parameters: params,
                                return_type: ret_type,
                                is_constructor: false,
                                is_destructor: false,
                                is_operator: false,
                                attributes: retained_attrs_for(
                                    ast.source_id,
                                    method_declaration.span,
                                ),
                            });
                        }
                        let mods = interface_declaration
                            .modifiers
                            .iter()
                            .filter_map(|&modifier| to_decl_modifier(modifier))
                            .collect();
                        let qualified_iface_symbol = if current_package_prefix.is_empty() {
                            iface_name.clone()
                        } else {
                            format!("{current_package_prefix}::{iface_name}")
                        };
                        exported_classes.push(ExportedClass {
                            symbol: qualified_iface_symbol,
                            name: iface_name,
                            modifiers: mods,
                            is_interface: true,
                            base_class: None,
                            interfaces: Vec::new(),
                            generic_parameters: Vec::new(),
                            fields: Vec::new(),
                            methods,
                            attributes: retained_attrs_for(
                                ast.source_id,
                                interface_declaration.span,
                            ),
                        });
                    }
                    Declaration::Enum(enum_declaration) => {
                        if enum_declaration.modifiers.contains(&Modifier::Extern) {
                            continue;
                        }
                        let enum_name = get_span_text(enum_declaration.name_span, code).to_string();
                        let mut variants = Vec::new();
                        for variant in &enum_declaration.variants {
                            let variant_name = get_span_text(variant.name_span, code).to_string();
                            let explicit_disc =
                                variant.explicit_value.as_ref().and_then(|expr| match expr {
                                    Expression::Literal {
                                        value: LiteralValue::Int(val),
                                        ..
                                    } => Some(*val),
                                    _ => None,
                                });
                            variants.push((variant_name, explicit_disc));
                        }
                        let mods = enum_declaration
                            .modifiers
                            .iter()
                            .filter_map(|&modifier| to_decl_modifier(modifier))
                            .collect();
                        let qualified_enum_name = if current_package_prefix.is_empty() {
                            enum_name.clone()
                        } else {
                            format!("{current_package_prefix}::{enum_name}")
                        };
                        exported_enums.push(ExportedEnum {
                            name: qualified_enum_name,
                            modifiers: mods,
                            variants,
                            attributes: retained_attrs_for(ast.source_id, enum_declaration.span),
                        });
                    }
                    _ => {}
                }
            }
        }
    }

    let constant_pool = pool.finish();
    let mut program = BinaryProgram::new();
    program.functions = all_functions;
    program.classes = compiled_classes;
    program.attributes = build_attribute_metadata_table(
        &program.classes,
        &program.functions,
        sym_table,
        resolved_attrs,
    );
    if !program.attributes.is_empty() {
        program.flags |= solix_common::bytecode::FLAG_HAS_ATTRIBUTES;
    }
    program.source_files = context.source_names.clone();
    program.static_space_size = static_layout.static_space_size;
    program.static_symbols_map = static_layout.static_symbols_map;
    program.constant_pool = constant_pool;
    program.dynamic_libraries = context.options.dynamic_libraries.clone();
    // Resolve @EntryPoint candidates from local functions, linked dependencies, and manifest/CLI
    // entrypoint (treated as virtual @EntryPoint(0)).
    let mut entry_candidates: Vec<(Option<u32>, String, i32)> = Vec::new();
    let mut seen_entry_indices: HashSet<usize> = HashSet::new();
    let mut seen_entry_symbols: HashSet<String> = HashSet::new();
    for (function_index, function) in program.functions.iter().enumerate() {
        let func_base = function
            .symbol
            .split('(')
            .next()
            .unwrap_or(&function.symbol);
        let attr_priority = resolved_attrs
            .by_method_fqn
            .get(&function.symbol)
            .or_else(|| resolved_attrs.by_method_fqn.get(func_base))
            .and_then(|recs| crate::phases::binder::attributes::extract_entry_point_priority(recs));
        if let Some(priority) = attr_priority {
            seen_entry_indices.insert(function_index);
            seen_entry_symbols.insert(function.symbol.clone());
            entry_candidates.push((
                Some(function_index as u32),
                function.symbol.clone(),
                priority,
            ));
        }
    }
    for (dep_symbol, dep_priority) in
        super::ast_dce::collect_dependency_entry_points(&context.options.dependency_binaries)
    {
        if seen_entry_symbols.insert(dep_symbol.clone()) {
            entry_candidates.push((None, dep_symbol, dep_priority));
        }
    }
    if let Some(target_entry) = &context.options.entry_point {
        let target_base = target_entry.split('(').next().unwrap_or(target_entry);
        let mut matched_local = false;
        for (function_index, function) in program.functions.iter().enumerate() {
            let func_base = function
                .symbol
                .split('(')
                .next()
                .unwrap_or(&function.symbol);
            if function.symbol == *target_entry
                || func_base == target_base
                || func_base.ends_with(&format!("::{target_base}"))
                || target_base.ends_with(&format!("::{func_base}"))
            {
                if seen_entry_indices.insert(function_index) {
                    seen_entry_symbols.insert(function.symbol.clone());
                    entry_candidates.push((
                        Some(function_index as u32),
                        function.symbol.clone(),
                        0,
                    ));
                }
                matched_local = true;
                break;
            }
        }
        if !matched_local && seen_entry_symbols.insert(target_entry.clone()) {
            'dep_search: for dep_program in &context.options.dependency_binaries {
                for function in &dep_program.functions {
                    let func_base = function
                        .symbol
                        .split('(')
                        .next()
                        .unwrap_or(&function.symbol);
                    if function.symbol == *target_entry
                        || func_base == target_base
                        || func_base.ends_with(&format!("::{target_base}"))
                        || target_base.ends_with(&format!("::{func_base}"))
                    {
                        entry_candidates.push((None, function.symbol.clone(), 0));
                        break 'dep_search;
                    }
                }
            }
        }
    }

    let mut tied_entry_points = false;
    if !entry_candidates.is_empty() {
        let max_priority = entry_candidates
            .iter()
            .map(|(_, _, priority)| *priority)
            .max()
            .unwrap_or(0);
        let winners: Vec<&(Option<u32>, String, i32)> = entry_candidates
            .iter()
            .filter(|(_, _, priority)| *priority == max_priority)
            .collect();
        if winners.len() == 1 {
            program.entry_point_id = winners[0].0;
            program.entry_point_symbol = Some(winners[0].1.clone());
        } else {
            // Tie at highest priority: leave entry_point unset so runtime specifies --entry.
            tied_entry_points = true;
            program.entry_point_id = None;
            program.entry_point_symbol = None;
        }
    } else {
        for (function_index, function) in program.functions.iter().enumerate() {
            let func_base = function
                .symbol
                .split('(')
                .next()
                .unwrap_or(&function.symbol);
            if func_base == "main" || func_base.ends_with("::main") {
                program.entry_point_id = Some(function_index as u32);
                program.entry_point_symbol = Some(function.symbol.clone());
                break;
            }
        }
    }
    program.entry_point = program.entry_point_symbol.clone();

    if (context.options.target_kind == solix_common::TargetKind::Executable
        || context.options.strip_dead_code)
        && program.entry_point_id.is_none()
        && program.entry_point_symbol.is_none()
        && !tied_entry_points
    {
        return Err(EmissionError::MissingEntryPoint {
            entry_symbol: context
                .options
                .entry_point
                .clone()
                .unwrap_or_else(|| "main".to_string()),
        });
    }

    // Pre-calculate exact 1-based line and column coordinates for local functions before
    // static linking merges pre-compiled dependency functions with separate source tables.
    // Compute line_starting_offsets once per source file rather than once per function.
    let line_offsets_by_source: Vec<Vec<usize>> = context
        .sources
        .iter()
        .map(|source_content| {
            let mut offsets = Vec::with_capacity(source_content.len() / 32 + 2);
            offsets.push(0);
            for (byte_offset, character_byte) in source_content.bytes().enumerate() {
                if character_byte == b'\n' {
                    offsets.push(byte_offset + 1);
                }
            }
            offsets
        })
        .collect();

    for compiled_function in &mut program.functions {
        // Apply method-level then class-level attribute flags and JIT recommendation.
        let mut combined_records = Vec::new();
        if let Some((class_prefix, _)) = compiled_function.symbol.rsplit_once("::")
            && let Some(class_recs) = resolved_attrs.by_class_fqn.get(class_prefix)
        {
            combined_records.extend(class_recs.iter().cloned());
        }
        if let Some(method_recs) = resolved_attrs.by_method_fqn.get(&compiled_function.symbol) {
            combined_records.extend(method_recs.iter().cloned());
        } else if let Some(bare_sym) = compiled_function.symbol.split('(').next()
            && let Some(method_recs) = resolved_attrs.by_method_fqn.get(bare_sym)
        {
            combined_records.extend(method_recs.iter().cloned());
        }
        if !combined_records.is_empty() {
            compiled_function.attr_flags |=
                crate::phases::binder::attributes::compute_attr_flags(&combined_records);
        }
        compiled_function.jit_mode =
            crate::phases::binder::attributes::extract_jit_mode_hint(&combined_records)
                .unwrap_or(context.options.jit_mode);
        if context.options.debug_symbols {
            let source_index = compiled_function.source_id as usize;
            if let Some(line_starting_offsets) = line_offsets_by_source.get(source_index) {
                for source_entry in &mut compiled_function.source_map {
                    let token_start_offset = source_entry.span.start as usize;
                    let found_line_index =
                        match line_starting_offsets.binary_search(&token_start_offset) {
                            Ok(exact_line) => exact_line,
                            Err(insertion_point) => insertion_point.saturating_sub(1),
                        };
                    source_entry.line = (found_line_index + 1) as u32;
                    source_entry.column = (token_start_offset
                        .saturating_sub(line_starting_offsets[found_line_index])
                        + 1) as u32;
                }
            }

            for local_debug_entry in &mut compiled_function.local_variables {
                if local_debug_entry.end_pc == u32::MAX {
                    local_debug_entry.end_pc = compiled_function.instructions.len() as u32;
                }
            }
        } else {
            compiled_function.source_map.clear();
            compiled_function.local_variables.clear();
        }
    }

    let is_static_mode = context.options.link_mode == crate::CompilationContext::LinkMode::Static;
    let recorded_extern_arrays = extern_array_elem_symbols_by_name.into_inner();
    let mut extern_array_elem_symbols: HashMap<(usize, usize), String> = HashMap::new();
    if !recorded_extern_arrays.is_empty() {
        let mut func_indices_by_symbol: HashMap<&str, Vec<usize>> = HashMap::new();
        for (func_idx, func) in program.functions.iter().enumerate() {
            func_indices_by_symbol
                .entry(func.symbol.as_str())
                .or_default()
                .push(func_idx);
        }
        for ((func_symbol, inst_pc), extern_class_symbol) in recorded_extern_arrays {
            if let Some(indices) = func_indices_by_symbol.get(func_symbol.as_str()) {
                for &func_idx in indices {
                    extern_array_elem_symbols
                        .insert((func_idx, inst_pc), extern_class_symbol.clone());
                }
            }
        }
    }
    program.set_target_kind(context.options.target_kind);
    super::reachability::apply_reachability_and_static_linking_with_extern_arrays(
        &mut program,
        &context.options.dependency_binaries,
        is_static_mode,
        extern_array_elem_symbols,
    )?;
    ensure_function_count_fits_call_targets(program.functions.len())?;

    program.package_name = context.options.package_name.clone();
    program.package_version = context.options.package_version.clone();
    program.package_description = context.options.package_description.clone();

    let mut dependencies: Vec<solix_common::solver::DependencyRequirement> = if is_static_mode {
        Vec::new()
    } else {
        let mut dynamic_dependencies: Vec<solix_common::solver::DependencyRequirement> =
            context.dependencies_map.values().cloned().collect();
        dynamic_dependencies
            .sort_by(|requirement_a, requirement_b| requirement_a.name.cmp(&requirement_b.name));
        dynamic_dependencies
    };

    let (public_api_ast, exported_ast_bytes) = if context.options.emit_export_metadata {
        crate::phases::export_api::generate_public_api_ast(context)
    } else {
        (solix_common::bytecode::PublicApiAst::default(), Vec::new())
    };
    for public_dep in &public_api_ast.public_dependencies {
        if !dependencies
            .iter()
            .any(|existing| existing.name == public_dep.name)
        {
            dependencies.push(public_dep.clone());
        }
    }

    program.build_profile = context.options.profile.to_string();
    program.exported_ast_bytes = exported_ast_bytes.clone();
    program.set_target_kind(context.options.target_kind);
    program.set_thread_mode(context.options.thread_mode);
    program.set_recommended_heap_size(context.options.heap_size);
    program.set_recommended_rate_limit(context.options.rate_limit);
    program.set_has_export_ast(context.options.emit_export_metadata);

    program.export_manifest = ExportManifest {
        entry_point: program.entry_point.clone(),
        package_name: program.package_name.clone(),
        package_version: program.package_version.clone(),
        package_description: program.package_description.clone(),
        build_profile: program.build_profile.clone(),
        native_library_checksums: program.native_library_checksums.clone(),
        dependencies,
        dynamic_libraries: program.dynamic_libraries.clone(),
        exported_classes,
        exported_enums,
        exported_functions,
        exported_statics,
        generic_templates,
        source_files: context.source_names.clone(),
        exported_ast_bytes,
        target_kind: context.options.target_kind,
    };

    Ok(EmissionArtifacts {
        functions_by_source,
        program,
    })
}

fn collect_static_declarations(
    ast: &ProgramAst,
    sources: &[String],
    root_package: &str,
    decls: &mut Vec<StaticVariableDecl>,
) {
    let src_idx = ast.source_id as usize;
    if src_idx >= sources.len() {
        return;
    }
    let code = &sources[src_idx];
    let file_pkg = effective_source_package(ast, code, root_package);

    for decl in &ast.declarations {
        match decl {
            Declaration::Class(cls) => {
                if cls.modifiers.contains(&Modifier::Extern) {
                    continue;
                }
                let cls_name = get_span_text(cls.name_span, code);
                let decl_ns = extract_namespace_path(&cls.namespace_path, code);
                let eff_pkg = compute_effective_package(&file_pkg, &decl_ns);
                let qualified_cls = qualify_with_package(&eff_pkg, cls_name);
                for member in &cls.members {
                    if let ClassMember::Field(field) = member
                        && !field.modifiers.contains(&Modifier::Extern)
                        && (field.modifiers.contains(&Modifier::Static)
                            || field.modifiers.contains(&Modifier::Const))
                    {
                        let field_name = get_span_text(field.name_span, code);
                        let full_sym = format!("{qualified_cls}::{field_name}");
                        decls.push(StaticVariableDecl {
                            symbol: full_sym,
                            span: field.span,
                            initializer: field.initializer.clone(),
                            is_top_level: false,
                        });
                    }
                }
            }
            Declaration::Field(field) => {
                if field.modifiers.contains(&Modifier::Extern) {
                    continue;
                }
                let field_name = get_span_text(field.name_span, code);
                let full_sym = qualify_with_package(&file_pkg, field_name);
                decls.push(StaticVariableDecl {
                    symbol: full_sym,
                    span: field.span,
                    initializer: field.initializer.clone(),
                    is_top_level: true,
                });
            }
            _ => {}
        }
    }
}

fn collect_classes(declarations: &[Declaration]) -> Vec<&ClassDeclaration> {
    let mut classes = Vec::new();
    for decl in declarations {
        if let Declaration::Class(cls) = decl {
            classes.push(cls);
            for member in &cls.members {
                if let ClassMember::Class(nested) = member {
                    classes.push(nested);
                }
            }
        }
    }
    classes
}

fn collect_generic_calls_in_expression(
    expression: &Expression,
    sources: &[String],
    node_types: &HashMap<Span, Type>,
    substitutions: Option<&HashMap<String, String>>,
    invocations: &mut HashMap<(String, String), Vec<String>>,
) {
    match expression {
        Expression::MethodCall {
            callee,
            generic_arguments,
            arguments,
            ..
        } => {
            if !generic_arguments.is_empty() {
                let argument_strings: Vec<String> = generic_arguments
                    .iter()
                    .map(|argument| {
                        let raw =
                            get_span_text(argument.span(), &sources[argument.span().id as usize]);
                        substitutions
                            .and_then(|subs| subs.get(raw))
                            .cloned()
                            .unwrap_or_else(|| raw.to_string())
                    })
                    .collect();
                let joined_arguments = argument_strings.join(", ");
                match callee.as_ref() {
                    Expression::MemberAccess {
                        object,
                        member_span,
                        ..
                    } => {
                        let object_name =
                            get_span_text(object.span(), &sources[object.span().id as usize]);
                        let method_name =
                            get_span_text(*member_span, &sources[member_span.id as usize]);
                        let mut candidate_keys = vec![object_name.to_string()];
                        if let Some(Type::Class {
                            symbol_name,
                            type_arguments,
                        }) = node_types.get(&object.span())
                        {
                            let full_obj = if type_arguments.is_empty() {
                                symbol_name.clone()
                            } else {
                                let args_joined = type_arguments
                                    .iter()
                                    .map(|arg| arg.to_string())
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                format!("{symbol_name}<{args_joined}>")
                            };
                            let simple_base = extract_simple_class_name(symbol_name);
                            let simple_obj = if type_arguments.is_empty() {
                                simple_base.clone()
                            } else {
                                let args_joined = type_arguments
                                    .iter()
                                    .map(|arg| arg.to_string())
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                format!("{simple_base}<{args_joined}>")
                            };
                            candidate_keys.push(full_obj);
                            candidate_keys.push(simple_obj);
                            candidate_keys.push(symbol_name.clone());
                            candidate_keys.push(simple_base);
                        }
                        for key in candidate_keys {
                            let entry = invocations
                                .entry((key, method_name.to_string()))
                                .or_default();
                            if !entry.contains(&joined_arguments) {
                                entry.push(joined_arguments.clone());
                            }
                        }
                    }
                    Expression::Identifier { span } => {
                        let method_name = get_span_text(*span, &sources[span.id as usize]);
                        let entry = invocations
                            .entry((String::new(), method_name.to_string()))
                            .or_default();
                        if !entry.contains(&joined_arguments) {
                            entry.push(joined_arguments);
                        }
                    }
                    _ => {}
                }
            }
            collect_generic_calls_in_expression(
                callee,
                sources,
                node_types,
                substitutions,
                invocations,
            );
            for argument in arguments {
                collect_generic_calls_in_expression(
                    argument,
                    sources,
                    node_types,
                    substitutions,
                    invocations,
                );
            }
        }
        Expression::Binary { left, right, .. } => {
            collect_generic_calls_in_expression(
                left,
                sources,
                node_types,
                substitutions,
                invocations,
            );
            collect_generic_calls_in_expression(
                right,
                sources,
                node_types,
                substitutions,
                invocations,
            );
        }
        Expression::Unary { operand, .. } => {
            collect_generic_calls_in_expression(
                operand,
                sources,
                node_types,
                substitutions,
                invocations,
            );
        }
        Expression::Assignment { target, value, .. } => {
            collect_generic_calls_in_expression(
                target,
                sources,
                node_types,
                substitutions,
                invocations,
            );
            collect_generic_calls_in_expression(
                value,
                sources,
                node_types,
                substitutions,
                invocations,
            );
        }
        Expression::MemberAccess { object, .. } => {
            collect_generic_calls_in_expression(
                object,
                sources,
                node_types,
                substitutions,
                invocations,
            );
        }
        Expression::ArrayAccess { array, index, .. } => {
            collect_generic_calls_in_expression(
                array,
                sources,
                node_types,
                substitutions,
                invocations,
            );
            collect_generic_calls_in_expression(
                index,
                sources,
                node_types,
                substitutions,
                invocations,
            );
        }
        Expression::ArrayCreation { size, .. } => {
            collect_generic_calls_in_expression(
                size,
                sources,
                node_types,
                substitutions,
                invocations,
            );
        }
        Expression::ArrayLiteral { elements, .. } | Expression::TupleCreation { elements, .. } => {
            for element in elements {
                collect_generic_calls_in_expression(
                    element,
                    sources,
                    node_types,
                    substitutions,
                    invocations,
                );
            }
        }
        Expression::NewInstance { arguments, .. } => {
            for argument in arguments {
                collect_generic_calls_in_expression(
                    argument,
                    sources,
                    node_types,
                    substitutions,
                    invocations,
                );
            }
        }
        Expression::Cast {
            expression: inner, ..
        }
        | Expression::Instanceof {
            expression: inner, ..
        } => {
            collect_generic_calls_in_expression(
                inner,
                sources,
                node_types,
                substitutions,
                invocations,
            );
        }
        Expression::Ternary {
            condition,
            then_branch,
            else_branch,
            ..
        } => {
            collect_generic_calls_in_expression(
                condition,
                sources,
                node_types,
                substitutions,
                invocations,
            );
            collect_generic_calls_in_expression(
                then_branch,
                sources,
                node_types,
                substitutions,
                invocations,
            );
            collect_generic_calls_in_expression(
                else_branch,
                sources,
                node_types,
                substitutions,
                invocations,
            );
        }
        Expression::Block {
            statements, result, ..
        } => {
            for statement in statements {
                collect_generic_calls_in_statement(
                    statement,
                    sources,
                    node_types,
                    substitutions,
                    invocations,
                );
            }
            if let Some(result_expression) = result {
                collect_generic_calls_in_expression(
                    result_expression,
                    sources,
                    node_types,
                    substitutions,
                    invocations,
                );
            }
        }
        _ => {}
    }
}

fn collect_generic_calls_in_statement(
    statement: &Statement,
    sources: &[String],
    node_types: &HashMap<Span, Type>,
    substitutions: Option<&HashMap<String, String>>,
    invocations: &mut HashMap<(String, String), Vec<String>>,
) {
    match statement {
        Statement::Block(block_statement) => {
            for nested in &block_statement.statements {
                collect_generic_calls_in_statement(
                    nested,
                    sources,
                    node_types,
                    substitutions,
                    invocations,
                );
            }
        }
        Statement::If(if_statement) => {
            collect_generic_calls_in_expression(
                &if_statement.condition,
                sources,
                node_types,
                substitutions,
                invocations,
            );
            collect_generic_calls_in_statement(
                &if_statement.then_branch,
                sources,
                node_types,
                substitutions,
                invocations,
            );
            if let Some(ref else_branch) = if_statement.else_branch {
                collect_generic_calls_in_statement(
                    else_branch,
                    sources,
                    node_types,
                    substitutions,
                    invocations,
                );
            }
        }
        Statement::While(while_statement) => {
            collect_generic_calls_in_expression(
                &while_statement.condition,
                sources,
                node_types,
                substitutions,
                invocations,
            );
            collect_generic_calls_in_statement(
                &while_statement.body,
                sources,
                node_types,
                substitutions,
                invocations,
            );
        }
        Statement::DoWhile(do_while_statement) => {
            collect_generic_calls_in_statement(
                &do_while_statement.body,
                sources,
                node_types,
                substitutions,
                invocations,
            );
            collect_generic_calls_in_expression(
                &do_while_statement.condition,
                sources,
                node_types,
                substitutions,
                invocations,
            );
        }
        Statement::For(for_statement) => {
            if let Some(ref initializer) = for_statement.initializer {
                collect_generic_calls_in_statement(
                    initializer,
                    sources,
                    node_types,
                    substitutions,
                    invocations,
                );
            }
            if let Some(ref condition) = for_statement.condition {
                collect_generic_calls_in_expression(
                    condition,
                    sources,
                    node_types,
                    substitutions,
                    invocations,
                );
            }
            if let Some(ref update) = for_statement.update {
                collect_generic_calls_in_expression(
                    update,
                    sources,
                    node_types,
                    substitutions,
                    invocations,
                );
            }
            collect_generic_calls_in_statement(
                &for_statement.body,
                sources,
                node_types,
                substitutions,
                invocations,
            );
        }
        Statement::Switch(switch_statement) => {
            collect_generic_calls_in_expression(
                &switch_statement.discriminant,
                sources,
                node_types,
                substitutions,
                invocations,
            );
            for switch_case in &switch_statement.cases {
                collect_generic_calls_in_expression(
                    &switch_case.case_value,
                    sources,
                    node_types,
                    substitutions,
                    invocations,
                );
                for case_statement in &switch_case.statements {
                    collect_generic_calls_in_statement(
                        case_statement,
                        sources,
                        node_types,
                        substitutions,
                        invocations,
                    );
                }
            }
        }
        Statement::Try(try_statement) => {
            for try_stmt in &try_statement.try_block.statements {
                collect_generic_calls_in_statement(
                    try_stmt,
                    sources,
                    node_types,
                    substitutions,
                    invocations,
                );
            }
            for catch_clause in &try_statement.catch_clauses {
                for catch_stmt in &catch_clause.block.statements {
                    collect_generic_calls_in_statement(
                        catch_stmt,
                        sources,
                        node_types,
                        substitutions,
                        invocations,
                    );
                }
            }
            if let Some(ref finally_block) = try_statement.finally_block {
                for finally_stmt in &finally_block.statements {
                    collect_generic_calls_in_statement(
                        finally_stmt,
                        sources,
                        node_types,
                        substitutions,
                        invocations,
                    );
                }
            }
        }
        Statement::Throw(throw_statement) => {
            collect_generic_calls_in_expression(
                &throw_statement.expression,
                sources,
                node_types,
                substitutions,
                invocations,
            );
        }
        Statement::Return(return_statement) => {
            if let Some(ref value) = return_statement.value {
                collect_generic_calls_in_expression(
                    value,
                    sources,
                    node_types,
                    substitutions,
                    invocations,
                );
            }
        }
        Statement::VariableDeclaration(variable_statement) => {
            if let Some(ref initializer) = variable_statement.initializer {
                collect_generic_calls_in_expression(
                    initializer,
                    sources,
                    node_types,
                    substitutions,
                    invocations,
                );
            }
        }
        Statement::Expression(expression_statement) => {
            collect_generic_calls_in_expression(
                &expression_statement.expression,
                sources,
                node_types,
                substitutions,
                invocations,
            );
        }
        Statement::Assert(assert_statement) => {
            collect_generic_calls_in_expression(
                &assert_statement.condition,
                sources,
                node_types,
                substitutions,
                invocations,
            );
            if let Some(ref message) = assert_statement.message {
                collect_generic_calls_in_expression(
                    message,
                    sources,
                    node_types,
                    substitutions,
                    invocations,
                );
            }
        }
        Statement::Exit(exit_statement) => {
            collect_generic_calls_in_expression(
                &exit_statement.code,
                sources,
                node_types,
                substitutions,
                invocations,
            );
        }
        Statement::Declaration(declaration) => match declaration {
            Declaration::Method(method_declaration) => {
                if let Some(ref body) = method_declaration.body {
                    for stmt in &body.statements {
                        collect_generic_calls_in_statement(
                            stmt,
                            sources,
                            node_types,
                            substitutions,
                            invocations,
                        );
                    }
                }
            }
            Declaration::Class(class_declaration) => {
                for member in &class_declaration.members {
                    match member {
                        ClassMember::Method(method_declaration) => {
                            if let Some(ref body) = method_declaration.body {
                                for stmt in &body.statements {
                                    collect_generic_calls_in_statement(
                                        stmt,
                                        sources,
                                        node_types,
                                        substitutions,
                                        invocations,
                                    );
                                }
                            }
                        }
                        ClassMember::Constructor(constructor_declaration) => {
                            for stmt in &constructor_declaration.body.statements {
                                collect_generic_calls_in_statement(
                                    stmt,
                                    sources,
                                    node_types,
                                    substitutions,
                                    invocations,
                                );
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        },
        _ => {}
    }
}

fn collect_generic_calls_in_ast(
    ast: &ProgramAst,
    sources: &[String],
    node_types: &HashMap<Span, Type>,
    invocations: &mut HashMap<(String, String), Vec<String>>,
) {
    for declaration in &ast.declarations {
        match declaration {
            Declaration::Method(method_declaration) => {
                if let Some(ref body) = method_declaration.body {
                    for statement in &body.statements {
                        collect_generic_calls_in_statement(
                            statement,
                            sources,
                            node_types,
                            None,
                            invocations,
                        );
                    }
                }
            }
            Declaration::Class(class_declaration) => {
                for member in &class_declaration.members {
                    match member {
                        ClassMember::Method(method_declaration) => {
                            if let Some(ref body) = method_declaration.body {
                                for statement in &body.statements {
                                    collect_generic_calls_in_statement(
                                        statement,
                                        sources,
                                        node_types,
                                        None,
                                        invocations,
                                    );
                                }
                            }
                        }
                        ClassMember::Constructor(constructor_declaration) => {
                            for statement in &constructor_declaration.body.statements {
                                collect_generic_calls_in_statement(
                                    statement,
                                    sources,
                                    node_types,
                                    None,
                                    invocations,
                                );
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
}

fn collect_generic_calls_in_monomorphized_class(
    mono_cls: &ClassDeclaration,
    symbol_table: &SymbolTable,
    sources: &[String],
    node_types: &HashMap<Span, Type>,
    invocations: &mut HashMap<(String, String), Vec<String>>,
) {
    let mut substitutions = HashMap::new();
    let mangled_name = mono_cls
        .resolved_symbol_id
        .map(SymbolId)
        .and_then(|id| symbol_table.get_symbol(id))
        .map(|entry| entry.fully_qualified_name.clone())
        .unwrap_or_default();
    if let Some((_, args_part)) = mangled_name.split_once('<')
        && let Some(args_str) = args_part.strip_suffix('>')
    {
        let args: Vec<&str> = args_str
            .split(',')
            .map(|arg_text| arg_text.trim())
            .collect();
        if args.len() == 1 {
            substitutions.insert("T".to_string(), args[0].to_string());
            substitutions.insert("K".to_string(), args[0].to_string());
            substitutions.insert("V".to_string(), args[0].to_string());
            substitutions.insert("E".to_string(), args[0].to_string());
        } else if args.len() == 2 {
            substitutions.insert("K".to_string(), args[0].to_string());
            substitutions.insert("V".to_string(), args[1].to_string());
            substitutions.insert("T".to_string(), args[0].to_string());
            substitutions.insert("U".to_string(), args[1].to_string());
            substitutions.insert("E".to_string(), args[1].to_string());
        } else if args.len() >= 3 {
            substitutions.insert("T".to_string(), args[0].to_string());
            substitutions.insert("U".to_string(), args[1].to_string());
            substitutions.insert("V".to_string(), args[2].to_string());
            substitutions.insert("K".to_string(), args[0].to_string());
            substitutions.insert("E".to_string(), args[2].to_string());
        }
    }
    let subs_ref = (!substitutions.is_empty()).then_some(&substitutions);
    for member in &mono_cls.members {
        match member {
            ClassMember::Method(method_decl) => {
                if let Some(ref body) = method_decl.body {
                    for statement in &body.statements {
                        collect_generic_calls_in_statement(
                            statement,
                            sources,
                            node_types,
                            subs_ref,
                            invocations,
                        );
                    }
                }
            }
            ClassMember::Constructor(ctor) => {
                for statement in &ctor.body.statements {
                    collect_generic_calls_in_statement(
                        statement,
                        sources,
                        node_types,
                        subs_ref,
                        invocations,
                    );
                }
            }
            ClassMember::Destructor(dtor) => {
                for statement in &dtor.body.statements {
                    collect_generic_calls_in_statement(
                        statement,
                        sources,
                        node_types,
                        subs_ref,
                        invocations,
                    );
                }
            }
            _ => {}
        }
    }
}

fn index_function_symbols(
    ast: &ProgramAst,
    sources: &[String],
    root_package: &str,
    function_ids: &mut HashMap<String, u32>,
    next_func_id: &mut u32,
    generic_invocations: &HashMap<(String, String), Vec<String>>,
) {
    let source_index = ast.source_id as usize;
    if source_index >= sources.len() {
        return;
    }
    let source_code = &sources[source_index];

    let raw_file_package = effective_source_package(ast, source_code, root_package);

    for declaration in &ast.declarations {
        if let Declaration::Method(method_declaration) = declaration {
            if method_declaration.modifiers.contains(&Modifier::Extern) {
                continue;
            }
            let method_name = get_span_text(method_declaration.name_span, source_code);
            let decl_namespace =
                extract_namespace_path(&method_declaration.namespace_path, source_code);
            let effective_package = compute_effective_package(&raw_file_package, &decl_namespace);

            let func_id = *next_func_id;
            *next_func_id += 1;
            function_ids.insert(method_name.to_string(), func_id);
            if !effective_package.is_empty() {
                let full_colon_name = format!("{effective_package}::{method_name}");
                let full_dot_name =
                    format!("{}.{method_name}", effective_package.replace("::", "."));
                function_ids.insert(full_colon_name, func_id);
                function_ids.insert(full_dot_name, func_id);
            }
            if !method_declaration.generic_params.is_empty()
                && let Some(specialization_args) =
                    generic_invocations.get(&(String::new(), method_name.to_string()))
            {
                for args_str in specialization_args {
                    let specialized_sym = format!("{method_name}<{args_str}>");
                    let spec_id = *next_func_id;
                    *next_func_id += 1;
                    function_ids.insert(specialized_sym.clone(), spec_id);
                    if !effective_package.is_empty() {
                        let full_spec = format!("{effective_package}::{method_name}<{args_str}>");
                        function_ids.insert(full_spec, spec_id);
                    }
                }
            }
        }
    }

    for class_declaration in collect_classes(&ast.declarations) {
        let is_extern_class = class_declaration.modifiers.contains(&Modifier::Extern);
        if !class_declaration.generic_params.is_empty() && !is_extern_class {
            continue;
        }
        let class_name = get_span_text(class_declaration.name_span, source_code);
        let decl_namespace = extract_namespace_path(&class_declaration.namespace_path, source_code);
        let effective_package = compute_effective_package(&raw_file_package, &decl_namespace);
        let qualified_class_name = if effective_package.is_empty() {
            class_name.to_string()
        } else {
            format!("{effective_package}::{class_name}")
        };
        let dot_class_name = if effective_package.is_empty() {
            class_name.to_string()
        } else {
            format!("{}.{class_name}", effective_package.replace("::", "."))
        };

        for member in &class_declaration.members {
            match member {
                ClassMember::Method(method_declaration) => {
                    if method_declaration.modifiers.contains(&Modifier::Extern) {
                        continue;
                    }
                    let method_name = get_span_text(method_declaration.name_span, source_code);
                    if is_extern_class {
                        if !method_declaration.generic_params.is_empty()
                            && method_declaration.body.is_some()
                            && let Some(specialization_args) = generic_invocations
                                .get(&(class_name.to_string(), method_name.to_string()))
                                .or_else(|| {
                                    generic_invocations.get(&(
                                        qualified_class_name.clone(),
                                        method_name.to_string(),
                                    ))
                                })
                        {
                            for args_str in specialization_args {
                                let specialized_sym =
                                    format!("{class_name}::{method_name}<{args_str}>");
                                let spec_id = *next_func_id;
                                *next_func_id += 1;
                                function_ids.insert(specialized_sym.clone(), spec_id);
                                function_ids.insert(format!("{method_name}<{args_str}>"), spec_id);
                                if !effective_package.is_empty() {
                                    function_ids.insert(
                                        format!(
                                            "{qualified_class_name}::{method_name}<{args_str}>"
                                        ),
                                        spec_id,
                                    );
                                }
                            }
                        }
                        continue;
                    }
                    let arity = method_declaration.parameters.len();
                    let param_sig = method_declaration
                        .parameters
                        .iter()
                        .map(|parameter| get_span_text(parameter.param_type.span(), source_code))
                        .collect::<Vec<_>>()
                        .join(",");
                    let is_instance = !method_declaration.modifiers.contains(&Modifier::Static);
                    // Keep indexing unspecialized generic methods on non-generic classes:
                    // instance methods occupy vtable slots, and static generic methods
                    // with implicit type deduction (e.g. `Deduce.identity(123)`) are
                    // invoked without explicit `<T>` syntax in `generic_invocations`.
                    let _ = is_instance;
                    {
                        let func_id = *next_func_id;
                        *next_func_id += 1;
                        insert_member_function_keys(
                            function_ids,
                            class_name,
                            method_name,
                            &param_sig,
                            arity,
                            func_id,
                        );

                        if !effective_package.is_empty() {
                            insert_member_function_keys(
                                function_ids,
                                &qualified_class_name,
                                method_name,
                                &param_sig,
                                arity,
                                func_id,
                            );
                            insert_member_function_keys(
                                function_ids,
                                &dot_class_name,
                                method_name,
                                &param_sig,
                                arity,
                                func_id,
                            );
                        }
                    }
                    if !method_declaration.generic_params.is_empty()
                        && let Some(specialization_args) = generic_invocations
                            .get(&(class_name.to_string(), method_name.to_string()))
                            .or_else(|| {
                                generic_invocations
                                    .get(&(qualified_class_name.clone(), method_name.to_string()))
                            })
                    {
                        for args_str in specialization_args {
                            let specialized_sym =
                                format!("{class_name}::{method_name}<{args_str}>");
                            let spec_id = *next_func_id;
                            *next_func_id += 1;
                            function_ids.insert(specialized_sym.clone(), spec_id);
                            function_ids.insert(format!("{method_name}<{args_str}>"), spec_id);
                            if !effective_package.is_empty() {
                                function_ids.insert(
                                    format!("{qualified_class_name}::{method_name}<{args_str}>"),
                                    spec_id,
                                );
                            }
                        }
                    }
                }
                ClassMember::Constructor(constructor_declaration) => {
                    if is_extern_class
                        || constructor_declaration
                            .modifiers
                            .contains(&Modifier::Extern)
                    {
                        continue;
                    }
                    let arity = constructor_declaration.parameters.len();
                    let param_sig = constructor_declaration
                        .parameters
                        .iter()
                        .map(|parameter| get_span_text(parameter.param_type.span(), source_code))
                        .collect::<Vec<_>>()
                        .join(",");
                    let func_id = *next_func_id;
                    *next_func_id += 1;
                    insert_member_function_keys(
                        function_ids,
                        class_name,
                        CTOR_SYMBOL,
                        &param_sig,
                        arity,
                        func_id,
                    );

                    if !effective_package.is_empty() {
                        insert_member_function_keys(
                            function_ids,
                            &qualified_class_name,
                            CTOR_SYMBOL,
                            &param_sig,
                            arity,
                            func_id,
                        );
                        insert_member_function_keys(
                            function_ids,
                            &dot_class_name,
                            CTOR_SYMBOL,
                            &param_sig,
                            arity,
                            func_id,
                        );
                    }
                }
                ClassMember::Destructor(_) => {
                    if is_extern_class {
                        continue;
                    }
                    let full_sym = format!("{class_name}::{DTOR_SYMBOL}");
                    let func_id = *next_func_id;
                    *next_func_id += 1;
                    function_ids.insert(full_sym, func_id);
                    if !effective_package.is_empty() {
                        let qualified_sym = format!("{qualified_class_name}::{DTOR_SYMBOL}");
                        let dot_sym = format!("{dot_class_name}::{DTOR_SYMBOL}");
                        function_ids.insert(qualified_sym, func_id);
                        function_ids.insert(dot_sym, func_id);
                    }
                }
                ClassMember::Operator(operator_declaration) => {
                    if is_extern_class || operator_declaration.modifiers.contains(&Modifier::Extern)
                    {
                        continue;
                    }
                    let op_name =
                        op_member_name(operator_declaration.operator_token.as_static_str());
                    let param_sig = operator_declaration
                        .parameters
                        .iter()
                        .map(|parameter| get_span_text(parameter.param_type.span(), source_code))
                        .collect::<Vec<_>>()
                        .join(",");
                    let full_sym = format!("{class_name}::{op_name}({param_sig})");
                    let unsuffixed_sym = format!("{class_name}::{op_name}");
                    let func_id = *next_func_id;
                    *next_func_id += 1;
                    function_ids.insert(full_sym, func_id);
                    function_ids.entry(unsuffixed_sym).or_insert(func_id);
                    if !effective_package.is_empty() {
                        let qualified_sym = format!("{qualified_class_name}::{op_name}");
                        let qualified_sym_mangled = format!("{qualified_sym}({param_sig})");
                        function_ids.insert(qualified_sym_mangled, func_id);
                        function_ids.entry(qualified_sym).or_insert(func_id);

                        let dot_sym = format!("{dot_class_name}::{op_name}");
                        let dot_sym_mangled = format!("{dot_sym}({param_sig})");
                        function_ids.insert(dot_sym_mangled, func_id);
                        function_ids.entry(dot_sym).or_insert(func_id);
                    }
                }
                _ => {}
            }
        }

        let has_explicit_ctor = class_declaration
            .members
            .iter()
            .any(|member| matches!(member, ClassMember::Constructor(_)));
        if !is_extern_class && !has_explicit_ctor {
            let full_sym_arity = format!("{class_name}::{CTOR_SYMBOL}/0");
            let full_sym = format!("{class_name}::{CTOR_SYMBOL}");
            let func_id = *next_func_id;
            *next_func_id += 1;
            function_ids.insert(full_sym_arity, func_id);
            function_ids.entry(full_sym).or_insert(func_id);
            if !effective_package.is_empty() {
                let qualified_sym_arity = format!("{qualified_class_name}::{CTOR_SYMBOL}/0");
                let qualified_sym = format!("{qualified_class_name}::{CTOR_SYMBOL}");
                function_ids.insert(qualified_sym_arity, func_id);
                function_ids.entry(qualified_sym).or_insert(func_id);

                let dot_sym_arity = format!("{dot_class_name}::{CTOR_SYMBOL}/0");
                let dot_sym = format!("{dot_class_name}::{CTOR_SYMBOL}");
                function_ids.insert(dot_sym_arity, func_id);
                function_ids.entry(dot_sym).or_insert(func_id);
            }
        }
    }
}

fn compile_source_functions(
    ast: &ProgramAst,
    env: &PipelineEmitEnv<'_>,
    pool: &mut ConstantPoolBuilder,
    output: &mut Vec<CompiledFunction>,
    synthesized_lambdas: &mut Vec<CompiledFunction>,
    generic_invocations: &HashMap<(String, String), Vec<String>>,
) -> Result<(), EmissionError> {
    let src_idx = ast.source_id as usize;
    if src_idx >= env.sources.len() {
        return Ok(());
    }
    let code = &env.sources[src_idx];
    let raw_file_package = effective_source_package(ast, code, env.root_package);

    for decl in &ast.declarations {
        if let Declaration::Method(method_decl) = decl {
            if method_decl.modifiers.contains(&Modifier::Extern) {
                continue;
            }
            let name = get_span_text(method_decl.name_span, code).to_string();
            let decl_namespace = extract_namespace_path(&method_decl.namespace_path, code);
            let effective_package = compute_effective_package(&raw_file_package, &decl_namespace);
            let symbol_name = qualify_with_package(&effective_package, &name);
            let func = compile_single_method(
                &symbol_name,
                ast.source_id,
                method_decl,
                false,
                Some(effective_package.as_str()),
                env,
                pool,
                synthesized_lambdas,
            )?;
            output.push(func);

            if !method_decl.generic_params.is_empty()
                && let Some(specialization_args) =
                    generic_invocations.get(&(String::new(), name.clone()))
            {
                for args_str in specialization_args {
                    let specialized_sym =
                        qualify_with_package(&effective_package, &format!("{name}<{args_str}>"));
                    let func = compile_single_method(
                        &specialized_sym,
                        ast.source_id,
                        method_decl,
                        false,
                        Some(effective_package.as_str()),
                        env,
                        pool,
                        synthesized_lambdas,
                    )?;
                    output.push(func);
                }
            }
        }
    }

    for cls in collect_classes(&ast.declarations) {
        let is_extern_class = cls.modifiers.contains(&Modifier::Extern);
        if !cls.generic_params.is_empty() && !is_extern_class {
            continue;
        }
        let cls_name = get_span_text(cls.name_span, code);
        let decl_namespace = extract_namespace_path(&cls.namespace_path, code);
        let effective_package = compute_effective_package(&raw_file_package, &decl_namespace);
        let qualified_cls_name = qualify_with_package(&effective_package, cls_name);
        for member in &cls.members {
            match member {
                ClassMember::Method(method_decl) => {
                    if method_decl.modifiers.contains(&Modifier::Extern) {
                        continue;
                    }
                    let method_name = get_span_text(method_decl.name_span, code);
                    if is_extern_class {
                        if !method_decl.generic_params.is_empty()
                            && method_decl.body.is_some()
                            && let Some(specialization_args) = generic_invocations
                                .get(&(cls_name.to_string(), method_name.to_string()))
                                .or_else(|| {
                                    generic_invocations
                                        .get(&(qualified_cls_name.clone(), method_name.to_string()))
                                })
                        {
                            let is_instance = !method_decl.modifiers.contains(&Modifier::Static);
                            for args_str in specialization_args {
                                let specialized_sym =
                                    format!("{qualified_cls_name}::{method_name}<{args_str}>");
                                let spec_func = compile_single_method(
                                    &specialized_sym,
                                    ast.source_id,
                                    method_decl,
                                    is_instance,
                                    Some(&effective_package),
                                    env,
                                    pool,
                                    synthesized_lambdas,
                                )?;
                                output.push(spec_func);
                            }
                        }
                        continue;
                    }
                    let param_sig = method_decl
                        .parameters
                        .iter()
                        .map(|param| get_span_text(param.param_type.span(), code))
                        .collect::<Vec<_>>()
                        .join(",");
                    let full_sym = if param_sig.is_empty() {
                        format!("{qualified_cls_name}::{method_name}")
                    } else {
                        format!("{qualified_cls_name}::{method_name}({param_sig})")
                    };
                    let is_instance = !method_decl.modifiers.contains(&Modifier::Static);
                    // Keep indexing and emission 1-to-1 for non-generic classes:
                    // emit unspecialized generic instance and static methods so
                    // vtable slots and implicitly deduced static generic calls resolve.
                    {
                        let func = compile_single_method(
                            &full_sym,
                            ast.source_id,
                            method_decl,
                            is_instance,
                            Some(effective_package.as_str()),
                            env,
                            pool,
                            synthesized_lambdas,
                        )?;
                        output.push(func);
                    }
                    if !method_decl.generic_params.is_empty()
                        && let Some(specialization_args) = generic_invocations
                            .get(&(cls_name.to_string(), method_name.to_string()))
                            .or_else(|| {
                                generic_invocations
                                    .get(&(qualified_cls_name.clone(), method_name.to_string()))
                            })
                    {
                        for args_str in specialization_args {
                            let specialized_sym =
                                format!("{qualified_cls_name}::{method_name}<{args_str}>");
                            let func = compile_single_method(
                                &specialized_sym,
                                ast.source_id,
                                method_decl,
                                is_instance,
                                Some(effective_package.as_str()),
                                env,
                                pool,
                                synthesized_lambdas,
                            )?;
                            output.push(func);
                        }
                    }
                }
                ClassMember::Constructor(ctor) => {
                    if is_extern_class || ctor.modifiers.contains(&Modifier::Extern) {
                        continue;
                    }
                    let param_sig = ctor
                        .parameters
                        .iter()
                        .map(|parameter| get_span_text(parameter.param_type.span(), code))
                        .collect::<Vec<_>>()
                        .join(",");
                    let full_sym = if param_sig.is_empty() {
                        format!("{qualified_cls_name}::{CTOR_SYMBOL}")
                    } else {
                        format!("{qualified_cls_name}::{CTOR_SYMBOL}({param_sig})")
                    };
                    let func = compile_constructor(
                        &full_sym,
                        ast.source_id,
                        cls,
                        ctor,
                        Some(effective_package.as_str()),
                        env,
                        pool,
                        synthesized_lambdas,
                    )?;
                    output.push(func);
                }
                ClassMember::Destructor(dtor) => {
                    if is_extern_class {
                        continue;
                    }
                    let full_sym = format!("{qualified_cls_name}::{DTOR_SYMBOL}");
                    let func = compile_destructor(
                        &full_sym,
                        ast.source_id,
                        dtor,
                        Some(effective_package.as_str()),
                        env,
                        pool,
                        synthesized_lambdas,
                    )?;
                    output.push(func);
                }
                ClassMember::Operator(op) => {
                    if is_extern_class || op.modifiers.contains(&Modifier::Extern) {
                        continue;
                    }
                    let op_name = op_member_name(op.operator_token.as_static_str());
                    let param_sig = op
                        .parameters
                        .iter()
                        .map(|parameter| {
                            let param_type = if let Some(semantic_type) =
                                env.node_types.get(&parameter.name_span)
                            {
                                semantic_type.clone()
                            } else {
                                resolve_annotation_type(
                                    &parameter.param_type,
                                    env.node_types,
                                    env.sources,
                                )
                            };
                            param_type.to_string()
                        })
                        .collect::<Vec<_>>()
                        .join(",");
                    let full_sym = format!("{qualified_cls_name}::{op_name}({param_sig})");
                    let func = compile_operator(
                        &full_sym,
                        ast.source_id,
                        op,
                        Some(effective_package.as_str()),
                        env,
                        pool,
                        synthesized_lambdas,
                    )?;
                    output.push(func);
                }
                _ => {}
            }
        }

        let has_explicit_ctor = cls
            .members
            .iter()
            .any(|member| matches!(member, ClassMember::Constructor(_)));
        if !is_extern_class && !has_explicit_ctor {
            let full_sym = format!("{qualified_cls_name}::{CTOR_SYMBOL}");
            let func = compile_default_constructor(
                &full_sym,
                ast.source_id,
                cls,
                Some(effective_package.as_str()),
                env,
                pool,
                synthesized_lambdas,
            )?;
            output.push(func);
        }
    }

    Ok(())
}

pub(super) fn resolve_annotation_type(
    annotation: &TypeAnnotation,
    node_types: &HashMap<solix_common::span::Span, solix_common::types::Type>,
    sources: &[String],
) -> solix_common::types::Type {
    if let Some(resolved_type) = node_types.get(&annotation.span()) {
        return resolved_type.clone();
    }
    match annotation {
        TypeAnnotation::Primitive { kind, .. } => {
            let primitive_kind = match kind {
                TokenKind::PrimitiveVoid => PrimitiveKind::Void,
                TokenKind::PrimitiveBool => PrimitiveKind::Bool,
                TokenKind::PrimitiveChar => PrimitiveKind::Char,
                TokenKind::PrimitiveInt8 => PrimitiveKind::Int8,
                TokenKind::PrimitiveInt16 => PrimitiveKind::Int16,
                TokenKind::PrimitiveInt32 => PrimitiveKind::Int32,
                TokenKind::PrimitiveInt64 => PrimitiveKind::Int64,
                TokenKind::PrimitiveUint8 => PrimitiveKind::UInt8,
                TokenKind::PrimitiveUint16 => PrimitiveKind::UInt16,
                TokenKind::PrimitiveUint32 => PrimitiveKind::UInt32,
                TokenKind::PrimitiveUint64 => PrimitiveKind::UInt64,
                TokenKind::PrimitiveFloat32 => PrimitiveKind::Float32,
                TokenKind::PrimitiveFloat64 => PrimitiveKind::Float64,
                _ => PrimitiveKind::Void,
            };
            solix_common::types::Type::Primitive(primitive_kind)
        }
        TypeAnnotation::Named { path, span } => {
            let source_index = span.id as usize;
            let code_content = if source_index < sources.len() {
                &sources[source_index]
            } else {
                ""
            };
            let segments: Vec<&str> = path
                .iter()
                .map(|path_span| get_span_text(*path_span, code_content))
                .collect();
            let symbol_name = segments.join("::");
            match symbol_name.as_str() {
                "string" | "std.string" | "std::string" => solix_common::types::Type::Class {
                    symbol_name: "std.string".to_string(),
                    type_arguments: Vec::new(),
                },
                "void" => solix_common::types::Type::Primitive(PrimitiveKind::Void),
                "bool" => solix_common::types::Type::Primitive(PrimitiveKind::Bool),
                "char" => solix_common::types::Type::Primitive(PrimitiveKind::Char),
                "int8" => solix_common::types::Type::Primitive(PrimitiveKind::Int8),
                "int16" => solix_common::types::Type::Primitive(PrimitiveKind::Int16),
                "int32" => solix_common::types::Type::Primitive(PrimitiveKind::Int32),
                "int64" => solix_common::types::Type::Primitive(PrimitiveKind::Int64),
                "uint8" => solix_common::types::Type::Primitive(PrimitiveKind::UInt8),
                "uint16" => solix_common::types::Type::Primitive(PrimitiveKind::UInt16),
                "uint32" => solix_common::types::Type::Primitive(PrimitiveKind::UInt32),
                "uint64" => solix_common::types::Type::Primitive(PrimitiveKind::UInt64),
                "float32" => solix_common::types::Type::Primitive(PrimitiveKind::Float32),
                "float64" => solix_common::types::Type::Primitive(PrimitiveKind::Float64),
                _ => solix_common::types::Type::Class {
                    symbol_name,
                    type_arguments: Vec::new(),
                },
            }
        }
        TypeAnnotation::Array { element_type, .. } => {
            let inner_type = resolve_annotation_type(element_type, node_types, sources);
            solix_common::types::Type::Array {
                element_type: Box::new(inner_type),
                depth: 1,
            }
        }
        TypeAnnotation::Generic {
            base, arguments, ..
        } => {
            let base_type = resolve_annotation_type(base, node_types, sources);
            let argument_types = arguments
                .iter()
                .map(|argument_node| resolve_annotation_type(argument_node, node_types, sources))
                .collect();
            match base_type {
                solix_common::types::Type::Class { symbol_name, .. } => {
                    solix_common::types::Type::Class {
                        symbol_name,
                        type_arguments: argument_types,
                    }
                }
                other_type => other_type,
            }
        }
        TypeAnnotation::Tuple { elements, .. } => {
            let element_types = elements
                .iter()
                .map(|element_node| resolve_annotation_type(element_node, node_types, sources))
                .collect();
            solix_common::types::Type::Tuple(element_types)
        }
        TypeAnnotation::FunctionPointer {
            return_type,
            parameters,
            ..
        } => {
            let ret_type = resolve_annotation_type(return_type, node_types, sources);
            let parameter_types = parameters
                .iter()
                .map(|parameter_node| resolve_annotation_type(parameter_node, node_types, sources))
                .collect();
            solix_common::types::Type::FunctionPointer {
                return_type: Box::new(ret_type),
                parameter_types,
            }
        }
    }
}

fn extract_simple_class_name(name: &str) -> String {
    let base_name = name.split('<').next().unwrap_or(name);
    let simple_base = base_name.rsplit(['.', ':']).next().unwrap_or(base_name);
    let generic_part = name
        .split_once('<')
        .map(|(_, args)| format!("<{args}"))
        .unwrap_or_default();
    format!("{simple_base}{generic_part}")
}

/// Resolves a parameter or return type annotation, honoring monomorphized substitutions.
fn resolve_compiled_signature_type(
    symbol: &str,
    lookup_span: solix_common::span::Span,
    annotation: &TypeAnnotation,
    env: &PipelineEmitEnv<'_>,
) -> solix_common::types::Type {
    let cls_name = extract_class_name_from_method_symbol(symbol);
    if !cls_name.is_empty() {
        let key_prefix = cls_name.to_string();
        if let Some(mono_type) = env
            .monomorphized_node_types
            .get(&(key_prefix.clone(), lookup_span))
            .or_else(|| {
                env.monomorphized_node_types
                    .get(&(key_prefix, annotation.span()))
            })
        {
            return mono_type.clone();
        }
        if let Some((_, short_cls)) = cls_name.rsplit_once("::") {
            let short_prefix = short_cls.to_string();
            if let Some(mono_type) = env
                .monomorphized_node_types
                .get(&(short_prefix.clone(), lookup_span))
                .or_else(|| {
                    env.monomorphized_node_types
                        .get(&(short_prefix, annotation.span()))
                })
            {
                return mono_type.clone();
            }
        }
    }
    if !symbol.contains('<') {
        if let Some(semantic_type) = env.node_types.get(&lookup_span) {
            return semantic_type.clone();
        }
        return resolve_annotation_type(annotation, env.node_types, env.sources);
    }
    resolve_annotation_type(annotation, env.node_types, env.sources)
}

fn extract_class_name_from_method_symbol(symbol: &str) -> &str {
    let symbol_without_params = symbol.split('(').next().unwrap_or(symbol);
    symbol_without_params
        .rsplit_once("::")
        .map(|(class_prefix, _)| class_prefix)
        .unwrap_or("")
}

#[allow(clippy::too_many_arguments)]
fn compile_single_method(
    symbol: &str,
    source_id: u16,
    method_decl: &MethodDeclaration,
    is_instance: bool,
    package_override: Option<&str>,
    env: &PipelineEmitEnv<'_>,
    pool: &mut ConstantPoolBuilder,
    synthesized_lambdas: &mut Vec<CompiledFunction>,
) -> Result<CompiledFunction, EmissionError> {
    let sources = env.sources;
    let param_offset = if is_instance { 1 } else { 0 };
    let param_count = (param_offset + method_decl.parameters.len()) as u16;
    let mut func = CompiledFunction::new(symbol.to_string(), source_id, param_count, 0);
    func.is_public = method_decl.modifiers.contains(&Modifier::Public)
        || (!method_decl.modifiers.contains(&Modifier::Private)
            && !method_decl.modifiers.contains(&Modifier::Internal)
            && !method_decl.modifiers.contains(&Modifier::Protected));
    func.return_type = resolve_compiled_signature_type(
        symbol,
        method_decl.return_type.span(),
        &method_decl.return_type,
        env,
    );
    for parameter_decl in &method_decl.parameters {
        func.parameter_types.push(resolve_compiled_signature_type(
            symbol,
            parameter_decl.name_span,
            &parameter_decl.param_type,
            env,
        ));
    }
    let mut allocator = RegisterAllocator::new(param_count);

    if is_instance {
        let this_register = allocator.alloc_param("this")?;
        let class_identifier = extract_class_name_from_method_symbol(symbol);
        func.local_variables
            .push(solix_common::bytecode::LocalVariableDebugInfo {
                register: this_register,
                name: "this".to_string(),
                type_name: class_identifier.to_string(),
                var_type: solix_common::types::Type::Class {
                    symbol_name: class_identifier.to_string(),
                    type_arguments: Vec::new(),
                },
                start_pc: 0,
                end_pc: u32::MAX,
                is_parameter: true,
            });
    }

    for parameter_decl in &method_decl.parameters {
        let param_name = get_span_text(
            parameter_decl.name_span,
            &sources[parameter_decl.name_span.id as usize],
        );
        let param_register = allocator.alloc_param(param_name)?;
        let param_type_string = get_span_text(
            parameter_decl.param_type.span(),
            &sources[parameter_decl.param_type.span().id as usize],
        );
        func.local_variables
            .push(solix_common::bytecode::LocalVariableDebugInfo {
                register: param_register,
                name: param_name.to_string(),
                type_name: param_type_string.to_string(),
                var_type: solix_common::types::Type::Primitive(
                    solix_common::types::PrimitiveKind::Void,
                ),
                start_pc: 0,
                end_pc: u32::MAX,
                is_parameter: true,
            });
    }

    allocator.enter_scope();

    if let Some(body) = &method_decl.body {
        let cls_name = extract_class_name_from_method_symbol(symbol);
        let mut emitter = env.configure_emitter(
            &mut func,
            &mut allocator,
            pool,
            synthesized_lambdas,
            Some(cls_name),
            package_override,
        );
        emitter.populate_reassigned_locals_from_block(body);

        let mut loop_stack = Vec::<LoopContext>::new();
        emitter.emit_block_statement(body, &mut loop_stack)?;

        let has_return = emitter
            .function
            .instructions
            .last()
            .and_then(|inst| inst.opcode(0).ok())
            .is_some_and(|op| matches!(op, OpCode::Return | OpCode::ReturnValue));

        if !has_return {
            emitter.emit_return_arc_cleanup(None);
            emitter.emit_instruction(Instruction::format_a(OpCode::Return, 0, 0, 0, 0), None);
        }
    } else if method_decl.modifiers.contains(&Modifier::Native) {
        let raw_clean_symbol = symbol.split('(').next().unwrap_or(symbol);
        let clean_symbol = raw_clean_symbol
            .find("::solix::core::")
            .map(|offset| &raw_clean_symbol[offset + 2..])
            .unwrap_or(raw_clean_symbol);
        let sym_idx = pool.add_string(clean_symbol)?;
        let dst = allocator.alloc_temp()?;
        func.emit(
            Instruction::format_call(OpCode::CallSymbol, dst, sym_idx, 0, param_count as u8),
            None,
        );
        let is_void = matches!(
            method_decl.return_type,
            TypeAnnotation::Primitive {
                kind: TokenKind::PrimitiveVoid,
                ..
            }
        );
        if is_void {
            func.emit(Instruction::format_a(OpCode::Return, 0, 0, 0, 0), None);
        } else {
            func.emit(
                Instruction::format_a(OpCode::ReturnValue, 0, dst, 0, 0),
                None,
            );
        }
    } else {
        func.emit(Instruction::format_a(OpCode::Return, 0, 0, 0, 0), None);
    }

    func.num_registers = allocator.peak_registers();
    Ok(func)
}

fn emit_instance_field_initializers(
    cls: &ClassDeclaration,
    cls_name: &str,
    emitter: &mut Emitter<'_>,
    sources: &[String],
    class_layouts: &HashMap<String, ClassLayout>,
) -> Result<(), EmissionError> {
    let simple_cls = extract_simple_class_name(cls_name);
    for member in &cls.members {
        if let ClassMember::Field(field_decl) = member
            && !field_decl
                .modifiers
                .iter()
                .any(|modifier| matches!(modifier, Modifier::Static))
            && let Some(init) = &field_decl.initializer
        {
            let field_name = get_span_text(
                field_decl.name_span,
                &sources[field_decl.name_span.id as usize],
            );
            let (offset, is_weak) = if let Some(layout) = class_layouts
                .get(cls_name)
                .or_else(|| class_layouts.get(&simple_cls))
            {
                let field_offset = layout.field_offsets.get(field_name).copied().unwrap_or(0);
                let weak = layout.weak_field_offsets.contains(&field_offset);
                (field_offset as u16, weak)
            } else {
                (0, false)
            };
            let set_flags = if is_weak {
                solix_common::bytecode::instruction::FLAG_WEAK
            } else {
                0
            };
            let r_val = emitter.emit_expression(init, None)?;
            emitter.emit_instruction(
                Instruction::format_a(OpCode::SetField, set_flags, r_val, 0, offset),
                Some(field_decl.span),
            );
            if !is_weak
                && emitter.query_type(init.span()).is_reference_type()
                && !emitter.is_borrowed_reference(init)
            {
                emitter.emit_instruction(
                    Instruction::format_a(OpCode::DecRef, 0, r_val, 0, 0),
                    Some(field_decl.span),
                );
            }
            emitter.allocator.free_temp(r_val);
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn compile_constructor(
    symbol: &str,
    source_id: u16,
    cls: &ClassDeclaration,
    ctor: &ConstructorDeclaration,
    package_override: Option<&str>,
    env: &PipelineEmitEnv<'_>,
    pool: &mut ConstantPoolBuilder,
    synthesized_lambdas: &mut Vec<CompiledFunction>,
) -> Result<CompiledFunction, EmissionError> {
    let sources = env.sources;
    let class_layouts = env.class_layouts;
    let param_count = (1 + ctor.parameters.len()) as u16; // this is r0
    let mut func = CompiledFunction::new(symbol.to_string(), source_id, param_count, 0);
    func.is_public = ctor.modifiers.contains(&Modifier::Public)
        || (!ctor.modifiers.contains(&Modifier::Private)
            && !ctor.modifiers.contains(&Modifier::Internal)
            && !ctor.modifiers.contains(&Modifier::Protected));
    func.return_type = solix_common::types::Type::Primitive(PrimitiveKind::Void);
    for parameter_decl in &ctor.parameters {
        func.parameter_types.push(resolve_compiled_signature_type(
            symbol,
            parameter_decl.name_span,
            &parameter_decl.param_type,
            env,
        ));
    }
    let mut allocator = RegisterAllocator::new(param_count);

    allocator.alloc_param("this")?;
    for param in &ctor.parameters {
        let name = get_span_text(param.name_span, &sources[param.name_span.id as usize]);
        allocator.alloc_param(name)?;
    }

    allocator.enter_scope();

    {
        let cls_name = extract_class_name_from_method_symbol(symbol);
        let mut emitter = env.configure_emitter(
            &mut func,
            &mut allocator,
            pool,
            synthesized_lambdas,
            Some(cls_name),
            package_override,
        );
        emitter.populate_reassigned_locals_from_block(&ctor.body);

        let mut loop_stack = Vec::<LoopContext>::new();

        // Constructor chaining: `: this(...)`, explicit `: super(...)`, or implicit zero-arg `super()`
        let cls_name = extract_class_name_from_method_symbol(symbol);
        let simple_cls = extract_simple_class_name(cls_name);
        if ctor.is_this_delegation {
            let super_args: &[Expression] = ctor.super_call_args.as_deref().unwrap_or(&[]);
            let window_size = 1 + super_args.len();
            let arg_base = emitter.allocator.alloc_window(window_size)?;
            emitter.emit_instruction(
                Instruction::format_a(OpCode::Mov, 0, arg_base, 0, 0),
                Some(ctor.span),
            );
            for (arg_index, arg) in super_args.iter().enumerate() {
                emitter.emit_expression(arg, Some(arg_base + 1 + arg_index as u16))?;
            }
            let dummy = emitter.allocator.alloc_temp()?;
            if let Some(this_func_id) = emitter.resolve_typed_function_id(
                &[cls_name, simple_cls.as_str()],
                CTOR_SYMBOL,
                super_args,
                ctor.span,
                true,
            ) {
                emitter.emit_instruction(
                    Instruction::format_call(
                        OpCode::CallDirect,
                        dummy,
                        this_func_id as u16,
                        arg_base,
                        window_size as u8,
                    ),
                    Some(ctor.span),
                );
            }
            emitter.allocator.free_temp(dummy);
            emitter.allocator.free_window(arg_base, window_size);
        } else if let Some(super_args) = &ctor.super_call_args {
            if let Some(layout) = class_layouts
                .get(cls_name)
                .or_else(|| class_layouts.get(&simple_cls))
                && let Some(base_vtable_id) = layout.base_vtable_id
                && let Some(base_cls) = class_layouts
                    .values()
                    .find(|layout| layout.vtable_id == base_vtable_id)
            {
                let base_name = &base_cls.class_name;
                let simple_base = extract_simple_class_name(base_name);
                let super_func_id = emitter.resolve_typed_function_id(
                    &[base_name.as_str(), simple_base.as_str()],
                    CTOR_SYMBOL,
                    super_args,
                    ctor.span,
                    true,
                );
                if super_func_id.is_some() || base_cls.is_extern {
                    let window_size = 1 + super_args.len();
                    let arg_base = emitter.allocator.alloc_window(window_size)?;
                    emitter.emit_instruction(
                        Instruction::format_a(OpCode::Mov, 0, arg_base, 0, 0),
                        Some(ctor.span),
                    );
                    for (arg_index, arg) in super_args.iter().enumerate() {
                        emitter.emit_expression(arg, Some(arg_base + 1 + arg_index as u16))?;
                    }
                    let dummy = emitter.allocator.alloc_temp()?;
                    if let Some(local_id) = super_func_id {
                        emitter.emit_instruction(
                            Instruction::format_call(
                                OpCode::CallDirect,
                                dummy,
                                local_id as u16,
                                arg_base,
                                window_size as u8,
                            ),
                            Some(ctor.span),
                        );
                    } else {
                        let extern_sym =
                            emitter.mangle_extern_constructor_call(base_name, super_args);
                        let sym_idx = emitter.pool.add_string(&extern_sym)?;
                        emitter.emit_instruction(
                            Instruction::format_call(
                                OpCode::CallExtern,
                                dummy,
                                sym_idx,
                                arg_base,
                                window_size as u8,
                            ),
                            Some(ctor.span),
                        );
                    }
                    emitter.allocator.free_temp(dummy);
                    emitter.allocator.free_window(arg_base, window_size);
                }
            }
        } else if let Some(layout) = class_layouts
            .get(cls_name)
            .or_else(|| class_layouts.get(&simple_cls))
            && let Some(base_vtable_id) = layout.base_vtable_id
            && let Some(base_cls) = class_layouts
                .values()
                .find(|layout| layout.vtable_id == base_vtable_id)
        {
            let base_name = &base_cls.class_name;
            let simple_base = extract_simple_class_name(base_name);
            let zero_args: &[Expression] = &[];
            if let Some(super_func_id) = emitter.resolve_typed_function_id(
                &[base_name.as_str(), simple_base.as_str()],
                CTOR_SYMBOL,
                zero_args,
                ctor.span,
                true,
            ) {
                let window_size = 1;
                let arg_base = emitter.allocator.alloc_window(window_size)?;
                emitter.emit_instruction(
                    Instruction::format_a(OpCode::Mov, 0, arg_base, 0, 0),
                    Some(ctor.span),
                );
                let dummy = emitter.allocator.alloc_temp()?;
                emitter.emit_instruction(
                    Instruction::format_call(
                        OpCode::CallDirect,
                        dummy,
                        super_func_id as u16,
                        arg_base,
                        window_size as u8,
                    ),
                    Some(ctor.span),
                );
                emitter.allocator.free_temp(dummy);
                emitter.allocator.free_window(arg_base, window_size);
            }
        }

        // Initialize inline instance fields before executing explicit constructor body
        emit_instance_field_initializers(cls, cls_name, &mut emitter, sources, class_layouts)?;

        emitter.emit_block_statement(&ctor.body, &mut loop_stack)?;

        let has_return = emitter
            .function
            .instructions
            .last()
            .and_then(|inst| inst.opcode(0).ok())
            .is_some_and(|op| matches!(op, OpCode::Return | OpCode::ReturnValue));

        if !has_return {
            emitter.emit_return_arc_cleanup(None);
            emitter.emit_instruction(Instruction::format_a(OpCode::Return, 0, 0, 0, 0), None);
        }
    }

    func.num_registers = allocator.peak_registers();
    Ok(func)
}

#[allow(clippy::too_many_arguments)]
fn compile_default_constructor(
    symbol: &str,
    source_id: u16,
    cls: &ClassDeclaration,
    package_override: Option<&str>,
    env: &PipelineEmitEnv<'_>,
    pool: &mut ConstantPoolBuilder,
    synthesized_lambdas: &mut Vec<CompiledFunction>,
) -> Result<CompiledFunction, EmissionError> {
    let sources = env.sources;
    let class_layouts = env.class_layouts;
    let function_ids = env.function_ids;
    let mut func = CompiledFunction::new(symbol.to_string(), source_id, 1, 0);
    func.is_public = cls.modifiers.contains(&Modifier::Public)
        || (!cls.modifiers.contains(&Modifier::Private)
            && !cls.modifiers.contains(&Modifier::Internal)
            && !cls.modifiers.contains(&Modifier::Protected));
    func.return_type = solix_common::types::Type::Primitive(PrimitiveKind::Void);
    func.parameter_types = Vec::new();
    let mut allocator = RegisterAllocator::new(1);
    allocator.alloc_param("this")?;
    allocator.enter_scope();

    {
        let cls_name = extract_class_name_from_method_symbol(symbol);
        let mut emitter = env.configure_emitter(
            &mut func,
            &mut allocator,
            pool,
            synthesized_lambdas,
            Some(cls_name),
            package_override,
        );

        let simple_cls = extract_simple_class_name(cls_name);
        if let Some(layout) = class_layouts
            .get(cls_name)
            .or_else(|| class_layouts.get(&simple_cls))
            && let Some(base_vtable_id) = layout.base_vtable_id
            && let Some(base_cls) = class_layouts
                .values()
                .find(|layout| layout.vtable_id == base_vtable_id)
        {
            let base_name = &base_cls.class_name;
            let simple_base = extract_simple_class_name(base_name);
            let super_sym_zero = format!("{base_name}::{CTOR_SYMBOL}/0");
            let super_sym_simple_zero = format!("{simple_base}::{CTOR_SYMBOL}/0");
            let super_sym = format!("{base_name}::{CTOR_SYMBOL}");
            let super_sym_simple = format!("{simple_base}::{CTOR_SYMBOL}");
            if let Some(&super_func_id) = function_ids
                .get(&super_sym_zero)
                .or_else(|| function_ids.get(&super_sym_simple_zero))
                .or_else(|| function_ids.get(&super_sym))
                .or_else(|| function_ids.get(&super_sym_simple))
            {
                let arg_base = emitter.allocator.alloc_window(1)?;
                emitter.emit_instruction(
                    Instruction::format_a(OpCode::Mov, 0, arg_base, 0, 0),
                    Some(cls.span),
                );
                let dummy = emitter.allocator.alloc_temp()?;
                emitter.emit_instruction(
                    Instruction::format_call(
                        OpCode::CallDirect,
                        dummy,
                        super_func_id as u16,
                        arg_base,
                        1,
                    ),
                    Some(cls.span),
                );
                emitter.allocator.free_temp(dummy);
                emitter.allocator.free_window(arg_base, 1);
            } else if base_cls.is_extern {
                let arg_base = emitter.allocator.alloc_window(1)?;
                emitter.emit_instruction(
                    Instruction::format_a(OpCode::Mov, 0, arg_base, 0, 0),
                    Some(cls.span),
                );
                let dummy = emitter.allocator.alloc_temp()?;
                let extern_sym = emitter.mangle_extern_constructor_call(base_name, &[]);
                let sym_idx = emitter.pool.add_string(&extern_sym)?;
                emitter.emit_instruction(
                    Instruction::format_call(OpCode::CallExtern, dummy, sym_idx, arg_base, 1),
                    Some(cls.span),
                );
                emitter.allocator.free_temp(dummy);
                emitter.allocator.free_window(arg_base, 1);
            }
        }

        // Initialize fields with default values/initializers
        emit_instance_field_initializers(cls, cls_name, &mut emitter, sources, class_layouts)?;

        emitter.emit_return_arc_cleanup(None);
        emitter.emit_instruction(Instruction::format_a(OpCode::Return, 0, 0, 0, 0), None);
    }

    func.num_registers = allocator.peak_registers();
    Ok(func)
}

fn resolve_destructor_id_by_name<'layout, KeyType>(
    class_layouts: &'layout HashMap<KeyType, ClassLayout>,
    start_layout: &'layout ClassLayout,
    function_ids: &HashMap<String, u32>,
) -> Option<u32> {
    let mut visited_vtables = std::collections::HashSet::new();
    let mut current_opt = Some(start_layout);
    while let Some(current) = current_opt {
        if !visited_vtables.insert(current.vtable_id) {
            break;
        }
        let class_name = &current.class_name;
        let simple = extract_simple_class_name(class_name);
        let dtor_sym = format!("{class_name}::{DTOR_SYMBOL}");
        let dtor_sym_simple = format!("{simple}::{DTOR_SYMBOL}");
        if let Some(&dtor_id) = function_ids
            .get(&dtor_sym)
            .or_else(|| function_ids.get(&dtor_sym_simple))
        {
            return Some(dtor_id);
        }
        current_opt = current.base_vtable_id.and_then(|base_vtable_id| {
            class_layouts
                .values()
                .find(|candidate| candidate.vtable_id == base_vtable_id)
        });
    }
    None
}

fn resolve_inherited_destructor_id(
    layout: &ClassLayout,
    class_layouts: &HashMap<crate::phases::binder::symbols::SymbolId, ClassLayout>,
    function_ids: &HashMap<String, u32>,
) -> Option<u32> {
    resolve_destructor_id_by_name(class_layouts, layout, function_ids)
}

#[allow(clippy::too_many_arguments)]
fn compile_destructor(
    symbol: &str,
    source_id: u16,
    dtor: &DestructorDeclaration,
    package_override: Option<&str>,
    env: &PipelineEmitEnv<'_>,
    pool: &mut ConstantPoolBuilder,
    synthesized_lambdas: &mut Vec<CompiledFunction>,
) -> Result<CompiledFunction, EmissionError> {
    let class_layouts = env.class_layouts;
    let function_ids = env.function_ids;
    let param_count = 1; // this is r0
    let mut func = CompiledFunction::new(symbol.to_string(), source_id, param_count, 0);
    func.is_public = false;
    func.return_type = solix_common::types::Type::Primitive(PrimitiveKind::Void);
    func.parameter_types = Vec::new();
    let mut allocator = RegisterAllocator::new(param_count);

    allocator.alloc_param("this")?;
    allocator.enter_scope();

    {
        let cls_name = extract_class_name_from_method_symbol(symbol);
        let mut emitter = env.configure_emitter(
            &mut func,
            &mut allocator,
            pool,
            synthesized_lambdas,
            Some(cls_name),
            package_override,
        );
        emitter.populate_reassigned_locals_from_block(&dtor.body);

        let simple_cls = extract_simple_class_name(cls_name);
        let super_func_id = class_layouts
            .get(cls_name)
            .or_else(|| class_layouts.get(&simple_cls))
            .and_then(|layout| layout.base_vtable_id)
            .and_then(|base_vtable_id| {
                class_layouts
                    .values()
                    .find(|layout| layout.vtable_id == base_vtable_id)
            })
            .and_then(|base_cls| {
                resolve_destructor_id_by_name(class_layouts, base_cls, function_ids)
            });
        emitter.active_super_destructor = super_func_id;

        let mut loop_stack = Vec::<LoopContext>::new();
        emitter.emit_block_statement(&dtor.body, &mut loop_stack)?;
        emitter.active_super_destructor = None;

        let has_return = emitter
            .function
            .instructions
            .last()
            .and_then(|inst| inst.opcode(0).ok())
            .is_some_and(|op| matches!(op, OpCode::Return | OpCode::ReturnValue));

        if !has_return {
            if let Some(super_func_id) = super_func_id {
                emitter.emit_super_destructor_call(super_func_id, Some(dtor.span))?;
            }
            emitter.emit_return_arc_cleanup(None);
            emitter.emit_instruction(Instruction::format_a(OpCode::Return, 0, 0, 0, 0), None);
        }
    }

    func.num_registers = allocator.peak_registers();
    Ok(func)
}

#[allow(clippy::too_many_arguments)]
fn compile_operator(
    symbol: &str,
    source_id: u16,
    op: &OperatorDeclaration,
    package_override: Option<&str>,
    env: &PipelineEmitEnv<'_>,
    pool: &mut ConstantPoolBuilder,
    synthesized_lambdas: &mut Vec<CompiledFunction>,
) -> Result<CompiledFunction, EmissionError> {
    let sources = env.sources;
    let param_count = (1 + op.parameters.len()) as u16;
    let mut func = CompiledFunction::new(symbol.to_string(), source_id, param_count, 0);
    func.is_public = op.modifiers.contains(&Modifier::Public)
        || (!op.modifiers.contains(&Modifier::Private)
            && !op.modifiers.contains(&Modifier::Internal)
            && !op.modifiers.contains(&Modifier::Protected));
    func.return_type =
        resolve_compiled_signature_type(symbol, op.return_type.span(), &op.return_type, env);
    for parameter_decl in &op.parameters {
        func.parameter_types.push(resolve_compiled_signature_type(
            symbol,
            parameter_decl.name_span,
            &parameter_decl.param_type,
            env,
        ));
    }
    let mut allocator = RegisterAllocator::new(param_count);

    allocator.alloc_param("this")?;

    for param in &op.parameters {
        let name = get_span_text(param.name_span, &sources[param.name_span.id as usize]);
        allocator.alloc_param(name)?;
    }

    allocator.enter_scope();

    {
        let cls_name = extract_class_name_from_method_symbol(symbol);
        let mut emitter = env.configure_emitter(
            &mut func,
            &mut allocator,
            pool,
            synthesized_lambdas,
            Some(cls_name),
            package_override,
        );
        emitter.populate_reassigned_locals_from_block(&op.body);

        let mut loop_stack = Vec::<LoopContext>::new();
        emitter.emit_block_statement(&op.body, &mut loop_stack)?;

        let has_return = emitter
            .function
            .instructions
            .last()
            .and_then(|inst| inst.opcode(0).ok())
            .is_some_and(|op| matches!(op, OpCode::Return | OpCode::ReturnValue));

        if !has_return {
            emitter.emit_return_arc_cleanup(None);
            emitter.emit_instruction(Instruction::format_a(OpCode::Return, 0, 0, 0, 0), None);
        }
    }

    func.num_registers = allocator.peak_registers();
    Ok(func)
}

fn get_span_text(span: solix_common::span::Span, code: &str) -> &str {
    let start = span.start as usize;
    let end = span.end as usize;
    if start <= end && end <= code.len() {
        &code[start..end]
    } else {
        ""
    }
}

fn index_monomorphized_class_symbols(
    mono_cls: &ClassDeclaration,
    symbol_table: &SymbolTable,
    sources: &[String],
    function_ids: &mut HashMap<String, u32>,
    next_func_id: &mut u32,
    generic_invocations: &HashMap<(String, String), Vec<String>>,
) {
    let cls_id = mono_cls.resolved_symbol_id.map(SymbolId);
    let mangled_name = cls_id
        .and_then(|id| symbol_table.get_symbol(id))
        .map(|sym_entry| sym_entry.fully_qualified_name.clone())
        .unwrap_or_else(|| {
            if (mono_cls.name_span.id as usize) < sources.len() {
                get_span_text(mono_cls.name_span, &sources[mono_cls.name_span.id as usize])
                    .to_string()
            } else {
                "GenericClass".to_string()
            }
        });
    let simple_name = extract_simple_class_name(&mangled_name);
    let simple_base_name = simple_name.split('<').next().unwrap_or(&simple_name);

    let source_id = mono_cls.name_span.id;
    let code = sources
        .get(source_id as usize)
        .map(|source_text| source_text.as_str())
        .unwrap_or("");

    for member in &mono_cls.members {
        match member {
            ClassMember::Method(method_decl) => {
                let method_name = get_span_text(method_decl.name_span, code);
                let arity = method_decl.parameters.len();
                let resolved_param_sig = method_decl
                    .resolved_symbol_id
                    .and_then(|id| symbol_table.get_symbol(SymbolId(id)))
                    .and_then(|symbol| {
                        if let Type::FunctionPointer {
                            ref parameter_types,
                            ..
                        } = symbol.symbol_type
                        {
                            Some(
                                parameter_types
                                    .iter()
                                    .map(ToString::to_string)
                                    .collect::<Vec<_>>()
                                    .join(","),
                            )
                        } else {
                            None
                        }
                    });
                let param_sig = resolved_param_sig.unwrap_or_else(|| {
                    method_decl
                        .parameters
                        .iter()
                        .map(|param| get_span_text(param.param_type.span(), code))
                        .collect::<Vec<_>>()
                        .join(",")
                });
                if method_decl.generic_params.is_empty() {
                    let func_id = *next_func_id;
                    *next_func_id += 1;
                    insert_member_function_keys(
                        function_ids,
                        &mangled_name,
                        method_name,
                        &param_sig,
                        arity,
                        func_id,
                    );
                    insert_member_function_keys(
                        function_ids,
                        &simple_name,
                        method_name,
                        &param_sig,
                        arity,
                        func_id,
                    );
                    if let Some((generic_base, generic_args)) = simple_name.split_once('<') {
                        let generic_suffix = format!("<{generic_args}");
                        let generic_sym = format!("{generic_base}::{method_name}{generic_suffix}");
                        let generic_arity =
                            format!("{generic_base}::{method_name}{generic_suffix}/{arity}");
                        function_ids.insert(generic_sym, func_id);
                        function_ids.insert(generic_arity, func_id);
                    }
                } else if let Some(specialization_args) = generic_invocations
                    .get(&(mangled_name.clone(), method_name.to_string()))
                    .or_else(|| {
                        generic_invocations.get(&(simple_name.clone(), method_name.to_string()))
                    })
                    .or_else(|| {
                        generic_invocations
                            .get(&(simple_base_name.to_string(), method_name.to_string()))
                    })
                    .or_else(|| generic_invocations.get(&(String::new(), method_name.to_string())))
                {
                    for args_str in specialization_args {
                        let spec_func_id = *next_func_id;
                        *next_func_id += 1;
                        let spec_name = format!("{method_name}<{args_str}>");
                        insert_member_function_keys(
                            function_ids,
                            &mangled_name,
                            &spec_name,
                            &param_sig,
                            arity,
                            spec_func_id,
                        );
                        insert_member_function_keys(
                            function_ids,
                            &simple_name,
                            &spec_name,
                            &param_sig,
                            arity,
                            spec_func_id,
                        );
                        function_ids.insert(spec_name, spec_func_id);
                    }
                }
            }
            ClassMember::Constructor(ctor) => {
                let arity = ctor.parameters.len();
                let param_sig = ctor
                    .parameters
                    .iter()
                    .map(|parameter| get_span_text(parameter.param_type.span(), code))
                    .collect::<Vec<_>>()
                    .join(",");
                let full_sym_mangled = if param_sig.is_empty() {
                    format!("{mangled_name}::{CTOR_SYMBOL}")
                } else {
                    format!("{mangled_name}::{CTOR_SYMBOL}({param_sig})")
                };
                let simple_sym_mangled = if param_sig.is_empty() {
                    format!("{simple_name}::{CTOR_SYMBOL}")
                } else {
                    format!("{simple_name}::{CTOR_SYMBOL}({param_sig})")
                };
                let full_sym_arity = format!("{mangled_name}::{CTOR_SYMBOL}/{arity}");
                let simple_sym_arity = format!("{simple_name}::{CTOR_SYMBOL}/{arity}");
                let full_sym = format!("{mangled_name}::{CTOR_SYMBOL}");
                let simple_sym = format!("{simple_name}::{CTOR_SYMBOL}");
                let func_id = *next_func_id;
                *next_func_id += 1;
                function_ids.insert(full_sym_mangled, func_id);
                function_ids.insert(simple_sym_mangled, func_id);
                function_ids.entry(full_sym_arity).or_insert(func_id);
                function_ids.entry(simple_sym_arity).or_insert(func_id);
                function_ids.entry(full_sym).or_insert(func_id);
                function_ids.entry(simple_sym).or_insert(func_id);
            }
            ClassMember::Destructor(_) => {
                let full_sym = format!("{mangled_name}::{DTOR_SYMBOL}");
                let simple_sym = format!("{simple_name}::{DTOR_SYMBOL}");
                let func_id = *next_func_id;
                *next_func_id += 1;
                function_ids.insert(full_sym, func_id);
                function_ids.insert(simple_sym, func_id);
            }
            ClassMember::Operator(op) => {
                let op_name = op_member_name(op.operator_token.as_static_str());
                let resolved_param_sig = symbol_table
                    .resolve_symbol(source_id, &mangled_name)
                    .and_then(|class_id| symbol_table.get_symbol(class_id))
                    .and_then(|class_entry| {
                        class_entry.members.iter().find_map(|&member_id| {
                            let member_entry = symbol_table.get_symbol(member_id)?;
                            if member_entry.name == op_name
                                && member_entry.span == op.span
                                && let Type::FunctionPointer {
                                    ref parameter_types,
                                    ..
                                } = member_entry.symbol_type
                            {
                                Some(
                                    parameter_types
                                        .iter()
                                        .map(ToString::to_string)
                                        .collect::<Vec<_>>()
                                        .join(","),
                                )
                            } else {
                                None
                            }
                        })
                    });
                let param_sig = resolved_param_sig.unwrap_or_else(|| {
                    op.parameters
                        .iter()
                        .map(|parameter| get_span_text(parameter.param_type.span(), code))
                        .collect::<Vec<_>>()
                        .join(",")
                });
                let full_sym = format!("{mangled_name}::{op_name}({param_sig})");
                let simple_sym = format!("{simple_name}::{op_name}({param_sig})");
                let func_id = *next_func_id;
                *next_func_id += 1;
                function_ids.insert(full_sym, func_id);
                function_ids.insert(simple_sym, func_id);
                function_ids
                    .entry(format!("{mangled_name}::{op_name}"))
                    .or_insert(func_id);
                function_ids
                    .entry(format!("{simple_name}::{op_name}"))
                    .or_insert(func_id);
            }
            _ => {}
        }
    }
}

fn compile_monomorphized_class_functions(
    mono_cls: &ClassDeclaration,
    symbol_table: &SymbolTable,
    env: &PipelineEmitEnv<'_>,
    pool: &mut ConstantPoolBuilder,
    output: &mut Vec<CompiledFunction>,
    synthesized_lambdas: &mut Vec<CompiledFunction>,
    generic_invocations: &HashMap<(String, String), Vec<String>>,
) -> Result<(), EmissionError> {
    let sources = env.sources;
    let cls_id = mono_cls.resolved_symbol_id.map(SymbolId);
    let mangled_name = cls_id
        .and_then(|id| symbol_table.get_symbol(id))
        .map(|sym_entry| sym_entry.fully_qualified_name.clone())
        .unwrap_or_else(|| {
            if (mono_cls.name_span.id as usize) < sources.len() {
                get_span_text(mono_cls.name_span, &sources[mono_cls.name_span.id as usize])
                    .to_string()
            } else {
                "GenericClass".to_string()
            }
        });
    let simple_name = extract_simple_class_name(&mangled_name);
    let simple_base_name = simple_name.split('<').next().unwrap_or(&simple_name);

    let source_id = mono_cls.name_span.id;
    let code = sources
        .get(source_id as usize)
        .map(|source_text| source_text.as_str())
        .unwrap_or("");
    let pkg_override = mangled_name
        .split('<')
        .next()
        .and_then(|base| base.rsplit_once("::").map(|(pkg, _)| pkg));

    for member in &mono_cls.members {
        match member {
            ClassMember::Method(method_decl) => {
                let method_name = get_span_text(method_decl.name_span, code);
                let param_sig = method_decl
                    .parameters
                    .iter()
                    .map(|param| get_span_text(param.param_type.span(), code))
                    .collect::<Vec<_>>()
                    .join(",");
                let full_sym = method_decl
                    .resolved_symbol_id
                    .and_then(|id| symbol_table.get_symbol(SymbolId(id)))
                    .map(|symbol| symbol.fully_qualified_name.clone())
                    .unwrap_or_else(|| format!("{mangled_name}::{method_name}({param_sig})"));
                let is_instance = !method_decl.modifiers.contains(&Modifier::Static);
                if method_decl.generic_params.is_empty() {
                    let func = compile_single_method(
                        &full_sym,
                        source_id,
                        method_decl,
                        is_instance,
                        pkg_override,
                        env,
                        pool,
                        synthesized_lambdas,
                    )?;
                    output.push(func);
                } else if let Some(specialization_args) = generic_invocations
                    .get(&(mangled_name.clone(), method_name.to_string()))
                    .or_else(|| {
                        generic_invocations.get(&(
                            extract_simple_class_name(&mangled_name),
                            method_name.to_string(),
                        ))
                    })
                    .or_else(|| {
                        generic_invocations
                            .get(&(simple_base_name.to_string(), method_name.to_string()))
                    })
                    .or_else(|| generic_invocations.get(&(String::new(), method_name.to_string())))
                {
                    for args_str in specialization_args {
                        let specialized_sym = format!("{mangled_name}::{method_name}<{args_str}>");
                        let spec_func = compile_single_method(
                            &specialized_sym,
                            source_id,
                            method_decl,
                            is_instance,
                            pkg_override,
                            env,
                            pool,
                            synthesized_lambdas,
                        )?;
                        output.push(spec_func);
                    }
                }
            }
            ClassMember::Constructor(ctor) => {
                let param_sig = ctor
                    .parameters
                    .iter()
                    .map(|parameter| get_span_text(parameter.param_type.span(), code))
                    .collect::<Vec<_>>()
                    .join(",");
                let full_sym = if param_sig.is_empty() {
                    format!("{mangled_name}::{CTOR_SYMBOL}")
                } else {
                    format!("{mangled_name}::{CTOR_SYMBOL}({param_sig})")
                };
                let func = compile_constructor(
                    &full_sym,
                    source_id,
                    mono_cls,
                    ctor,
                    pkg_override,
                    env,
                    pool,
                    synthesized_lambdas,
                )?;
                output.push(func);
            }
            ClassMember::Destructor(dtor) => {
                let full_sym = format!("{mangled_name}::{DTOR_SYMBOL}");
                let func = compile_destructor(
                    &full_sym,
                    source_id,
                    dtor,
                    pkg_override,
                    env,
                    pool,
                    synthesized_lambdas,
                )?;
                output.push(func);
            }
            ClassMember::Operator(op) => {
                let op_name = op_member_name(op.operator_token.as_static_str());
                let param_sig = op
                    .parameters
                    .iter()
                    .map(|parameter| {
                        let param_type = if let Some(mono_type) = env
                            .monomorphized_node_types
                            .get(&(mangled_name.clone(), parameter.name_span))
                        {
                            mono_type.clone()
                        } else if let Some(semantic_type) = env.node_types.get(&parameter.name_span)
                        {
                            semantic_type.clone()
                        } else {
                            resolve_annotation_type(
                                &parameter.param_type,
                                env.node_types,
                                env.sources,
                            )
                        };
                        param_type.to_string()
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                let full_sym = format!("{mangled_name}::{op_name}({param_sig})");
                let func = compile_operator(
                    &full_sym,
                    source_id,
                    op,
                    pkg_override,
                    env,
                    pool,
                    synthesized_lambdas,
                )?;
                output.push(func);
            }
            _ => {}
        }
    }
    Ok(())
}

/// Inserts typed, arity-qualified, and unsuffixed lookup keys for a class member function.
fn insert_member_function_keys(
    function_ids: &mut HashMap<String, u32>,
    owner_name: &str,
    method_name: &str,
    param_sig: &str,
    arity: usize,
    func_id: u32,
) {
    let mangled_key = if param_sig.is_empty() {
        format!("{owner_name}::{method_name}")
    } else {
        format!("{owner_name}::{method_name}({param_sig})")
    };
    function_ids.insert(mangled_key, func_id);
    if param_sig.contains(", ") {
        let compact_sig = param_sig.replace(", ", ",");
        function_ids.insert(
            format!("{owner_name}::{method_name}({compact_sig})"),
            func_id,
        );
    }
    function_ids
        .entry(format!("{owner_name}::{method_name}/{arity}"))
        .or_insert(func_id);
    function_ids
        .entry(format!("{owner_name}::{method_name}"))
        .or_insert(func_id);
}

/// Formats a `Type` using unqualified simple names so it matches source-text overload signatures.
pub(crate) fn format_simple_type_name(target_type: &Type, compact_generics: bool) -> String {
    match target_type {
        Type::Class {
            symbol_name,
            type_arguments,
        }
        | Type::Interface {
            symbol_name,
            type_arguments,
        } => {
            let short_name = symbol_name.rsplit(['.', ':']).next().unwrap_or(symbol_name);
            let normalized_short = if symbol_name == "std.string"
                || symbol_name == "std::string"
                || symbol_name == "string"
            {
                "string"
            } else {
                short_name
            };
            if type_arguments.is_empty() {
                normalized_short.to_string()
            } else {
                let separator = if compact_generics { "," } else { ", " };
                let args = type_arguments
                    .iter()
                    .map(|arg| format_simple_type_name(arg, compact_generics))
                    .collect::<Vec<_>>()
                    .join(separator);
                format!("{normalized_short}<{args}>")
            }
        }
        Type::Array {
            element_type,
            depth,
        } => {
            format!(
                "{}{}",
                format_simple_type_name(element_type, compact_generics),
                "[]".repeat(*depth)
            )
        }
        Type::Enum { symbol_name } => symbol_name
            .rsplit(['.', ':'])
            .next()
            .unwrap_or(symbol_name)
            .to_string(),
        _ => target_type.to_string(),
    }
}

/// Maps each method/function `SymbolId` in `symbol_table` to its assigned flat function index.
fn build_sym_to_func_map(
    symbol_table: &SymbolTable,
    function_ids: &HashMap<String, u32>,
) -> HashMap<SymbolId, u32> {
    let mut sym_to_func = HashMap::new();
    for entry in &symbol_table.symbols {
        let mut base_names = vec![entry.fully_qualified_name.clone()];
        if let Some(parent_id) = entry.parent_symbol
            && let Some(parent) = symbol_table.get_symbol(parent_id)
        {
            base_names.push(format!("{}::{}", parent.name, entry.name));
        }

        let mut resolved_id: Option<u32> = None;
        if let Type::FunctionPointer {
            parameter_types, ..
        } = &entry.symbol_type
            && !parameter_types.is_empty()
        {
            let full_sig = parameter_types
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(",");
            let simple_sig_spaced = parameter_types
                .iter()
                .map(|param_type| format_simple_type_name(param_type, false))
                .collect::<Vec<_>>()
                .join(",");
            let simple_sig_compact = parameter_types
                .iter()
                .map(|param_type| format_simple_type_name(param_type, true))
                .collect::<Vec<_>>()
                .join(",");
            for base_name in &base_names {
                for sig in [&full_sig, &simple_sig_spaced, &simple_sig_compact] {
                    if let Some(&func_id) = function_ids.get(&format!("{base_name}({sig})")) {
                        resolved_id = Some(func_id);
                        break;
                    }
                }
                if resolved_id.is_some() {
                    break;
                }
            }
        }

        if resolved_id.is_none() {
            for base_name in &base_names {
                if let Some(&func_id) = function_ids.get(base_name) {
                    resolved_id = Some(func_id);
                    break;
                }
            }
        }

        if let Some(func_id) = resolved_id {
            sym_to_func.insert(entry.id, func_id);
        }
    }
    sym_to_func
}

/// Identifies `(vtable_id, slot_index)` pairs that unambiguously resolve to a single concrete
/// non-virtual, non-overridden method target `func_id`, enabling static devirtualization to `CallDirect`.
fn build_direct_method_targets(
    layouts: &HashMap<SymbolId, ClassLayout>,
    symbol_table: &SymbolTable,
    sym_to_func: &HashMap<SymbolId, u32>,
) -> HashMap<(u32, usize), u32> {
    let mut children_by_base: HashMap<u32, Vec<&ClassLayout>> = HashMap::new();
    for layout in layouts.values() {
        if let Some(base_id) = layout.base_vtable_id {
            children_by_base.entry(base_id).or_default().push(layout);
        }
    }

    let mut direct_targets = HashMap::new();
    for layout in layouts.values() {
        if layout.is_extern {
            continue;
        }
        if let Some(cls_entry) = symbol_table.get_symbol(layout.class_symbol_id)
            && cls_entry.modifiers.contains(&Modifier::Extern)
        {
            continue;
        }

        // Collect all transitive subclass layouts for this class
        let mut descendants: Vec<&ClassLayout> = Vec::new();
        let mut stack: Vec<u32> = vec![layout.vtable_id];
        let mut visited_vtables: HashSet<u32> = HashSet::new();
        while let Some(current_vtable) = stack.pop() {
            if !visited_vtables.insert(current_vtable) {
                continue;
            }
            if let Some(direct_subs) = children_by_base.get(&current_vtable) {
                for &sub_layout in direct_subs {
                    descendants.push(sub_layout);
                    stack.push(sub_layout.vtable_id);
                }
            }
        }

        for (slot_idx, &method_sym_id) in layout.vtable_methods.iter().enumerate() {
            let Some(method_entry) = symbol_table.get_symbol(method_sym_id) else {
                continue;
            };
            let is_abstract = method_entry
                .modifiers
                .iter()
                .any(|modifier| matches!(modifier, Modifier::Abstract));
            let is_virtual_with_subclasses = !descendants.is_empty()
                && method_entry
                    .modifiers
                    .iter()
                    .any(|modifier| matches!(modifier, Modifier::Virtual | Modifier::Override));
            if is_abstract || is_virtual_with_subclasses {
                continue;
            }

            let overridden_in_descendant = descendants
                .iter()
                .any(|sub_layout| sub_layout.vtable_methods.get(slot_idx) != Some(&method_sym_id));
            if overridden_in_descendant {
                continue;
            }

            if let Some(&func_id) = sym_to_func.get(&method_sym_id) {
                direct_targets.insert((layout.vtable_id, slot_idx), func_id);
            }
        }
    }

    direct_targets
}

fn build_attribute_metadata_table(
    classes: &[solix_common::bytecode::CompiledClass],
    functions: &[CompiledFunction],
    sym_table: &SymbolTable,
    resolved_attrs: &crate::phases::binder::attributes::ResolvedAttributeMap,
) -> solix_common::bytecode::AttributeMetadataTable {
    use solix_common::bytecode::{
        AttributeEntry, AttributeMetadataTable, AttributeRetention, AttributeTargetKind,
    };

    let mut table = AttributeMetadataTable::default();
    if resolved_attrs.by_symbol.is_empty()
        && resolved_attrs.by_class_fqn.is_empty()
        && resolved_attrs.by_field_fqn.is_empty()
        && resolved_attrs.by_enum_fqn.is_empty()
        && resolved_attrs.by_enum_variant.is_empty()
        && resolved_attrs.by_interface_fqn.is_empty()
        && resolved_attrs.by_param_fqn.is_empty()
        && resolved_attrs.by_method_fqn.is_empty()
    {
        return table;
    }

    // Class and Field attributes
    for cls in classes {
        let cls_key = &cls.symbol;
        let cls_attrs = resolved_attrs.by_class_fqn.get(cls_key).or_else(|| {
            sym_table
                .global_names
                .get(cls_key)
                .and_then(|sym_id| resolved_attrs.by_symbol.get(sym_id))
        });
        if let Some(recs) = cls_attrs {
            for rec in recs {
                if rec.retention == AttributeRetention::Source {
                    continue;
                }
                table.entries.push(AttributeEntry {
                    target_kind: AttributeTargetKind::Class,
                    target_id: cls.vtable_id,
                    target_symbol: cls.symbol.clone(),
                    member_name: String::new(),
                    member_index: 0,
                    attribute: rec.clone(),
                });
            }
        }
        for ((owner_fqn, field_name), recs) in &resolved_attrs.by_field_fqn {
            if owner_fqn != cls_key {
                continue;
            }
            for rec in recs {
                if rec.retention == AttributeRetention::Source {
                    continue;
                }
                table.entries.push(AttributeEntry {
                    target_kind: AttributeTargetKind::Field,
                    target_id: cls.vtable_id,
                    target_symbol: cls.symbol.clone(),
                    member_name: field_name.clone(),
                    member_index: 0,
                    attribute: rec.clone(),
                });
            }
        }
    }

    // Function and Parameter attributes
    for (func_idx, func) in functions.iter().enumerate() {
        let Ok(func_id) = u32::try_from(func_idx) else {
            break;
        };
        let func_base = func.symbol.split('(').next().unwrap_or(&func.symbol);
        let func_no_arity = func_base.split('/').next().unwrap_or(func_base);
        let method_recs = resolved_attrs
            .by_method_fqn
            .get(&func.symbol)
            .or_else(|| resolved_attrs.by_method_fqn.get(func_base))
            .or_else(|| resolved_attrs.by_method_fqn.get(func_no_arity))
            .or_else(|| {
                sym_table
                    .global_names
                    .get(&func.symbol)
                    .or_else(|| sym_table.global_names.get(func_base))
                    .and_then(|sym_id| resolved_attrs.by_symbol.get(sym_id))
            });
        if let Some(recs) = method_recs {
            for rec in recs {
                if rec.retention == AttributeRetention::Source {
                    continue;
                }
                table.entries.push(AttributeEntry {
                    target_kind: AttributeTargetKind::Function,
                    target_id: func_id,
                    target_symbol: func.symbol.clone(),
                    member_name: String::new(),
                    member_index: 0,
                    attribute: rec.clone(),
                });
            }
        }
        for ((callable_fqn, param_index), recs) in &resolved_attrs.by_param_fqn {
            if callable_fqn != func_base && callable_fqn != &func.symbol {
                continue;
            }
            for rec in recs {
                if rec.retention == AttributeRetention::Source {
                    continue;
                }
                table.entries.push(AttributeEntry {
                    target_kind: AttributeTargetKind::Parameter,
                    target_id: func_id,
                    target_symbol: func.symbol.clone(),
                    member_name: param_index.to_string(),
                    member_index: *param_index,
                    attribute: rec.clone(),
                });
            }
        }
        let block_entries = resolved_attrs
            .by_block_fqn
            .get(&func.symbol)
            .or_else(|| resolved_attrs.by_block_fqn.get(func_base));
        if let Some(blocks) = block_entries {
            for (block_index, recs) in blocks {
                let pc_range_text = func
                    .block_ranges
                    .iter()
                    .find(|range| range.block_index == *block_index)
                    .map(|range| format!("{}..{}", range.start_pc, range.end_pc))
                    .unwrap_or_default();
                for rec in recs {
                    if rec.retention == AttributeRetention::Source {
                        continue;
                    }
                    table.entries.push(AttributeEntry {
                        target_kind: AttributeTargetKind::Block,
                        target_id: func_id,
                        target_symbol: func.symbol.clone(),
                        member_name: pc_range_text.clone(),
                        member_index: *block_index,
                        attribute: rec.clone(),
                    });
                }
            }
        }
    }

    // Interface, Enum, and EnumVariant attributes
    for (iface_fqn, recs) in &resolved_attrs.by_interface_fqn {
        for rec in recs {
            if rec.retention == AttributeRetention::Source {
                continue;
            }
            table.entries.push(AttributeEntry {
                target_kind: AttributeTargetKind::Interface,
                target_id: 0,
                target_symbol: iface_fqn.clone(),
                member_name: String::new(),
                member_index: 0,
                attribute: rec.clone(),
            });
        }
    }
    for (enum_fqn, recs) in &resolved_attrs.by_enum_fqn {
        for rec in recs {
            if rec.retention == AttributeRetention::Source {
                continue;
            }
            table.entries.push(AttributeEntry {
                target_kind: AttributeTargetKind::Enum,
                target_id: 0,
                target_symbol: enum_fqn.clone(),
                member_name: String::new(),
                member_index: 0,
                attribute: rec.clone(),
            });
        }
    }
    for ((enum_fqn, variant_name), recs) in &resolved_attrs.by_enum_variant {
        for rec in recs {
            if rec.retention == AttributeRetention::Source {
                continue;
            }
            table.entries.push(AttributeEntry {
                target_kind: AttributeTargetKind::EnumVariant,
                target_id: 0,
                target_symbol: enum_fqn.clone(),
                member_name: variant_name.clone(),
                member_index: 0,
                attribute: rec.clone(),
            });
        }
    }

    table
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_call_function_ids_must_fit_the_instruction_operand() {
        assert!(ensure_function_count_fits_call_targets(u16::MAX as usize + 1).is_ok());
        assert_eq!(
            ensure_function_count_fits_call_targets(u16::MAX as usize + 2),
            Err(EmissionError::FunctionIdOverflow {
                function_id: u16::MAX as u32 + 1,
                max: u16::MAX as usize,
            })
        );
    }
}
