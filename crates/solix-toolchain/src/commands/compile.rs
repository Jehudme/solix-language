//! The `solix compile` command driver.

#![forbid(unsafe_code)]

use crate::cli::{CompileArgs, CompilePackageArgs, CompileSourceArgs, CompileSubcommand};
use crate::diagnostics::render_diagnostics;
use crate::solver::{
    ClientModuleSolver, InstalledPackageResolver, ManifestPackageResolver,
    resolve_package_store_dir,
};
use crate::telemetry::CompileMetricsReport;
use anyhow::{Context, Result, bail};
use solix_common::bytecode::{BinaryProgram, extract_api_manifest};
use solix_common::project::ProjectManifest;
use solix_common::solver::DependencyRequirement;
use solix_compilation::CompilationContext::{CompilationContext, CompilationOptions};
use solix_compilation::CompilationPipeline;
use solix_compilation::manifest_to_source;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

/// Canonicalizes and deduplicates source file paths while preserving discovery order.
///
/// Falls back to the original path when canonicalization fails so downstream file-read
/// diagnostics report the user-supplied path.
pub(crate) fn deduplicate_source_paths(source_paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen_canonical = std::collections::HashSet::new();
    let mut deduplicated = Vec::with_capacity(source_paths.len());
    for source_path in source_paths {
        let canonical_or_raw = solix_common::canonicalize_host_path(&source_path)
            .unwrap_or_else(|_| source_path.clone());
        if seen_canonical.insert(canonical_or_raw.clone()) {
            deduplicated.push(canonical_or_raw);
        }
    }
    deduplicated
}

/// Maps a resolved manifest profile to the compiler [`solix_compilation::BuildProfile`].
///
/// Profiles with `opt_level >= 2` and `debug_symbols == false` (and not named `"test"`)
/// resolve to `Release`; profiles with `debug_symbols: true` or `opt_level < 2` resolve to `Debug`.
pub(crate) fn derive_compiler_profile(
    resolved_profile: &solix_common::project::ResolvedProfile,
) -> solix_compilation::BuildProfile {
    if resolved_profile.name == "test" {
        solix_compilation::BuildProfile::Test
    } else if resolved_profile.opt_level >= 2 && !resolved_profile.debug_symbols {
        solix_compilation::BuildProfile::Release
    } else {
        solix_compilation::BuildProfile::Debug
    }
}

/// Recursively walks `directory_path` collecting all files with `.slx` extension in sorted order.
pub(crate) fn collect_slx_sources_recursively(
    directory_path: &Path,
    collected_sources: &mut Vec<PathBuf>,
) -> Result<()> {
    let mut entries = Vec::new();
    for entry_result in fs::read_dir(directory_path)
        .with_context(|| format!("Failed to read directory '{}'", directory_path.display()))?
    {
        let entry = entry_result?;
        entries.push(entry.path());
    }
    entries.sort();

    for child_path in entries {
        let Ok(meta) = fs::symlink_metadata(&child_path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_slx_sources_recursively(&child_path, collected_sources)?;
        } else if child_path
            .extension()
            .is_some_and(|extension| extension == "slx")
        {
            collected_sources.push(child_path);
        }
    }
    Ok(())
}

/// Searches upward from the target source path looking for an enclosing `manifest.yaml` (or `manifest.toml`).
pub(crate) fn find_parent_manifest(initial_path: &Path) -> Option<PathBuf> {
    let mut current_directory = if initial_path.is_dir() {
        initial_path.to_path_buf()
    } else {
        initial_path.parent()?.to_path_buf()
    };

    let home_dir = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);

    for _ in 0..12 {
        if let Some(manifest_candidate) =
            solix_common::project::find_manifest_path(&current_directory)
        {
            return Some(manifest_candidate);
        }
        if current_directory.join(".git").exists()
            || home_dir
                .as_deref()
                .is_some_and(|home| home == current_directory.as_path())
        {
            break;
        }
        if !current_directory.pop() {
            break;
        }
    }
    None
}

/// Executes the `compile` subcommand, routing to `compile source`, `compile package`, or direct compilation.
///
/// # Errors
/// Returns an error if file I/O fails or compilation encounters diagnostics.
pub fn execute_compile(args: CompileArgs) -> Result<()> {
    if let Some(subcommand) = args.subcommand {
        return match subcommand {
            CompileSubcommand::Source(source_args) => execute_compile_source(source_args),
            CompileSubcommand::Package(package_args) => execute_compile_package(package_args),
        };
    }

    let source_args = CompileSourceArgs {
        sources: args.sources,
        output: args.output,
        deps_source: args.deps_source,
        deps_package: args.deps_package,
        deps_binaries: args.deps_binaries,
        deps: args.deps,
        libs: args.libs,
        name: args.name,
        version: args.version,
        description: args.description,
        profile: args.profile,
        emit_api: args.emit_api,
        check: args.check,
        time: args.time,
        metrics: args.metrics,
        metrics_json: args.metrics_json,
        inline_threshold: args.inline_threshold,
        entry: args.entry,
        link: args.link,
        r#static: args.r#static,
        pkg_dir: args.pkg_dir,
        install: args.install,
        force: args.force,
        no_verify: args.no_verify,
        jit: args.jit,
        thread_mode: args.thread_mode,
        heap_size: args.heap_size,
        rate_limit: args.rate_limit,
        kind: args.kind,
        embed_ast: args.embed_ast,
        no_embed_ast: args.no_embed_ast,
        strip_dead_code: args.strip_dead_code,
        no_strip_dead_code: args.no_strip_dead_code,
        docs: args.docs,
        no_docs: args.no_docs,
        disasm: args.disasm,
        log_level: args.log_level,
        log_file: args.log_file,
        log_format: args.log_format,
        deny_warnings: args.deny_warnings,
        flags: args.flags,
    };

    execute_compile_source(source_args)
}

/// Executes `solix compile source <files...>`.
///
/// # Errors
/// Returns an error if reading sources, resolving dependencies, or compilation fails.
pub fn execute_compile_source(args: CompileSourceArgs) -> Result<()> {
    execute_compile_source_with_resolved(args, None, false)
}

pub(crate) fn execute_compile_source_with_resolved(
    args: CompileSourceArgs,
    explicit_resolved_profile: Option<&solix_common::project::ResolvedProfile>,
    for_project_build: bool,
) -> Result<()> {
    let start_total = Instant::now();

    // 1. Validate CLI flags upfront and resolve build profile
    let requested_profile = args
        .profile
        .parse::<solix_compilation::BuildProfile>()
        .map_err(|error_message| anyhow::anyhow!("{error_message}"))?;

    if !args.r#static {
        args.link
            .parse::<solix_compilation::LinkMode>()
            .map_err(|error_message| anyhow::anyhow!("{error_message}"))?;
    }

    if let Some(metrics_format) = args.metrics.as_deref()
        && !matches!(metrics_format, "text" | "json")
    {
        bail!("Invalid metrics format '{metrics_format}': expected 'text' or 'json'");
    }

    let explicit_cli_kind = args
        .kind
        .as_deref()
        .map(|kind_str| {
            solix_common::TargetKind::parse_str(kind_str).ok_or_else(|| {
                anyhow::anyhow!(
                    "Invalid target kind '{kind_str}': expected 'executable' or 'library'"
                )
            })
        })
        .transpose()?;

    // 2. Resolve user source files (expanding directories recursively and deduplicating)
    let mut resolved_sources = Vec::new();
    for source_path in &args.sources {
        if source_path.is_dir() {
            collect_slx_sources_recursively(source_path, &mut resolved_sources)?;
        } else {
            resolved_sources.push(source_path.clone());
        }
    }
    let resolved_sources = deduplicate_source_paths(resolved_sources);

    if resolved_sources.is_empty() {
        bail!("No Solix source files (*.slx) found to compile");
    }

    let mut read_sources = Vec::with_capacity(resolved_sources.len());
    for source_path in &resolved_sources {
        let code = fs::read_to_string(source_path)
            .with_context(|| format!("Failed to read source file '{}'", source_path.display()))?;
        read_sources.push((source_path.display().to_string(), code));
    }

    // 2b. Attempt to discover parent manifest if within a Solix project
    let parent_manifest = resolved_sources
        .first()
        .and_then(|source_path| find_parent_manifest(source_path))
        .and_then(|manifest_path| {
            solix_common::project::ProjectManifest::from_file(&manifest_path).ok()
        });

    // 3. Resolve package name, linking mode, and output destination
    let link_mode = args.resolved_link_mode();
    let fallback_stem = resolved_sources
        .first()
        .and_then(|path| path.file_stem())
        .and_then(|stem| stem.to_str())
        .unwrap_or("app");
    let package_name = args.name.unwrap_or_else(|| {
        if let Some(ref manifest) = parent_manifest
            && !manifest.configuration.name.is_empty()
        {
            manifest.configuration.name.clone()
        } else {
            solix_common::infer_root_package_from_sources(
                read_sources.iter().map(|(_, code)| code.as_str()),
                fallback_stem,
            )
        }
    });

    let output_path = args
        .output
        .unwrap_or_else(|| PathBuf::from(format!("{package_name}.slxb")));

    // 4. Initialize compilation options and attach package store solver
    let store_directory = resolve_package_store_dir(args.pkg_dir.as_deref());
    let solver = Arc::new(ClientModuleSolver::with_store_dir(store_directory));

    let package_version = if args.version == "0.1.0"
        && let Some(ref manifest) = parent_manifest
        && !manifest.configuration.version.is_empty()
    {
        &manifest.configuration.version
    } else {
        &args.version
    };

    let package_description = match args.description.as_deref() {
        Some(explicit_description) => explicit_description,
        None => parent_manifest
            .as_ref()
            .and_then(|manifest| manifest.configuration.description.as_deref())
            .unwrap_or(""),
    };

    let discovered_profile = if explicit_resolved_profile.is_none() {
        parent_manifest
            .as_ref()
            .and_then(|manifest| manifest.resolve_profile(&args.profile).ok())
    } else {
        None
    };
    let effective_resolved_profile = explicit_resolved_profile.or(discovered_profile.as_ref());
    let profile = effective_resolved_profile.map_or(requested_profile, derive_compiler_profile);

    let mut options = CompilationOptions::new()
        .with_profile(profile)
        .with_link_mode(link_mode)
        .with_package_metadata(&package_name, package_version, package_description)
        .with_solver(solver.clone())
        .with_verify_checksums(!args.no_verify);

    if let Some(resolved_prof) = effective_resolved_profile {
        options = options
            .with_inline_threshold(resolved_prof.inline_threshold)
            .with_debug_symbols(resolved_prof.debug_symbols)
            .with_bytecode_optimization(resolved_prof.bytecode_optimization)
            .with_jit_mode(resolved_prof.jit_mode)
            .with_thread_mode(resolved_prof.thread_mode)
            .with_heap_size(resolved_prof.heap_size)
            .with_rate_limit(resolved_prof.rate_limit);
    }

    let (resolved_log_level, resolved_log_output, resolved_log_format) =
        crate::logging::resolve_log_config(
            args.log_level.as_deref(),
            args.log_file.as_deref(),
            args.log_format.as_deref(),
            effective_resolved_profile.map(|resolved| resolved.log_level),
            effective_resolved_profile.map(|resolved| &resolved.log_output),
            effective_resolved_profile.map(|resolved| resolved.log_format),
        )?;
    crate::logging::install_global_logger(
        resolved_log_level,
        &resolved_log_output,
        resolved_log_format,
    )?;
    let effective_deny_warnings = args.deny_warnings
        || effective_resolved_profile.is_some_and(|resolved| resolved.deny_warnings);
    let mut cfg_flags = effective_resolved_profile
        .map(|resolved| resolved.flags.clone())
        .unwrap_or_default();
    for flag in &args.flags {
        cfg_flags.insert(flag.clone());
    }
    options = options
        .with_log_level(resolved_log_level)
        .with_log_output(resolved_log_output)
        .with_log_format(resolved_log_format)
        .with_deny_warnings(effective_deny_warnings)
        .with_cfg_flags(cfg_flags);

    let effective_target_kind_hint =
        explicit_cli_kind.or_else(|| effective_resolved_profile.map(|resolved| resolved.kind));

    let effective_entry = args.entry.or_else(|| {
        effective_resolved_profile
            .and_then(|resolved| resolved.entrypoint.clone())
            .or_else(|| {
                if effective_target_kind_hint == Some(solix_common::TargetKind::Library) {
                    None
                } else {
                    parent_manifest
                        .as_ref()
                        .and_then(|manifest| manifest.main_entrypoint())
                }
            })
    });

    if let Some(entry_sym) = effective_entry {
        options = options.with_entry_point(Some(entry_sym));
    }

    let declared_dynamic_libs = effective_resolved_profile
        .map(|resolved| resolved.dynamic_libraries.clone())
        .or_else(|| {
            parent_manifest
                .as_ref()
                .map(|manifest| manifest.dynamic_libraries.clone())
        })
        .unwrap_or_default();
    if !declared_dynamic_libs.is_empty() {
        options = options.with_dynamic_libraries(declared_dynamic_libs);
    }

    if explicit_resolved_profile.is_none() && args.inline_threshold != 8 {
        options = options.with_inline_threshold(args.inline_threshold);
    }

    let effective_target_kind = explicit_cli_kind
        .or_else(|| effective_resolved_profile.map(|resolved| resolved.kind))
        .unwrap_or(solix_common::TargetKind::Executable);

    let effective_embed_ast = if args.embed_ast {
        true
    } else if args.no_embed_ast {
        false
    } else if explicit_cli_kind.is_some() {
        effective_target_kind == solix_common::TargetKind::Library
    } else if let Some(resolved) = effective_resolved_profile {
        resolved.embed_ast
    } else {
        effective_target_kind == solix_common::TargetKind::Library
    };

    let effective_strip_dead_code = if args.strip_dead_code {
        true
    } else if args.no_strip_dead_code {
        false
    } else if explicit_cli_kind.is_some() {
        match effective_target_kind {
            solix_common::TargetKind::Library => false,
            solix_common::TargetKind::Executable => effective_resolved_profile.map_or_else(
                || matches!(profile, solix_compilation::BuildProfile::Release),
                |resolved| resolved.opt_level >= 2,
            ),
        }
    } else if let Some(resolved) = effective_resolved_profile {
        resolved.strip_dead_code
    } else {
        effective_target_kind == solix_common::TargetKind::Executable
            && matches!(profile, solix_compilation::BuildProfile::Release)
    };

    let effective_docs = if args.docs {
        true
    } else if args.no_docs {
        false
    } else if let Some(resolved) = effective_resolved_profile {
        resolved.docs
    } else {
        false
    };

    options = options
        .with_target_kind(effective_target_kind)
        .with_emit_export_metadata(effective_embed_ast)
        .with_strip_dead_code(effective_strip_dead_code)
        .with_docs(effective_docs);

    if let Some(jit_str) = args.jit.as_deref() {
        let parsed_jit = solix_common::JitMode::parse_str(jit_str).ok_or_else(|| {
            anyhow::anyhow!("Invalid JIT mode '{jit_str}': expected 'off', 'tiered', or 'eager'")
        })?;
        options = options.with_jit_mode(parsed_jit);
    }
    if let Some(thread_str) = args.thread_mode.as_deref() {
        let parsed_thread_mode =
            solix_common::ThreadMode::parse_str(thread_str).ok_or_else(|| {
                anyhow::anyhow!("Invalid thread mode '{thread_str}': expected 'os' or 'fiber'")
            })?;
        options = options.with_thread_mode(parsed_thread_mode);
    }
    if let Some(heap_size_str) = args.heap_size.as_deref() {
        let parsed_heap_size = solix_common::parse_byte_size(heap_size_str)
            .map_err(|reason| anyhow::anyhow!("Invalid heap size '{heap_size_str}': {reason}"))?;
        if parsed_heap_size == 0 {
            anyhow::bail!("Invalid heap size '{heap_size_str}': must be greater than 0 bytes");
        }
        options = options.with_heap_size(Some(parsed_heap_size));
    }
    if let Some(rate_limit) = args.rate_limit {
        if rate_limit == 0 {
            anyhow::bail!("Invalid rate limit '0': must be greater than 0 ops/sec");
        }
        options = options.with_rate_limit(Some(rate_limit));
    }

    let emit_disassembly =
        args.disasm || effective_resolved_profile.is_some_and(|resolved| resolved.emit_disassembly);

    // 5. Register user source files
    let mut registered_sources: std::collections::HashSet<PathBuf> =
        resolved_sources.iter().cloned().collect();
    for (source_path, code) in read_sources {
        options = options.with_source(source_path, code);
    }

    // 5b. Register explicit source dependencies passed via --deps-source
    let mut dependency_source_files = Vec::new();
    for dependency_source_path in &args.deps_source {
        if dependency_source_path.is_dir() {
            collect_slx_sources_recursively(dependency_source_path, &mut dependency_source_files)?;
        } else {
            dependency_source_files.push(dependency_source_path.clone());
        }
    }
    for path_entry in deduplicate_source_paths(dependency_source_files) {
        if !registered_sources.insert(path_entry.clone()) {
            continue;
        }
        let code = fs::read_to_string(&path_entry).with_context(|| {
            format!(
                "Failed to read dependency source file '{}'",
                path_entry.display()
            )
        })?;
        options = options.with_source(path_entry.display().to_string(), code);
    }

    // 6. Register explicit dependency specifications (--deps <name>@<version>) and parent manifest dependencies
    let mut explicit_dep_names = std::collections::HashSet::new();
    for dependency_specification in &args.deps {
        let requirement =
            DependencyRequirement::parse(dependency_specification).map_err(|parse_error| {
                anyhow::anyhow!(
                    "Invalid dependency requirement '{dependency_specification}': {parse_error}"
                )
            })?;
        explicit_dep_names.insert(requirement.name.clone());
        options = options.with_dependency_spec(requirement);
    }

    if explicit_resolved_profile.is_none()
        && let Some(ref manifest) = parent_manifest
    {
        let resolved_deps = manifest
            .resolved_dependencies_for_profile(&args.profile)
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        for resolved_dependency in resolved_deps {
            if explicit_dep_names.contains(&resolved_dependency.package_name) {
                continue;
            }
            let requirement = resolved_dependency
                .to_requirement()
                .map_err(|parse_error| {
                    anyhow::anyhow!(
                        "Invalid dependency requirement for '{}' in manifest: {parse_error}",
                        resolved_dependency.package_name
                    )
                })?;
            options = options.with_dependency_spec(requirement);
        }
    }

    // 7. Mount dependency library binaries or archives passed via --deps-package, --deps-binaries, or `-l, --lib`
    let mut temp_archive_directories: Vec<tempfile::TempDir> = Vec::new();

    // 7a. Mount package dependencies (--deps-package)
    for package_path in &args.deps_package {
        let temp_dir = tempfile::Builder::new()
            .prefix("solix_compile_pkg_")
            .tempdir()
            .map_err(|error| {
                anyhow::anyhow!(
                    "Failed to create temporary directory for package extraction: {error}"
                )
            })?;
        let loaded_archive = solix_common::project::SlxpPackage::extract_and_load_with_options(
            package_path,
            temp_dir.path(),
            !args.no_verify,
        )
        .map_err(|load_error| {
            anyhow::anyhow!(
                "Failed to extract dependency package '{}': {load_error}",
                package_path.display()
            )
        })?;
        for binary_program in loaded_archive.binaries {
            options = options.with_dependency_binary(binary_program);
        }
        for secondary_program in loaded_archive.secondary_binaries {
            options = options.with_dependency_binary(secondary_program);
        }
        temp_archive_directories.push(temp_dir);
    }

    // 7b. Mount standalone binary dependencies (--deps-binaries)
    for binary_path in &args.deps_binaries {
        let lib_bytes = fs::read(binary_path).with_context(|| {
            format!(
                "Failed to read dependency binary '{}'",
                binary_path.display()
            )
        })?;
        let lib_binary = BinaryProgram::from_bytes(&lib_bytes).with_context(|| {
            format!(
                "Failed to decode binary container from '{}'",
                binary_path.display()
            )
        })?;
        options = options.with_dependency_binary(lib_binary);
    }

    // 7c. Mount legacy `-l, --lib` files
    for lib_path in &args.libs {
        if lib_path.is_dir() {
            bail!(
                "Dependency library path '{}' is a directory; expected a .slxb, .slxp, or .slxarc file",
                lib_path.display()
            );
        }
        if let Some(extension) = lib_path.extension().and_then(|ext| ext.to_str())
            && !matches!(extension, "slxb" | "slxp" | "slxarc")
        {
            bail!(
                "Invalid library container '{}' for -l/--lib: expected .slxb, .slxp, or .slxarc",
                lib_path.display()
            );
        }
        if lib_path
            .extension()
            .is_some_and(|extension| extension == "slxp" || extension == "slxarc")
        {
            let temp_dir = tempfile::Builder::new()
                .prefix("solix_compile_")
                .tempdir()
                .map_err(|error| {
                    anyhow::anyhow!(
                        "Failed to create temporary directory for archive extraction: {error}"
                    )
                })?;
            let loaded_archive = solix_common::project::SlxpPackage::extract_and_load_with_options(
                lib_path,
                temp_dir.path(),
                !args.no_verify,
            )
            .map_err(|load_error| {
                anyhow::anyhow!(
                    "Failed to extract dependency archive '{}': {load_error}",
                    lib_path.display()
                )
            })?;
            for binary_program in loaded_archive.binaries {
                options = options.with_dependency_binary(binary_program);
            }
            for secondary_program in loaded_archive.secondary_binaries {
                options = options.with_dependency_binary(secondary_program);
            }
            temp_archive_directories.push(temp_dir);
        } else {
            let lib_bytes = fs::read(lib_path).with_context(|| {
                format!("Failed to read dependency library '{}'", lib_path.display())
            })?;
            let lib_binary = BinaryProgram::from_bytes(&lib_bytes).with_context(|| {
                format!(
                    "Failed to decode binary container from '{}'",
                    lib_path.display()
                )
            })?;
            options = options.with_dependency_binary(lib_binary);
        }
    }

    // Attach dual-mode PackageResolver (Manifest mode vs On-the-Fly mode)
    if parent_manifest.is_some() {
        let mut declared: std::collections::HashSet<String> = options
            .dependency_specs
            .iter()
            .map(|req| req.name.clone())
            .collect();
        for binary in &options.dependency_binaries {
            if !binary.package_name.is_empty() {
                declared.insert(binary.package_name.clone());
            }
        }
        options = options.with_package_resolver(Arc::new(ManifestPackageResolver::new(declared)));
    } else {
        let dep_specs = options.dependency_specs.clone();
        options = options
            .with_package_resolver(Arc::new(InstalledPackageResolver::new(solver, dep_specs)));
    }

    // 8. Build and execute pipeline
    let mut pipeline = if args.check {
        CompilationPipeline::check()
    } else {
        CompilationPipeline::for_profile(profile)
    };

    let mut context = CompilationContext::new(options);

    let compile_result = pipeline.execute(&mut context);

    if context
        .options
        .log_level
        .allows(solix_common::LogLevel::Warn)
        && !context.warnings.is_empty()
    {
        crate::diagnostics::render_warnings(
            &context.source_names,
            &context.sources,
            &context.warnings,
        );
    }

    if let Err(diagnostics) = compile_result {
        render_diagnostics(&context.source_names, &context.sources, &diagnostics);
        println!();
        crate::logging::flush_console_report();
        bail!("Compilation aborted due to previous error(s)");
    }

    if !for_project_build {
        crate::logging::flush_console_report();
    }

    let elapsed = start_total.elapsed();

    // 9. Output handling
    if args.check {
        let is_json_metrics = args.metrics_json || args.metrics.as_deref() == Some("json");
        let is_text_metrics = args.metrics.as_deref() == Some("text");

        if is_json_metrics {
            let telemetry = context.telemetry.unwrap_or_default();
            let report = CompileMetricsReport {
                package_name,
                status: "success".to_string(),
                total_time_us: telemetry.total_time_us,
                throughput_mb_s: telemetry.throughput_mb_s,
                source_bytes: telemetry.source_bytes,
                total_tokens: telemetry.total_tokens,
                total_instructions: telemetry.total_instructions,
                binary_size_bytes: telemetry.binary_size_bytes,
                phases: telemetry.phases,
            };
            let json_output = serde_json::to_string_pretty(&report)
                .context("Failed to serialize compiler metrics to JSON")?;
            println!("{json_output}");
        } else if is_text_metrics {
            let telemetry = context.telemetry.unwrap_or_default();
            println!("{}", crate::logging::stdout_section_header("Metrics"));
            println!("Package:      {package_name}");
            println!("Status:       check passed");
            println!(
                "Total Time:   {:.2} ms",
                telemetry.total_time_us as f64 / 1000.0
            );
            println!("Throughput:   {:.2} MB/s", telemetry.throughput_mb_s);
            println!(
                "Sources:      {} bytes, {} tokens",
                telemetry.source_bytes, telemetry.total_tokens
            );
            println!("Phases:");
            for phase in &telemetry.phases {
                println!("  - {:<32} : {} µs", phase.name, phase.duration_us);
            }
        } else if args.time {
            println!(
                "Check passed in {:.2}ms (0 errors)",
                elapsed.as_secs_f64() * 1000.0
            );
        } else {
            println!("Check passed (0 errors)");
        }
        return Ok(());
    }

    let artifacts = context
        .emission_artifacts
        .as_ref()
        .context("Missing emission artifacts")?;

    let binary_bytes = artifacts
        .program
        .try_to_bytes()
        .context("Failed to serialize compiled binary program")?;

    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create output directory '{}'", parent.display()))?;
    }

    fs::write(&output_path, &binary_bytes)
        .with_context(|| format!("Failed to write binary output '{}'", output_path.display()))?;

    if emit_disassembly {
        let disassembly_path = output_path.with_extension("slxasm");
        let disassembly_text =
            solix_compilation::phases::emitter::disassemble_program(&artifacts.program);
        fs::write(&disassembly_path, disassembly_text).with_context(|| {
            format!(
                "Failed to write disassembly output '{}'",
                disassembly_path.display()
            )
        })?;
    }

    // Optional API header export
    if let Some(api_out_path) = args.emit_api {
        let manifest_json = extract_api_manifest(&artifacts.program)
            .with_context(|| "Failed to serialize export manifest")?;
        let (_, api_source) =
            manifest_to_source(&manifest_json).map_err(|error| anyhow::anyhow!("{error:?}"))?;

        if let Some(parent) = api_out_path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        fs::write(&api_out_path, api_source).with_context(|| {
            format!(
                "Failed to write API header output '{}'",
                api_out_path.display()
            )
        })?;
        let is_json_metrics = args.metrics_json || args.metrics.as_deref() == Some("json");
        if !is_json_metrics {
            println!("Exported API header -> {}", api_out_path.display());
        }
    }

    let is_json_metrics = args.metrics_json || args.metrics.as_deref() == Some("json");
    let is_text_metrics = args.metrics.as_deref() == Some("text");

    if is_json_metrics {
        let telemetry = context.telemetry.unwrap_or_default();
        let report = CompileMetricsReport {
            package_name,
            status: "success".to_string(),
            total_time_us: telemetry.total_time_us,
            throughput_mb_s: telemetry.throughput_mb_s,
            source_bytes: telemetry.source_bytes,
            total_tokens: telemetry.total_tokens,
            total_instructions: telemetry.total_instructions,
            binary_size_bytes: telemetry.binary_size_bytes,
            phases: telemetry.phases,
        };
        let json_output = serde_json::to_string_pretty(&report)
            .context("Failed to serialize compiler metrics to JSON")?;
        println!("{json_output}");
    } else if is_text_metrics {
        let telemetry = context.telemetry.unwrap_or_default();
        println!("{}", crate::logging::stdout_section_header("Metrics"));
        println!("Package:      {package_name}");
        println!("Status:       success");
        println!(
            "Total Time:   {:.2} ms",
            telemetry.total_time_us as f64 / 1000.0
        );
        println!("Throughput:   {:.2} MB/s", telemetry.throughput_mb_s);
        println!(
            "Sources:      {} bytes, {} tokens, {} instructions",
            telemetry.source_bytes, telemetry.total_tokens, telemetry.total_instructions
        );
        println!("Binary Size:  {} bytes", telemetry.binary_size_bytes);
        println!("Phases:");
        for phase in &telemetry.phases {
            println!("  - {:<32} : {} µs", phase.name, phase.duration_us);
        }
    } else if args.time {
        println!(
            "Compiled '{}' -> {} in {:.2}ms",
            package_name,
            output_path.display(),
            elapsed.as_secs_f64() * 1000.0
        );
    } else if !for_project_build {
        if resolved_log_level == solix_common::LogLevel::Off
            || resolved_log_level == solix_common::LogLevel::Error
            || resolved_log_level == solix_common::LogLevel::Warn
        {
            println!("compiled  {} → {}", package_name, output_path.display());
        } else {
            println!("  out       {}", output_path.display());
        }
    }

    if args.install {
        let install_profile = profile.to_string();
        crate::commands::pkg::install_package_artifact(
            &output_path,
            None,
            args.force,
            Some(&install_profile),
            args.pkg_dir.as_deref(),
        )?;
    }

    Ok(())
}

/// Executes `solix compile package [path]`.
///
/// # Errors
/// Returns an error if project manifest is missing or compilation fails.
pub fn execute_compile_package(args: CompilePackageArgs) -> Result<()> {
    let project_root = solix_common::canonicalize_host_path(&args.path)
        .with_context(|| format!("Failed to resolve package path '{}'", args.path.display()))?;

    let manifest_path = find_parent_manifest(&project_root).ok_or_else(|| {
        anyhow::anyhow!(
            "Cannot compile package at '{}': manifest.yaml not found",
            project_root.display()
        )
    })?;

    let manifest =
        ProjectManifest::from_file(&manifest_path).map_err(|error| anyhow::anyhow!("{error}"))?;

    let output_path = match args.output {
        Some(explicit_out) => explicit_out,
        None => project_root.join("binaries.slxb"),
    };

    let (resolved_log_level, resolved_log_output, resolved_log_format) =
        crate::logging::resolve_log_config(
            args.log_level.as_deref(),
            args.log_file.as_deref(),
            args.log_format.as_deref(),
            None,
            None,
            None,
        )?;
    crate::logging::install_global_logger(
        resolved_log_level,
        &resolved_log_output,
        resolved_log_format,
    )?;

    execute_compile_package_to_output_with_overrides(
        &project_root,
        &manifest,
        &args.profile,
        &output_path,
        args.pkg_dir.as_deref(),
        args.check,
        args.no_verify,
        args.time,
        args.metrics.as_deref(),
        false,
        args.jit.as_deref(),
        args.kind.as_deref(),
        args.embed_ast,
        args.no_embed_ast,
        args.strip_dead_code,
        args.no_strip_dead_code,
        args.disasm,
    )?;

    if !args.check {
        println!(
            "Compiled package '{}' to {}",
            manifest.configuration.name,
            output_path.display()
        );
    }

    Ok(())
}

/// Formats manifest profile dependencies into typed `--deps` specification strings,
/// preserving build profile (`#<profile>`) and public visibility (`:public`).
pub(crate) fn format_manifest_dependency_specs(
    dependencies: &std::collections::BTreeMap<String, solix_common::project::DependencySpec>,
) -> Vec<String> {
    dependencies
        .iter()
        .map(|(dep_name, dep_spec)| {
            let base = if dep_spec.profile.is_empty() {
                format!("{dep_name}@{}", dep_spec.version)
            } else {
                format!("{dep_name}@{}#{}", dep_spec.version, dep_spec.profile)
            };
            if dep_spec.visibility.is_public() {
                format!("{base}:public")
            } else {
                base
            }
        })
        .collect()
}

/// Compiles a package's sources directly into a destination binary container (`binaries.slxb`).
///
/// # Errors
/// Returns an error if source files are missing or compilation fails.
pub fn execute_compile_package_to_output(
    project_root: &Path,
    manifest_data: &ProjectManifest,
    profile_name: &str,
    output_slxb: &Path,
    pkg_dir_override: Option<&Path>,
    check_only: bool,
) -> Result<()> {
    execute_compile_package_to_output_with_overrides(
        project_root,
        manifest_data,
        profile_name,
        output_slxb,
        pkg_dir_override,
        check_only,
        false,
        false,
        None,
        false,
        None,
        None,
        false,
        false,
        false,
        false,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
fn execute_compile_package_to_output_with_overrides(
    project_root: &Path,
    manifest_data: &ProjectManifest,
    profile_name: &str,
    output_slxb: &Path,
    pkg_dir_override: Option<&Path>,
    check_only: bool,
    no_verify_flag: bool,
    time_flag: bool,
    metrics_format: Option<&str>,
    metrics_json_flag: bool,
    jit_override: Option<&str>,
    kind_override: Option<&str>,
    embed_ast_flag: bool,
    no_embed_ast_flag: bool,
    strip_dead_code_flag: bool,
    no_strip_dead_code_flag: bool,
    disasm_override: bool,
) -> Result<()> {
    let mut resolved_profile = manifest_data
        .resolve_profile(profile_name)
        .map_err(|error| anyhow::anyhow!("{error}"))?;

    if let Some(kind_str) = kind_override {
        let parsed_kind = solix_common::TargetKind::parse_str(kind_str).ok_or_else(|| {
            anyhow::anyhow!("Invalid target kind '{kind_str}': expected 'executable' or 'library'")
        })?;
        resolved_profile.apply_target_kind_defaults(parsed_kind);
    }
    if embed_ast_flag {
        resolved_profile.embed_ast = true;
    } else if no_embed_ast_flag {
        resolved_profile.embed_ast = false;
    }
    if strip_dead_code_flag {
        resolved_profile.strip_dead_code = true;
    } else if no_strip_dead_code_flag {
        resolved_profile.strip_dead_code = false;
    }

    let mut source_roots = Vec::new();
    for rel_src in &resolved_profile.sources {
        let candidate = if Path::new(rel_src).is_absolute() {
            PathBuf::from(rel_src)
        } else {
            project_root.join(rel_src)
        };
        if candidate.exists() {
            source_roots.push(candidate);
        }
    }
    if source_roots.is_empty() {
        bail!(
            "No Solix source directories exist for profile '{}' (configured: {})",
            resolved_profile.name,
            resolved_profile.sources.join(", ")
        );
    }

    let mut discovered_files = Vec::new();
    for source_root in &source_roots {
        if source_root.is_dir() {
            collect_slx_sources_recursively(source_root, &mut discovered_files)?;
        } else if source_root.is_file() {
            discovered_files.push(source_root.clone());
        }
    }
    let discovered_files = deduplicate_source_paths(discovered_files);
    if discovered_files.is_empty() {
        bail!(
            "No Solix source files (*.slx) found in profile '{}' sources",
            resolved_profile.name
        );
    }

    let dep_specs = format_manifest_dependency_specs(&resolved_profile.dependencies);

    let compiler_profile = derive_compiler_profile(&resolved_profile).to_string();

    execute_compile_source_with_resolved(
        CompileSourceArgs {
            sources: discovered_files,
            output: Some(output_slxb.to_path_buf()),
            deps_source: Vec::new(),
            deps_package: Vec::new(),
            deps_binaries: Vec::new(),
            deps: dep_specs,
            libs: Vec::new(),
            name: Some(manifest_data.configuration.name.clone()),
            version: manifest_data.configuration.version.clone(),
            description: manifest_data.configuration.description.clone(),
            profile: compiler_profile,
            emit_api: None,
            check: check_only,
            time: time_flag,
            metrics: metrics_format.map(ToOwned::to_owned),
            metrics_json: metrics_json_flag,
            inline_threshold: resolved_profile.inline_threshold,
            entry: resolved_profile.entrypoint.clone(),
            link: if resolved_profile.is_static {
                "static".to_string()
            } else {
                "dynamic".to_string()
            },
            r#static: resolved_profile.is_static,
            pkg_dir: pkg_dir_override.map(Path::to_path_buf),
            install: false,
            force: false,
            no_verify: no_verify_flag || !resolved_profile.verify_checksum,
            jit: jit_override.map(ToOwned::to_owned),
            kind: kind_override.map(ToOwned::to_owned),
            embed_ast: embed_ast_flag,
            no_embed_ast: no_embed_ast_flag,
            strip_dead_code: strip_dead_code_flag,
            no_strip_dead_code: no_strip_dead_code_flag,
            docs: false,
            no_docs: false,
            thread_mode: None,
            heap_size: None,
            rate_limit: None,
            disasm: disasm_override,
            log_level: None,
            log_file: None,
            log_format: None,
            deny_warnings: resolved_profile.deny_warnings,
            flags: resolved_profile.flags.iter().cloned().collect(),
        },
        Some(&resolved_profile),
        false,
    )
}

#[cfg(test)]
mod tests {
    use super::{
        deduplicate_source_paths, derive_compiler_profile, execute_compile_source,
        find_parent_manifest,
    };
    use crate::cli::CompileSourceArgs;
    use solix_common::bytecode::BinaryProgram;
    use solix_common::project::ResolvedProfile;
    use solix_compilation::BuildProfile;
    use std::fs;
    use std::path::PathBuf;

    fn make_compile_source_args(sources: Vec<PathBuf>, output: PathBuf) -> CompileSourceArgs {
        CompileSourceArgs {
            sources,
            output: Some(output),
            deps_source: Vec::new(),
            deps_package: Vec::new(),
            deps_binaries: Vec::new(),
            deps: Vec::new(),
            libs: Vec::new(),
            name: Some("test_pkg".to_string()),
            version: "0.1.0".to_string(),
            description: None,
            profile: "release".to_string(),
            emit_api: None,
            check: false,
            time: false,
            metrics: None,
            metrics_json: false,
            inline_threshold: 8,
            entry: None,
            link: "dynamic".to_string(),
            r#static: false,
            pkg_dir: None,
            install: false,
            force: false,
            no_verify: true,
            jit: None,
            kind: None,
            embed_ast: false,
            no_embed_ast: false,
            strip_dead_code: false,
            no_strip_dead_code: false,
            docs: false,
            no_docs: false,
            thread_mode: None,
            heap_size: None,
            rate_limit: None,
            disasm: false,
            log_level: None,
            log_file: None,
            log_format: None,
            deny_warnings: false,
            flags: Vec::new(),
        }
    }

    #[test]
    fn test_find_parent_manifest_stops_at_git_boundary() {
        let temp_dir = tempfile::tempdir().expect("tempdir");
        let outer_manifest = temp_dir.path().join("manifest.yaml");
        fs::write(
            &outer_manifest,
            "configuration:\n  name: outer\n  version: \"0.1.0\"\n",
        )
        .expect("write outer manifest");

        let repo_root = temp_dir.path().join("repo");
        let nested_src = repo_root.join("examples").join("standalone");
        fs::create_dir_all(repo_root.join(".git")).expect("create .git");
        fs::create_dir_all(&nested_src).expect("create nested dir");

        let standalone_file = nested_src.join("main.slx");
        fs::write(&standalone_file, "int32 main() { return 0; }").expect("write source");

        assert!(
            find_parent_manifest(&standalone_file).is_none(),
            "Traversal must stop at .git boundary instead of walking past the repository root"
        );
    }

    #[test]
    fn test_deduplicate_source_paths_canonicalizes_duplicates() {
        let temp_dir = tempfile::tempdir().expect("tempdir");
        let src_dir = temp_dir.path().join("src");
        fs::create_dir_all(&src_dir).expect("create src dir");
        let main_file = src_dir.join("main.slx");
        let helper_file = src_dir.join("helper.slx");
        fs::write(&main_file, "int32 main() { return 0; }").expect("write main");
        fs::write(&helper_file, "int32 helper() { return 1; }").expect("write helper");

        let dot_relative_main = src_dir.join(".").join("main.slx");
        let parent_relative_main = src_dir.join("..").join("src").join("main.slx");

        let deduplicated = deduplicate_source_paths(vec![
            main_file.clone(),
            dot_relative_main,
            helper_file.clone(),
            parent_relative_main,
        ]);

        assert_eq!(deduplicated.len(), 2);
        let canonical_main =
            solix_common::canonicalize_host_path(&main_file).expect("canonical main");
        let canonical_helper =
            solix_common::canonicalize_host_path(&helper_file).expect("canonical helper");
        assert_eq!(deduplicated[0], canonical_main);
        assert_eq!(deduplicated[1], canonical_helper);
    }

    #[test]
    fn test_derive_compiler_profile_respects_debug_symbols_and_opt_level() {
        let mut release_profile = ResolvedProfile::default_release_baseline();
        assert_eq!(
            derive_compiler_profile(&release_profile),
            BuildProfile::Release
        );

        release_profile.debug_symbols = true;
        assert_eq!(
            derive_compiler_profile(&release_profile),
            BuildProfile::Debug,
            "Profile with debug_symbols: true must stamp debug, not release"
        );

        let mut low_opt_profile = ResolvedProfile::default_release_baseline();
        low_opt_profile.opt_level = 1;
        assert_eq!(
            derive_compiler_profile(&low_opt_profile),
            BuildProfile::Debug,
            "Profile with opt_level < 2 must stamp debug, not release"
        );

        let test_profile = ResolvedProfile::default_test_baseline();
        assert_eq!(derive_compiler_profile(&test_profile), BuildProfile::Test);
    }

    #[test]
    fn test_compile_source_stamps_debug_profile_when_manifest_has_debug_symbols() {
        let temp_dir = tempfile::tempdir().expect("tempdir");
        let project_dir = temp_dir.path().join("proj");
        let src_dir = project_dir.join("src");
        fs::create_dir_all(&src_dir).expect("create src dir");
        fs::create_dir_all(project_dir.join(".git")).expect("create .git");

        fs::write(
            project_dir.join("manifest.yaml"),
            "configuration:\n  name: solix\n  version: \"0.1.0\"\nprofiles:\n  release:\n    optimization_level: 2\n    debug_symbols: true\n",
        )
        .expect("write manifest");

        let main_file = src_dir.join("main.slx");
        fs::write(
            &main_file,
            "package solix.stamp_test;\nint32 main() { return 0; }",
        )
        .expect("write main");
        let output_file = temp_dir.path().join("out.slxb");

        let mut args =
            make_compile_source_args(vec![main_file.clone(), main_file], output_file.clone());
        args.name = None;
        args.entry = Some("main".to_string());
        args.pkg_dir = Some(temp_dir.path().join("pkg_store"));
        execute_compile_source(args).expect("compile should succeed with deduplicated source");

        let bytes = fs::read(&output_file).expect("read compiled binary");
        let program = BinaryProgram::from_bytes(&bytes).expect("decode compiled binary");
        assert_eq!(
            program.build_profile, "debug",
            "Compiled binary must stamp 'debug' when release profile has debug_symbols: true"
        );
    }

    #[test]
    fn test_compile_source_validates_invalid_flags() {
        let temp_dir = tempfile::tempdir().expect("tempdir");
        let main_file = temp_dir.path().join("main.slx");
        fs::write(&main_file, "int32 main() { return 0; }").expect("write main");
        let output_file = temp_dir.path().join("out.slxb");

        let mut bad_profile_args =
            make_compile_source_args(vec![main_file.clone()], output_file.clone());
        bad_profile_args.profile = "nonexistent".to_string();
        assert!(execute_compile_source(bad_profile_args).is_err());

        let mut bad_kind_args =
            make_compile_source_args(vec![main_file.clone()], output_file.clone());
        bad_kind_args.kind = Some("invalid_kind".to_string());
        assert!(execute_compile_source(bad_kind_args).is_err());

        let mut bad_metrics_args =
            make_compile_source_args(vec![main_file.clone()], output_file.clone());
        bad_metrics_args.metrics = Some("xml".to_string());
        assert!(execute_compile_source(bad_metrics_args).is_err());

        let mut bad_link_args =
            make_compile_source_args(vec![main_file.clone()], output_file.clone());
        bad_link_args.link = "invalid_link".to_string();
        assert!(execute_compile_source(bad_link_args).is_err());

        let mut bad_lib_args = make_compile_source_args(vec![main_file], output_file);
        bad_lib_args.libs = vec![temp_dir.path().join("not_a_lib.txt")];
        assert!(execute_compile_source(bad_lib_args).is_err());
    }
}
