//! Phase 0: Dependency resolution and synthetic API extraction phase.
//!
//! Executes before lexical analysis to resolve all explicit (`--deps`) and pre-loaded
//! dependencies, verify Semantic Versioning compatibility across the entire dependency graph,
//! and synthesize API interfaces (`manifest_to_source`) directly into the compilation context.

#![forbid(unsafe_code)]

use crate::CompilationContext::{CompilationContext, VisiblePackageEntry};
use crate::diagnostics::{BindingError, CompilationDiagnostic};
use crate::manifest::manifest_to_source;
use crate::phases::lexing::Span;
use crate::phases::phase::CompilationPhase;
use miette::SourceSpan;
use rustc_hash::FxHashSet as HashSet;
use solix_common::bytecode::BinaryProgram;
use solix_common::solver::{
    DependencyRequirement, DependencyVisibility, PackageVersion, SolverError,
};
use std::collections::VecDeque;

/// Dependency resolution compilation phase running before lexical analysis.
#[derive(Debug, Default, Clone)]
pub struct DependencyResolutionPhase;

impl DependencyResolutionPhase {
    /// Creates a new [`DependencyResolutionPhase`].
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl CompilationPhase for DependencyResolutionPhase {
    fn name(&self) -> &'static str {
        "Dependency Resolution"
    }

    fn run(&mut self, context: &mut CompilationContext) -> Result<(), Vec<CompilationDiagnostic>> {
        run_dependency_resolution(context)
    }
}

struct DependencyQueueItem {
    requirement: DependencyRequirement,
    requester_name: String,
    is_direct: bool,
    chain_visible: bool,
    public_reexport: bool,
    preloaded_program: Option<(PackageVersion, BinaryProgram)>,
}

/// Executes pre-lexing dependency resolution, constructs the flat pre-compile
/// visible-package dictionary, and ingests API metadata for visible packages.
pub fn run_dependency_resolution(
    context: &mut CompilationContext,
) -> Result<(), Vec<CompilationDiagnostic>> {
    let mut seeds = Vec::new();
    let explicit_spec_names: HashSet<String> = context
        .options
        .dependency_specs
        .iter()
        .map(|spec| spec.name.clone())
        .collect();

    let preloaded_binaries = context.options.dependency_binaries.clone();
    for (index, binary_program) in preloaded_binaries.iter().enumerate() {
        let package_name = if !binary_program.package_name.is_empty() {
            binary_program.package_name.clone()
        } else if !binary_program.export_manifest.package_name.is_empty() {
            binary_program.export_manifest.package_name.clone()
        } else {
            format!("lib_{index}")
        };
        if explicit_spec_names.contains(&package_name) {
            continue;
        }
        let raw_version = if !binary_program.package_version.is_empty() {
            &binary_program.package_version
        } else {
            &binary_program.export_manifest.package_version
        };
        let parsed_version =
            PackageVersion::parse(raw_version).unwrap_or_else(|_| PackageVersion::new(0, 1, 0));
        let mut requirement = DependencyRequirement::new(package_name, parsed_version);
        if !binary_program.build_profile.is_empty() {
            requirement = requirement.with_profile(binary_program.build_profile.clone());
        }
        seeds.push(DependencyQueueItem {
            requirement,
            requester_name: "compiler options".to_string(),
            is_direct: true,
            chain_visible: true,
            public_reexport: false,
            preloaded_program: Some((parsed_version, binary_program.clone())),
        });
    }

    for dependency_spec in &context.options.dependency_specs {
        let matching_preloaded = find_matching_preloaded_binary(
            &preloaded_binaries,
            &dependency_spec.name,
            dependency_spec.version,
            &dependency_spec.sha256,
        );
        seeds.push(DependencyQueueItem {
            requirement: dependency_spec.clone(),
            requester_name: "compiler options".to_string(),
            is_direct: true,
            chain_visible: true,
            public_reexport: dependency_spec.visibility.is_public(),
            preloaded_program: matching_preloaded,
        });
    }

    resolve_dependency_seeds(seeds, &preloaded_binaries, SourceSpan::from(0..0), context)
}

fn find_matching_preloaded_binary(
    preloaded_binaries: &[BinaryProgram],
    package_name: &str,
    min_version: PackageVersion,
    expected_sha256: &str,
) -> Option<(PackageVersion, BinaryProgram)> {
    let mut best_match: Option<(PackageVersion, BinaryProgram)> = None;
    for candidate in preloaded_binaries {
        let cand_name = if !candidate.package_name.is_empty() {
            candidate.package_name.as_str()
        } else {
            candidate.export_manifest.package_name.as_str()
        };
        if cand_name != package_name {
            continue;
        }
        let raw_ver = if !candidate.package_version.is_empty() {
            candidate.package_version.as_str()
        } else {
            candidate.export_manifest.package_version.as_str()
        };
        let parsed_ver =
            PackageVersion::parse(raw_ver).unwrap_or_else(|_| PackageVersion::new(0, 1, 0));
        if !parsed_ver.is_compatible_with(&min_version) {
            continue;
        }
        if !expected_sha256.is_empty() && candidate.compute_sha256() == expected_sha256 {
            return Some((parsed_ver, candidate.clone()));
        }
        if expected_sha256.is_empty()
            && best_match
                .as_ref()
                .is_none_or(|(best_ver, _)| parsed_ver > *best_ver)
        {
            best_match = Some((parsed_ver, candidate.clone()));
        }
    }
    best_match
}

fn resolve_dependency_seeds(
    seeds: Vec<DependencyQueueItem>,
    preloaded_binaries: &[BinaryProgram],
    diagnostic_span: SourceSpan,
    context: &mut CompilationContext,
) -> Result<(), Vec<CompilationDiagnostic>> {
    let mut work_queue: VecDeque<DependencyQueueItem> = seeds.into_iter().collect();
    let mut expanded_states: HashSet<(String, bool, bool)> = HashSet::default();
    let mut accumulated_diagnostics: Vec<CompilationDiagnostic> = Vec::new();
    let mut visible_to_ingest: Vec<(String, PackageVersion, BinaryProgram)> = Vec::new();

    while let Some(item) = work_queue.pop_front() {
        let resolved_pair = if let Some(preloaded) = item.preloaded_program {
            Ok(preloaded)
        } else if let Some(preloaded) = find_matching_preloaded_binary(
            preloaded_binaries,
            &item.requirement.name,
            item.requirement.version,
            &item.requirement.sha256,
        ) {
            Ok(preloaded)
        } else if let Some(solver) = &context.solver {
            let lookup_name = if let Some(ref target_profile) = item.requirement.profile {
                format!("{}-{target_profile}", item.requirement.name)
            } else {
                item.requirement.name.clone()
            };
            let resolved_pkg = if item.requirement.constraint_kind
                == solix_common::solver::VersionConstraintKind::Any
                && item.requirement.sha256.is_empty()
            {
                solver.resolve_latest(&lookup_name)
            } else {
                solver.resolve_by_sha256(
                    &lookup_name,
                    item.requirement.version,
                    &item.requirement.sha256,
                )
            };
            resolved_pkg
                .map(|solved| (solved.version, solved.program))
                .map_err(|solver_error| match solver_error {
                    SolverError::PackageNotFound { .. } => BindingError::ExternalPackageNotFound {
                        name: item.requirement.name.clone(),
                        reason: format!(
                            "Package not found in package store (requested by '{}')",
                            item.requester_name
                        ),
                        span: diagnostic_span,
                    },
                    other_error => BindingError::IncompatibleDependencyVersion {
                        name: item.requirement.name.clone(),
                        reason: format!(
                            "Failed to satisfy dependency requirement '{}@{}' (requested by '{}'): {other_error}",
                            item.requirement.name, item.requirement.version, item.requester_name
                        ),
                        span: diagnostic_span,
                    },
                })
        } else {
            Err(BindingError::ExternalPackageNotFound {
                name: item.requirement.name.clone(),
                reason: format!(
                    "Dependency '{}' requested by '{}', but no module solver is configured",
                    item.requirement.name, item.requester_name
                ),
                span: diagnostic_span,
            })
        };

        let (version, program) = match resolved_pair {
            Ok(pair) => pair,
            Err(diag_err) => {
                accumulated_diagnostics.push(CompilationDiagnostic::from(diag_err));
                continue;
            }
        };

        if !version.is_compatible_with(&item.requirement.version) {
            accumulated_diagnostics.push(CompilationDiagnostic::from(
                BindingError::IncompatibleDependencyVersion {
                    name: item.requirement.name.clone(),
                    reason: format!(
                        "Resolved version '{}' does not satisfy required '{}' (requested by '{}')",
                        version, item.requirement.version, item.requester_name
                    ),
                    span: diagnostic_span,
                },
            ));
            continue;
        }

        let actual_sha256 = program.compute_sha256();
        if context.options.verify_checksums
            && !item.requirement.sha256.is_empty()
            && item.requirement.sha256 != actual_sha256
        {
            accumulated_diagnostics.push(CompilationDiagnostic::from(
                BindingError::DependencyChecksumMismatch {
                    name: item.requirement.name.clone(),
                    version: item.requirement.version.to_string(),
                    expected_sha256: item.requirement.sha256.clone(),
                    actual_sha256,
                    span: diagnostic_span,
                },
            ));
            continue;
        }

        let identity_key = if actual_sha256.is_empty() {
            format!("{}@{}", item.requirement.name, version)
        } else {
            actual_sha256.clone()
        };
        if !expanded_states.insert((
            identity_key.clone(),
            item.chain_visible,
            item.public_reexport,
        )) {
            continue;
        }

        ensure_dependency_binary_mounted(context, &program, &actual_sha256);

        if item.chain_visible {
            let hash16 = solix_common::sha256_prefix_16(&actual_sha256).to_string();
            let mut conflict_detected = false;
            if let Some(existing_entry) = context.visible_packages.get_mut(&item.requirement.name) {
                let hash_conflict = !existing_entry.sha256.is_empty()
                    && !actual_sha256.is_empty()
                    && existing_entry.sha256 != actual_sha256;
                let major_conflict = existing_entry.version.major != version.major;
                if hash_conflict || major_conflict {
                    let existing_identity = if existing_entry.hash16.is_empty() {
                        format!("{}@{}", existing_entry.package_name, existing_entry.version)
                    } else {
                        format!(
                            "{}#{} ({})",
                            existing_entry.package_name,
                            existing_entry.hash16,
                            existing_entry.version
                        )
                    };
                    let conflicting_identity = if hash16.is_empty() {
                        format!("{}@{version}", item.requirement.name)
                    } else {
                        format!("{}#{hash16} ({version})", item.requirement.name)
                    };
                    accumulated_diagnostics.push(CompilationDiagnostic::from(
                        BindingError::VisiblePackageConflict {
                            name: item.requirement.name.clone(),
                            existing_identity,
                            conflicting_identity,
                            span: diagnostic_span,
                        },
                    ));
                    conflict_detected = true;
                } else {
                    existing_entry.is_direct |= item.is_direct;
                    existing_entry.is_public_reexport |= item.public_reexport;
                }
            } else {
                context.visible_packages.insert(
                    item.requirement.name.clone(),
                    VisiblePackageEntry {
                        package_name: item.requirement.name.clone(),
                        version,
                        profile: item.requirement.profile.clone(),
                        sha256: actual_sha256.clone(),
                        hash16,
                        is_direct: item.is_direct,
                        is_public_reexport: item.public_reexport,
                    },
                );
                visible_to_ingest.push((item.requirement.name.clone(), version, program.clone()));
            }

            if conflict_detected {
                continue;
            }
        }

        if item.is_direct {
            let should_embed_hash = context.options.verify_checksums
                && context.options.link_mode != crate::CompilationContext::LinkMode::Static;
            let mut recorded_requirement =
                DependencyRequirement::new(item.requirement.name.clone(), version)
                    .with_visibility(item.requirement.visibility);
            if should_embed_hash && !actual_sha256.is_empty() {
                recorded_requirement = recorded_requirement.with_sha256(actual_sha256.clone());
            }
            if let Some(ref profile_name) = item.requirement.profile {
                recorded_requirement = recorded_requirement.with_profile(profile_name.clone());
            }
            context
                .dependencies_map
                .entry(item.requirement.name.clone())
                .and_modify(|existing| {
                    if item.requirement.visibility.is_public() {
                        existing.visibility = DependencyVisibility::Public;
                    }
                })
                .or_insert(recorded_requirement);
        }

        for transitive in &program.export_manifest.dependencies {
            let child_chain_visible = item.chain_visible && transitive.visibility.is_public();
            let child_public_reexport = item.public_reexport && transitive.visibility.is_public();
            work_queue.push_back(DependencyQueueItem {
                requirement: transitive.clone(),
                requester_name: item.requirement.name.clone(),
                is_direct: false,
                chain_visible: child_chain_visible,
                public_reexport: child_public_reexport,
                preloaded_program: None,
            });
        }
    }

    if !accumulated_diagnostics.is_empty() {
        return Err(accumulated_diagnostics);
    }

    visible_to_ingest.sort_by(|left_pkg, right_pkg| left_pkg.0.cmp(&right_pkg.0));
    for (package_name, version, program) in visible_to_ingest {
        if context.loaded_api_packages.insert(package_name.clone()) {
            ingest_package_api_source(&package_name, version, program, diagnostic_span, context)?;
        }
    }

    Ok(())
}

fn ensure_dependency_binary_mounted(
    context: &mut CompilationContext,
    program: &BinaryProgram,
    actual_sha256: &str,
) {
    let already_mounted = context.options.dependency_binaries.iter().any(|existing| {
        if !actual_sha256.is_empty() {
            let existing_sha = existing.compute_sha256();
            !existing_sha.is_empty() && existing_sha == actual_sha256
        } else {
            !existing.package_name.is_empty() && existing.package_name == program.package_name
        }
    });
    if !already_mounted {
        context.options.dependency_binaries.push(program.clone());
    }
}

fn ingest_package_api_source(
    package_name: &str,
    version: PackageVersion,
    program: BinaryProgram,
    import_span: SourceSpan,
    context: &mut CompilationContext,
) -> Result<(), Vec<CompilationDiagnostic>> {
    if !program.has_export_ast() {
        return Err(vec![CompilationDiagnostic::from(
            BindingError::DependencyMissingExportedAst {
                name: package_name.to_string(),
                span: import_span,
            },
        )]);
    }

    let (source_name, source_code) = if !program.export_manifest.api_header.is_empty() {
        (
            format!("{package_name}@{version}.slx"),
            program.export_manifest.api_header.clone(),
        )
    } else {
        let manifest_json =
            serde_json::to_string(&program.export_manifest).map_err(|serialize_error| {
                vec![CompilationDiagnostic::from(
                    BindingError::ExternalPackageNotFound {
                        name: package_name.to_string(),
                        reason: format!("Failed to serialize export manifest: {serialize_error}"),
                        span: import_span,
                    },
                )]
            })?;

        manifest_to_source(&manifest_json).map_err(|synthesis_error| {
            vec![CompilationDiagnostic::from(
                BindingError::ExternalPackageNotFound {
                    name: package_name.to_string(),
                    reason: format!("Failed to synthesize API source: {synthesis_error}"),
                    span: import_span,
                },
            )]
        })?
    };

    let source_id = context
        .add_source(source_name, &source_code)
        .map_err(|diagnostic| vec![diagnostic])?;
    context.mark_external_source(source_id);
    context
        .external_source_packages
        .insert(source_id, package_name.trim().replace('.', "::"));

    let actual_sha256 = program.compute_sha256();
    ensure_dependency_binary_mounted(context, &program, &actual_sha256);

    if !program.export_manifest.exported_ast_bytes.is_empty() {
        if let Some(mut lazy_ast) = try_deserialize_indexed_ast(
            &program.export_manifest.exported_ast_bytes,
            package_name,
            context,
            &source_code,
        ) {
            crate::phases::parser::statements::remap_program_ast_source_id(
                &mut lazy_ast,
                source_id,
            );
            context.ast[source_id as usize] = Some(lazy_ast);
            return Ok(());
        }

        let deserialized_result = bincode::deserialize::<
            crate::phases::parser::statements::ProgramAst,
        >(&program.export_manifest.exported_ast_bytes)
        .or_else(|_| {
            serde_json::from_slice::<crate::phases::parser::statements::ProgramAst>(
                &program.export_manifest.exported_ast_bytes,
            )
        });

        if let Ok(mut deserialized_ast) = deserialized_result {
            crate::phases::parser::statements::remap_program_ast_source_id(
                &mut deserialized_ast,
                source_id,
            );
            selectively_prune_ast(&mut deserialized_ast, package_name, context, &source_code);
            context.ast[source_id as usize] = Some(deserialized_ast);
            return Ok(());
        }
    }

    let (tokens, lex_errors) =
        crate::phases::lexing::lexer::tokenize_source(source_id, &source_code);
    if !lex_errors.is_empty() {
        let diagnostics = lex_errors
            .into_iter()
            .map(|error| CompilationDiagnostic::from(error).with_source_id(source_id))
            .collect();
        return Err(diagnostics);
    }
    context.tokens[source_id as usize] = tokens;

    let ast = crate::phases::parser::parse_source(
        source_id,
        &context.tokens[source_id as usize],
        &source_code,
    )
    .map_err(|parse_errors| {
        parse_errors
            .into_iter()
            .map(|error| CompilationDiagnostic::from(error).with_source_id(source_id))
            .collect::<Vec<_>>()
    })?;

    context.ast[source_id as usize] = Some(ast);
    Ok(())
}

/// Dynamically resolves an external package requirement during parsing (from `extern import`),
/// validates its unbroken `public` dependency chain into the visible-package dictionary,
/// and synthesizes the API source into the compilation context.
pub fn resolve_extern_import(
    package_name: &str,
    import_span: Span,
    context: &mut CompilationContext,
) -> Result<(), Vec<CompilationDiagnostic>> {
    if context.visible_packages.contains_key(package_name)
        || context.loaded_api_packages.contains(package_name)
    {
        return Ok(());
    }

    let solver = context.solver.clone().ok_or_else(|| {
        vec![CompilationDiagnostic::from(
            BindingError::ExternalPackageNotFound {
                name: package_name.to_string(),
                reason: "No module solver configured in compilation context".to_string(),
                span: import_span.to_source_span(),
            },
        )]
    })?;

    let solved_package = solver
        .resolve_latest(package_name)
        .map_err(|solver_error| match solver_error {
            SolverError::PackageNotFound { .. } => vec![CompilationDiagnostic::from(
                BindingError::ExternalPackageNotFound {
                    name: package_name.to_string(),
                    reason: "Package not found in package store".to_string(),
                    span: import_span.to_source_span(),
                },
            )],
            other_error => vec![CompilationDiagnostic::from(
                BindingError::IncompatibleDependencyVersion {
                    name: package_name.to_string(),
                    reason: format!("Failed to resolve package '{package_name}': {other_error}"),
                    span: import_span.to_source_span(),
                },
            )],
        })?;

    let seed = DependencyQueueItem {
        requirement: DependencyRequirement::new(package_name.to_string(), solved_package.version),
        requester_name: "extern import".to_string(),
        is_direct: true,
        chain_visible: true,
        public_reexport: false,
        preloaded_program: Some((solved_package.version, solved_package.program)),
    };

    resolve_dependency_seeds(vec![seed], &[], import_span.to_source_span(), context)
}

fn get_span_slice(span: Span, source_text: &str) -> &str {
    let start_offset = span.start as usize;
    let end_offset = span.end as usize;
    if start_offset <= end_offset && end_offset <= source_text.len() {
        &source_text[start_offset..end_offset]
    } else {
        ""
    }
}

fn collect_type_names(
    annotation: &crate::phases::parser::statements::TypeAnnotation,
    source_text: &str,
    target_set: &mut HashSet<String>,
) {
    use crate::phases::parser::statements::TypeAnnotation;
    match annotation {
        TypeAnnotation::Primitive { .. } => {}
        TypeAnnotation::Named { path, .. } => {
            if let Some(last_segment) = path.last() {
                let simple_name = get_span_slice(*last_segment, source_text);
                if !simple_name.is_empty() {
                    target_set.insert(simple_name.to_string());
                }
            }
            let segments: Vec<&str> = path
                .iter()
                .map(|span| get_span_slice(*span, source_text))
                .filter(|segment| !segment.is_empty())
                .collect();
            if !segments.is_empty() {
                target_set.insert(segments.join("::"));
            }
        }
        TypeAnnotation::Generic {
            base, arguments, ..
        } => {
            collect_type_names(base, source_text, target_set);
            for argument in arguments {
                collect_type_names(argument, source_text, target_set);
            }
        }
        TypeAnnotation::Array { element_type, .. } => {
            collect_type_names(element_type, source_text, target_set);
        }
        TypeAnnotation::Tuple { elements, .. } => {
            for element in elements {
                collect_type_names(element, source_text, target_set);
            }
        }
        TypeAnnotation::FunctionPointer {
            return_type,
            parameters,
            ..
        } => {
            collect_type_names(return_type, source_text, target_set);
            for parameter in parameters {
                collect_type_names(parameter, source_text, target_set);
            }
        }
    }
}

fn collect_identifiers_from_slice(slice: &str, target_set: &mut HashSet<String>) {
    let bytes = slice.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte.is_ascii_alphabetic() || byte == b'_' {
            let start = index;
            index += 1;
            while index < bytes.len()
                && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_')
            {
                index += 1;
            }
            target_set.insert(slice[start..index].to_string());
        } else {
            index += 1;
        }
    }
}

fn collect_user_identifiers(context: &CompilationContext, target_set: &mut HashSet<String>) {
    use crate::phases::lexing::TokenKind;
    for (source_idx, source_text) in context.sources.iter().enumerate() {
        if u16::try_from(source_idx).is_ok_and(|id| context.is_external_source(id)) {
            continue;
        }
        if let Some(tokens) = context.tokens.get(source_idx)
            && !tokens.is_empty()
        {
            for token in tokens {
                if token.kind == TokenKind::Identifier {
                    let lexeme = context.get_lexeme(token.span);
                    if !lexeme.is_empty() {
                        target_set.insert(lexeme.to_string());
                    }
                }
            }
        } else {
            collect_identifiers_from_slice(source_text, target_set);
        }
    }
}

fn strip_comments_and_strings(source_text: &str) -> String {
    let bytes = source_text.as_bytes();
    let mut sanitized = String::with_capacity(source_text.len());
    let mut idx = 0usize;
    while idx < bytes.len() {
        if bytes[idx] == b'/' && idx + 1 < bytes.len() && bytes[idx + 1] == b'/' {
            idx += 2;
            while idx < bytes.len() && bytes[idx] != b'\n' {
                idx += 1;
            }
            sanitized.push(' ');
        } else if bytes[idx] == b'/' && idx + 1 < bytes.len() && bytes[idx + 1] == b'*' {
            idx += 2;
            while idx + 1 < bytes.len() && !(bytes[idx] == b'*' && bytes[idx + 1] == b'/') {
                idx += 1;
            }
            idx = (idx + 2).min(bytes.len());
            sanitized.push(' ');
        } else if bytes[idx] == b'"' || bytes[idx] == b'\'' {
            let quote = bytes[idx];
            idx += 1;
            while idx < bytes.len() {
                if bytes[idx] == b'\\' && idx + 1 < bytes.len() {
                    idx += 2;
                    continue;
                }
                if bytes[idx] == quote {
                    idx += 1;
                    break;
                }
                idx += 1;
            }
            sanitized.push(' ');
        } else {
            let ch = source_text[idx..].chars().next().unwrap_or(' ');
            sanitized.push(ch);
            idx += ch.len_utf8();
        }
    }
    sanitized
}

fn import_matches_package_prefix(segments: &[&str], package_segments: &[&str]) -> bool {
    !package_segments.is_empty()
        && segments.len() >= package_segments.len()
        && &segments[..package_segments.len()] == package_segments
}

fn scan_raw_source_imports(
    source_text: &str,
    package_name: &str,
    has_any_package_import: &mut bool,
    has_wildcard_import: &mut bool,
    imported_symbols: &mut HashSet<String>,
) {
    let sanitized_source = strip_comments_and_strings(source_text);
    let normalized_pkg = package_name.replace("::", ".");
    let pkg_segments: Vec<&str> = normalized_pkg
        .split('.')
        .map(str::trim)
        .filter(|segment| !segment.is_empty())
        .collect();
    for statement in sanitized_source.split(';') {
        let trimmed = statement.trim();
        let rest = if let Some(after) = trimmed.strip_prefix("extern") {
            let after_ws = after.trim_start();
            if let Some(after_import) = after_ws.strip_prefix("import") {
                after_import.trim()
            } else {
                continue;
            }
        } else if let Some(after_import) = trimmed.strip_prefix("import") {
            after_import.trim()
        } else {
            continue;
        };

        let without_alias = rest
            .split_once(" as ")
            .map_or(rest, |(path_part, _)| path_part)
            .trim();
        let normalized = without_alias.replace("::", ".");
        let segments: Vec<&str> = normalized
            .split('.')
            .map(str::trim)
            .filter(|segment| !segment.is_empty())
            .collect();
        if !import_matches_package_prefix(&segments, &pkg_segments) {
            continue;
        }
        *has_any_package_import = true;
        if segments.len() == pkg_segments.len() || segments.last().copied() == Some("*") {
            *has_wildcard_import = true;
        } else if let Some(last_segment) = segments.last() {
            imported_symbols.insert(segments.join("::"));
            imported_symbols.insert((*last_segment).to_string());
        }
    }
}

fn collect_needed_seed_symbols(
    package_name: &str,
    context: &CompilationContext,
) -> Option<HashSet<String>> {
    let mut has_wildcard_import = false;
    let mut imported_symbols = HashSet::default();
    let mut has_any_package_import = false;
    let normalized_pkg = package_name.replace("::", ".");
    let pkg_segments: Vec<&str> = normalized_pkg
        .split('.')
        .map(str::trim)
        .filter(|segment| !segment.is_empty())
        .collect();

    for (source_idx, user_source_text) in context.sources.iter().enumerate() {
        if u16::try_from(source_idx).is_ok_and(|id| context.is_external_source(id)) {
            continue;
        }
        if let Some(Some(user_ast)) = context.ast.get(source_idx) {
            for import_statement in &user_ast.imports {
                let symbol_segments: Vec<String> = import_statement
                    .path
                    .iter()
                    .map(|span| context.get_lexeme(*span).to_string())
                    .collect();
                let seg_refs: Vec<&str> = symbol_segments.iter().map(String::as_str).collect();
                if !import_matches_package_prefix(&seg_refs, &pkg_segments) {
                    continue;
                }
                has_any_package_import = true;
                if symbol_segments.len() == pkg_segments.len() || import_statement.is_wildcard {
                    has_wildcard_import = true;
                } else {
                    imported_symbols.insert(symbol_segments.join("::"));
                    if let Some(last_segment) = symbol_segments.last() {
                        imported_symbols.insert(last_segment.clone());
                    }
                }
            }
        } else {
            scan_raw_source_imports(
                user_source_text,
                package_name,
                &mut has_any_package_import,
                &mut has_wildcard_import,
                &mut imported_symbols,
            );
        }
    }

    if !has_any_package_import {
        return None;
    }

    let mut needed_symbols = imported_symbols;
    if has_wildcard_import {
        collect_user_identifiers(context, &mut needed_symbols);
    }
    needed_symbols.insert("String".to_string());
    needed_symbols.insert("IStringable".to_string());
    needed_symbols.insert("Object".to_string());
    Some(needed_symbols)
}

fn try_deserialize_indexed_ast(
    bytes: &[u8],
    package_name: &str,
    context: &CompilationContext,
    source_text: &str,
) -> Option<crate::phases::parser::statements::ProgramAst> {
    use crate::phases::export_api::{INDEXED_AST_MAGIC, IndexedAstHeader};
    use crate::phases::parser::statements::ProgramAst;
    use crate::phases::parser::statements::declarations::Declaration;

    if !bytes.starts_with(INDEXED_AST_MAGIC) || bytes.len() < INDEXED_AST_MAGIC.len() + 4 {
        return None;
    }
    let len_start = INDEXED_AST_MAGIC.len();
    let len_bytes: [u8; 4] = bytes[len_start..len_start + 4].try_into().ok()?;
    let header_len = u32::from_le_bytes(len_bytes) as usize;
    let header_start = len_start + 4;
    let header_end = header_start.checked_add(header_len)?;
    if header_end > bytes.len() {
        return None;
    }
    let header: IndexedAstHeader = bincode::deserialize(&bytes[header_start..header_end]).ok()?;
    let decl_blobs = &bytes[header_end..];

    let needed_opt = collect_needed_seed_symbols(package_name, context);
    let mut selected = vec![false; header.entries.len()];
    if let Some(mut needed_symbols) = needed_opt {
        for alias in &header.aliases {
            collect_type_names(&alias.target_type, source_text, &mut needed_symbols);
        }
        let core_namespace_prefix = format!("{package_name}::core");
        loop {
            let size_before = needed_symbols.len();
            for (entry_idx, entry) in header.entries.iter().enumerate() {
                if selected[entry_idx] {
                    continue;
                }
                let is_needed = entry.always_keep
                    || needed_symbols.contains(&entry.simple_name)
                    || needed_symbols.contains(&entry.qualified_name)
                    || (!entry.namespace.is_empty()
                        && entry.namespace != package_name
                        && needed_symbols.contains(&entry.namespace))
                    || entry.namespace.starts_with(&core_namespace_prefix);
                if is_needed {
                    selected[entry_idx] = true;
                    for referenced in &entry.referenced_names {
                        needed_symbols.insert(referenced.clone());
                    }
                }
            }
            if needed_symbols.len() == size_before {
                break;
            }
        }
    } else {
        selected.fill(true);
    }

    let mut declarations = Vec::new();
    for (entry_idx, entry) in header.entries.iter().enumerate() {
        if !selected[entry_idx] {
            continue;
        }
        let start = entry.byte_offset as usize;
        let end = start.checked_add(entry.byte_len as usize)?;
        if end > decl_blobs.len() {
            return None;
        }
        let decl: Declaration = bincode::deserialize(&decl_blobs[start..end]).ok()?;
        declarations.push(decl);
    }

    Some(ProgramAst {
        source_id: header.source_id,
        span: header.span,
        package: header.package,
        imports: header.imports,
        aliases: header.aliases,
        declarations,
    })
}

fn selectively_prune_ast(
    ast: &mut crate::phases::parser::statements::ProgramAst,
    package_name: &str,
    context: &CompilationContext,
    source_text: &str,
) {
    use crate::phases::parser::statements::{ClassMember, Declaration};

    let imported_namespaces: HashSet<String> = HashSet::default();
    let Some(mut needed_symbols) = collect_needed_seed_symbols(package_name, context) else {
        return;
    };

    for alias in &ast.aliases {
        collect_type_names(&alias.target_type, source_text, &mut needed_symbols);
    }

    let core_namespace_prefix = format!("{package_name}::core");

    loop {
        let size_before = needed_symbols.len();

        for declaration in &ast.declarations {
            match declaration {
                Declaration::Class(class_declaration) => {
                    let class_name = get_span_slice(class_declaration.name_span, source_text);
                    let namespace_segments: Vec<&str> = class_declaration
                        .namespace_path
                        .iter()
                        .map(|span| get_span_slice(*span, source_text))
                        .filter(|segment| !segment.is_empty())
                        .collect();
                    let namespace = namespace_segments.join("::");
                    let qualified_name = if namespace.is_empty() {
                        class_name.to_string()
                    } else {
                        format!("{namespace}::{class_name}")
                    };

                    let is_needed = needed_symbols.contains(class_name)
                        || needed_symbols.contains(&qualified_name)
                        || imported_namespaces.contains(&namespace)
                        || namespace.starts_with(&core_namespace_prefix);

                    if is_needed {
                        if let Some(super_class) = &class_declaration.super_class {
                            collect_type_names(super_class, source_text, &mut needed_symbols);
                        }
                        for interface_type in &class_declaration.interfaces {
                            collect_type_names(interface_type, source_text, &mut needed_symbols);
                        }
                        for member in &class_declaration.members {
                            match member {
                                ClassMember::Field(field_declaration) => {
                                    collect_type_names(
                                        &field_declaration.field_type,
                                        source_text,
                                        &mut needed_symbols,
                                    );
                                    if field_declaration.initializer.is_some() {
                                        let slice =
                                            get_span_slice(field_declaration.span, source_text);
                                        collect_identifiers_from_slice(slice, &mut needed_symbols);
                                    }
                                }
                                ClassMember::Method(method_declaration) => {
                                    collect_type_names(
                                        &method_declaration.return_type,
                                        source_text,
                                        &mut needed_symbols,
                                    );
                                    for parameter in &method_declaration.parameters {
                                        collect_type_names(
                                            &parameter.param_type,
                                            source_text,
                                            &mut needed_symbols,
                                        );
                                    }
                                    if let Some(body) = &method_declaration.body {
                                        let slice = get_span_slice(body.span, source_text);
                                        collect_identifiers_from_slice(slice, &mut needed_symbols);
                                    }
                                }
                                ClassMember::Constructor(ctor_declaration) => {
                                    for parameter in &ctor_declaration.parameters {
                                        collect_type_names(
                                            &parameter.param_type,
                                            source_text,
                                            &mut needed_symbols,
                                        );
                                    }
                                    let slice =
                                        get_span_slice(ctor_declaration.body.span, source_text);
                                    collect_identifiers_from_slice(slice, &mut needed_symbols);
                                }
                                _ => {}
                            }
                        }
                    }
                }
                Declaration::Interface(interface_declaration) => {
                    let iface_name = get_span_slice(interface_declaration.name_span, source_text);
                    let namespace_segments: Vec<&str> = interface_declaration
                        .namespace_path
                        .iter()
                        .map(|span| get_span_slice(*span, source_text))
                        .filter(|segment| !segment.is_empty())
                        .collect();
                    let namespace = namespace_segments.join("::");
                    let qualified_name = if namespace.is_empty() {
                        iface_name.to_string()
                    } else {
                        format!("{namespace}::{iface_name}")
                    };
                    if needed_symbols.contains(iface_name)
                        || needed_symbols.contains(&qualified_name)
                        || imported_namespaces.contains(&namespace)
                        || namespace.starts_with(&core_namespace_prefix)
                    {
                        for super_iface in &interface_declaration.super_interfaces {
                            collect_type_names(super_iface, source_text, &mut needed_symbols);
                        }
                        for method_declaration in &interface_declaration.methods {
                            collect_type_names(
                                &method_declaration.return_type,
                                source_text,
                                &mut needed_symbols,
                            );
                            for parameter in &method_declaration.parameters {
                                collect_type_names(
                                    &parameter.param_type,
                                    source_text,
                                    &mut needed_symbols,
                                );
                            }
                        }
                    }
                }
                Declaration::Method(method_declaration) => {
                    let method_name = get_span_slice(method_declaration.name_span, source_text);
                    let namespace_segments: Vec<&str> = method_declaration
                        .namespace_path
                        .iter()
                        .map(|span| get_span_slice(*span, source_text))
                        .filter(|segment| !segment.is_empty())
                        .collect();
                    let namespace = namespace_segments.join("::");
                    let qualified_name = if namespace.is_empty() {
                        method_name.to_string()
                    } else {
                        format!("{namespace}::{method_name}")
                    };
                    if needed_symbols.contains(method_name)
                        || needed_symbols.contains(&qualified_name)
                        || imported_namespaces.contains(&namespace)
                        || namespace.starts_with(&core_namespace_prefix)
                    {
                        collect_type_names(
                            &method_declaration.return_type,
                            source_text,
                            &mut needed_symbols,
                        );
                        for parameter in &method_declaration.parameters {
                            collect_type_names(
                                &parameter.param_type,
                                source_text,
                                &mut needed_symbols,
                            );
                        }
                        if let Some(body) = &method_declaration.body {
                            let slice = get_span_slice(body.span, source_text);
                            collect_identifiers_from_slice(slice, &mut needed_symbols);
                        }
                    }
                }
                Declaration::Field(field_declaration) => {
                    let field_name = get_span_slice(field_declaration.name_span, source_text);
                    let namespace_segments: Vec<&str> = field_declaration
                        .namespace_path
                        .iter()
                        .map(|span| get_span_slice(*span, source_text))
                        .filter(|segment| !segment.is_empty())
                        .collect();
                    let namespace = namespace_segments.join("::");
                    let qualified_name = if namespace.is_empty() {
                        field_name.to_string()
                    } else {
                        format!("{namespace}::{field_name}")
                    };
                    if needed_symbols.contains(field_name)
                        || needed_symbols.contains(&qualified_name)
                        || imported_namespaces.contains(&namespace)
                        || namespace.starts_with(&core_namespace_prefix)
                    {
                        collect_type_names(
                            &field_declaration.field_type,
                            source_text,
                            &mut needed_symbols,
                        );
                        if field_declaration.initializer.is_some() {
                            let slice = get_span_slice(field_declaration.span, source_text);
                            collect_identifiers_from_slice(slice, &mut needed_symbols);
                        }
                    }
                }
                _ => {}
            }
        }

        if needed_symbols.len() == size_before {
            break;
        }
    }

    // Retained for future explicit namespace-level whitelisting if needed.
    let _ = &imported_namespaces;

    ast.declarations.retain(|declaration| match declaration {
        Declaration::Class(class_declaration) => {
            let class_name = get_span_slice(class_declaration.name_span, source_text);
            let namespace_segments: Vec<&str> = class_declaration
                .namespace_path
                .iter()
                .map(|span| get_span_slice(*span, source_text))
                .filter(|segment| !segment.is_empty())
                .collect();
            let namespace = namespace_segments.join("::");
            let qualified_name = if namespace.is_empty() {
                class_name.to_string()
            } else {
                format!("{namespace}::{class_name}")
            };

            needed_symbols.contains(class_name)
                || needed_symbols.contains(&qualified_name)
                || imported_namespaces.contains(&namespace)
                || namespace.starts_with(&format!("{package_name}::core"))
        }
        Declaration::Interface(interface_declaration) => {
            let iface_name = get_span_slice(interface_declaration.name_span, source_text);
            let namespace_segments: Vec<&str> = interface_declaration
                .namespace_path
                .iter()
                .map(|span| get_span_slice(*span, source_text))
                .filter(|segment| !segment.is_empty())
                .collect();
            let namespace = namespace_segments.join("::");
            let qualified_name = if namespace.is_empty() {
                iface_name.to_string()
            } else {
                format!("{namespace}::{iface_name}")
            };

            needed_symbols.contains(iface_name)
                || needed_symbols.contains(&qualified_name)
                || imported_namespaces.contains(&namespace)
                || namespace.starts_with(&format!("{package_name}::core"))
        }
        Declaration::Enum(enum_declaration) => {
            let enum_name = get_span_slice(enum_declaration.name_span, source_text);
            let namespace_segments: Vec<&str> = enum_declaration
                .namespace_path
                .iter()
                .map(|span| get_span_slice(*span, source_text))
                .filter(|segment| !segment.is_empty())
                .collect();
            let namespace = namespace_segments.join("::");
            let qualified_name = if namespace.is_empty() {
                enum_name.to_string()
            } else {
                format!("{namespace}::{enum_name}")
            };

            needed_symbols.contains(enum_name)
                || needed_symbols.contains(&qualified_name)
                || imported_namespaces.contains(&namespace)
                || namespace.starts_with(&format!("{package_name}::core"))
        }
        Declaration::Method(method_declaration) => {
            let method_name = get_span_slice(method_declaration.name_span, source_text);
            let namespace_segments: Vec<&str> = method_declaration
                .namespace_path
                .iter()
                .map(|span| get_span_slice(*span, source_text))
                .filter(|segment| !segment.is_empty())
                .collect();
            let namespace = namespace_segments.join("::");
            let qualified_name = if namespace.is_empty() {
                method_name.to_string()
            } else {
                format!("{namespace}::{method_name}")
            };

            needed_symbols.contains(method_name)
                || needed_symbols.contains(&qualified_name)
                || imported_namespaces.contains(&namespace)
                || namespace.starts_with(&format!("{package_name}::core"))
        }
        Declaration::Field(field_declaration) => {
            let field_name = get_span_slice(field_declaration.name_span, source_text);
            let namespace_segments: Vec<&str> = field_declaration
                .namespace_path
                .iter()
                .map(|span| get_span_slice(*span, source_text))
                .filter(|segment| !segment.is_empty())
                .collect();
            let namespace = namespace_segments.join("::");
            let qualified_name = if namespace.is_empty() {
                field_name.to_string()
            } else {
                format!("{namespace}::{field_name}")
            };

            needed_symbols.contains(field_name)
                || needed_symbols.contains(&qualified_name)
                || imported_namespaces.contains(&namespace)
                || namespace.starts_with(&format!("{package_name}::core"))
        }
        _ => true,
    });
}
