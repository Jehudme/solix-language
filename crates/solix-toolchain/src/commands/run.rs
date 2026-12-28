//! The `solix run` command driver.

#![forbid(unsafe_code)]

use crate::cli::{BuildArgs, RunArgs, RunPackageArgs, RunSourceArgs, RunSubcommand};
use crate::diagnostics::render_diagnostics;
use crate::registry::{PackageRecord, PackageRegistry, parse_package_spec};
use crate::solver::{
    ClientModuleSolver, InstalledPackageResolver, ManifestPackageResolver,
    resolve_package_store_dir,
};
use crate::telemetry::{
    ExecutionTelemetry, MemoryTelemetry, RunMetricsReport, TimingsTelemetry,
    capture_process_telemetry,
};
use anyhow::{Context, Result, bail};
use solix_common::bytecode::BinaryProgram;
use solix_common::project::SlxarcArchive;
use solix_common::solver::PackageVersion;
use solix_compilation::CompilationContext::{CompilationContext, CompilationOptions};
use solix_compilation::pipeline::CompilationPipeline;
use solix_runtime::{RuntimeContext, RuntimeOptions, VirtualMachine};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

/// Parses a human-readable memory size string (e.g., `"64MB"`, `"16KB"`, `"1048576"`) into bytes.
fn parse_byte_size(size_str: &str) -> Result<usize> {
    let bytes = solix_common::parse_byte_size(size_str)
        .map_err(|reason| anyhow::anyhow!("Invalid heap size '{size_str}': {reason}"))?;
    if bytes == 0 {
        anyhow::bail!("Invalid heap size '{size_str}': must be greater than 0 bytes");
    }
    usize::try_from(bytes).map_err(|_| anyhow::anyhow!("Byte size '{size_str}' overflows usize"))
}

/// Executes `solix run package <path>`.
///
/// # Errors
/// Returns an error if building or executing the package fails.
pub fn execute_run_package(args: RunPackageArgs) -> Result<i32> {
    let resolved_target =
        solix_common::canonicalize_host_path(&args.target).with_context(|| {
            format!(
                "Failed to resolve target package at '{}'",
                args.target.display()
            )
        })?;

    let effective_profile = args
        .resolved_profile()
        .unwrap_or_else(|| "release".to_string());

    let (package_binary, entry_override) = if resolved_target.is_dir() {
        let manifest_path = solix_common::project::find_manifest_path(&resolved_target)
            .ok_or_else(|| {
                anyhow::anyhow!("No manifest.yaml found in '{}'", resolved_target.display())
            })?;
        let manifest = solix_common::project::ProjectManifest::from_file(&manifest_path)
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        let package_name = manifest.configuration.name.clone();

        let slxp_candidate = resolved_target
            .join("build")
            .join(&effective_profile)
            .join(format!("{package_name}.slxp"));
        let slxarc_candidate = resolved_target
            .join("build")
            .join(&effective_profile)
            .join(format!("{package_name}.slxarc"));

        let existing_artifact = if slxp_candidate.exists() {
            Some(&slxp_candidate)
        } else if slxarc_candidate.exists() {
            Some(&slxarc_candidate)
        } else {
            None
        };
        let needs_rebuild = match existing_artifact {
            Some(artifact) => is_package_artifact_stale(
                &resolved_target,
                &manifest_path,
                &manifest,
                &effective_profile,
                artifact,
            ),
            None => true,
        };

        let artifact_to_run = if !needs_rebuild {
            if slxp_candidate.exists() {
                slxp_candidate
            } else {
                slxarc_candidate
            }
        } else {
            crate::commands::execute_build(BuildArgs {
                path: resolved_target.clone(),
                platform: None,
                profile: Some(effective_profile.clone()),
                debug: false,
                release: false,
                test: false,
                pkg_dir: args.pkg_dir.clone(),
                install: false,
                force: true,
                check_env: false,
                target: None,
                jit: args.jit.clone(),
                thread_mode: args.thread_mode.clone(),
                heap_size: args.heap_size.clone(),
                rate_limit: args.rate_limit,
                kind: None,
                embed_ast: false,
                no_embed_ast: false,
                strip_dead_code: false,
                no_strip_dead_code: false,
                docs: false,
                no_docs: false,
                disasm: false,
                log_level: None,
                log_file: None,
                log_format: None,
                deny_warnings: false,
                flags: Vec::new(),
            })?;
            if slxp_candidate.exists() {
                slxp_candidate
            } else if slxarc_candidate.exists() {
                slxarc_candidate
            } else {
                resolved_target
                    .join("build")
                    .join(&effective_profile)
                    .join(format!("{package_name}.slxp"))
            }
        };
        let entry_point = args.entry.or_else(|| {
            manifest
                .profiles
                .get(&effective_profile)
                .and_then(|profile_cfg| profile_cfg.entrypoint.clone())
        });
        (artifact_to_run, entry_point)
    } else {
        (resolved_target, args.entry)
    };

    execute_run(RunArgs {
        subcommand: None,
        binaries: vec![package_binary],
        libs: Vec::new(),
        deps: Vec::new(),
        entry: entry_override,
        profile: Some(effective_profile),
        debug: args.debug,
        release: args.release,
        test: args.test,
        inline_threshold: 8,
        heap_size: args.heap_size,
        instruction_budget: args.instruction_budget,
        controllable: args.controllable,
        rate_limit: args.rate_limit,
        max_stack: args.max_stack,
        cycle_collector: args.cycle_collector,
        cycle_threshold: args.cycle_threshold,
        cycle_budget_us: args.cycle_budget_us,
        verbose: args.verbose,
        safe: args.safe,
        jit: args.jit,
        jit_strict: args.jit_strict,
        jit_report: args.jit_report,
        thread_mode: args.thread_mode,
        entry_thread_mode: args.entry_thread_mode,
        metrics: args.metrics,
        metrics_json: args.metrics_json,
        args: args.args,
        pkg_dir: args.pkg_dir,
        no_verify: args.no_verify,
        thread_stop_timeout_ms: args.thread_stop_timeout_ms,
        thread_stop_budget: args.thread_stop_budget,
        no_signal_handlers: args.no_signal_handlers,
        log_level: None,
        log_file: None,
        log_format: None,
        deny_warnings: false,
        flags: Vec::new(),
    })
}

/// Executes `solix run source <file.slx>`.
///
/// # Errors
/// Returns an error if compiling or executing the source file fails.
pub fn execute_run_source(args: RunSourceArgs) -> Result<i32> {
    execute_run(RunArgs {
        subcommand: None,
        binaries: args.sources,
        libs: args.libs,
        deps: args.deps,
        entry: args.entry,
        profile: args.profile,
        debug: args.debug,
        release: args.release,
        test: args.test,
        inline_threshold: args.inline_threshold,
        heap_size: args.heap_size,
        instruction_budget: args.instruction_budget,
        controllable: args.controllable,
        rate_limit: args.rate_limit,
        max_stack: args.max_stack,
        cycle_collector: args.cycle_collector,
        cycle_threshold: args.cycle_threshold,
        cycle_budget_us: args.cycle_budget_us,
        verbose: args.verbose,
        safe: args.safe,
        jit: args.jit,
        jit_strict: args.jit_strict,
        jit_report: args.jit_report,
        thread_mode: args.thread_mode,
        entry_thread_mode: args.entry_thread_mode,
        metrics: args.metrics,
        metrics_json: args.metrics_json,
        args: args.args,
        pkg_dir: args.pkg_dir,
        no_verify: args.no_verify,
        thread_stop_timeout_ms: args.thread_stop_timeout_ms,
        thread_stop_budget: args.thread_stop_budget,
        no_signal_handlers: args.no_signal_handlers,
        log_level: None,
        log_file: None,
        log_format: None,
        deny_warnings: false,
        flags: Vec::new(),
    })
}

/// Executes the `run` subcommand.
///
/// If any `.slx` source files are passed, they are automatically compiled on-the-fly
/// into an in-memory binary container, merged with any external libraries or binaries,
/// and executed directly in the virtual machine.
///
/// # Errors
/// Returns an error if source compilation, binary loading, VM initialization, or execution fails.
pub fn execute_run(args: RunArgs) -> Result<i32> {
    if let Some(subcmd) = args.subcommand {
        return match subcmd {
            RunSubcommand::Package(package_args) => execute_run_package(package_args),
            RunSubcommand::Source(source_args) => execute_run_source(source_args),
        };
    }

    let total_start = std::time::Instant::now();
    let binary_load_timer = std::time::Instant::now();
    let effective_profile_arg = args.resolved_profile();

    if args.binaries.len() == 1 && args.binaries[0].is_dir() {
        return execute_run_package(RunPackageArgs {
            target: args.binaries[0].clone(),
            entry: args.entry,
            profile: args.profile,
            debug: args.debug,
            release: args.release,
            test: args.test,
            args: args.args,
            heap_size: args.heap_size,
            instruction_budget: args.instruction_budget,
            controllable: args.controllable,
            rate_limit: args.rate_limit,
            max_stack: args.max_stack,
            cycle_collector: args.cycle_collector,
            cycle_threshold: args.cycle_threshold,
            cycle_budget_us: args.cycle_budget_us,
            pkg_dir: args.pkg_dir,
            safe: args.safe,
            jit: args.jit,
            jit_strict: args.jit_strict,
            jit_report: args.jit_report,
            thread_mode: args.thread_mode,
            entry_thread_mode: args.entry_thread_mode,
            verbose: args.verbose,
            metrics: args.metrics,
            metrics_json: args.metrics_json,
            no_verify: args.no_verify,
            thread_stop_timeout_ms: args.thread_stop_timeout_ms,
            thread_stop_budget: args.thread_stop_budget,
            no_signal_handlers: args.no_signal_handlers,
        });
    }

    if args.binaries.is_empty() {
        let current_dir = std::env::current_dir()?;
        let has_manifest = ["manifest.yaml", "manifest.yml", "manifest.toml"]
            .iter()
            .any(|name| current_dir.join(name).exists());
        if has_manifest {
            return execute_run_package(RunPackageArgs {
                target: PathBuf::from("."),
                entry: args.entry,
                profile: args.profile,
                debug: args.debug,
                release: args.release,
                test: args.test,
                args: args.args,
                heap_size: args.heap_size,
                instruction_budget: args.instruction_budget,
                controllable: args.controllable,
                rate_limit: args.rate_limit,
                max_stack: args.max_stack,
                cycle_collector: args.cycle_collector,
                cycle_threshold: args.cycle_threshold,
                cycle_budget_us: args.cycle_budget_us,
                pkg_dir: args.pkg_dir,
                safe: args.safe,
                jit: args.jit,
                jit_strict: args.jit_strict,
                jit_report: args.jit_report,
                thread_mode: args.thread_mode,
                entry_thread_mode: args.entry_thread_mode,
                verbose: args.verbose,
                metrics: args.metrics,
                metrics_json: args.metrics_json,
                no_verify: args.no_verify,
                thread_stop_timeout_ms: args.thread_stop_timeout_ms,
                thread_stop_budget: args.thread_stop_budget,
                no_signal_handlers: args.no_signal_handlers,
            });
        }
        bail!("No binary container or source files provided to execute");
    }

    let heap_size_override = args.heap_size.as_deref().map(parse_byte_size).transpose()?;

    let store_directory = resolve_package_store_dir(args.pkg_dir.as_deref());
    let solver = Arc::new(ClientModuleSolver::with_store_dir(store_directory.clone()));

    let cycle_collector_enabled = !matches!(
        args.cycle_collector.to_lowercase().as_str(),
        "off" | "false" | "0"
    );
    if args.cycle_threshold == 0 {
        bail!(
            "[E0341] Invalid cycle collector configuration parameter: cycle threshold must be greater than zero."
        );
    }

    let is_json_metrics = args.metrics_json || args.metrics.as_deref() == Some("json");
    let is_text_metrics = args.metrics.as_deref() == Some("text");

    let jit_override = args
        .jit
        .as_deref()
        .map(|jit_str| {
            solix_common::JitMode::parse_str(jit_str).ok_or_else(|| {
                anyhow::anyhow!(
                    "Invalid JIT mode '{jit_str}': expected 'off', 'tiered', or 'eager'"
                )
            })
        })
        .transpose()?;

    let mut runtime_options = RuntimeOptions::new()
        .with_max_call_stack_depth(args.max_stack)
        .with_cycle_collector(cycle_collector_enabled)
        .with_cycle_threshold(args.cycle_threshold)
        .with_args(args.args)
        .with_safe_mode(args.safe)
        .with_jit_override(jit_override)
        .with_jit_strict(args.jit_strict)
        .with_metrics_tracking(is_json_metrics || is_text_metrics)
        .with_thread_stop_timeout_ms(args.thread_stop_timeout_ms)
        .with_thread_stop_budget(args.thread_stop_budget)
        .with_solver(solver.clone())
        .with_verify_checksums(!args.no_verify);

    if let Some(budget_us) = args.cycle_budget_us {
        runtime_options = runtime_options.with_cycle_budget_us(budget_us);
    }

    if let Some(explicit_heap) = heap_size_override {
        runtime_options = runtime_options.with_heap_size(explicit_heap);
    }
    if let Some(budget) = args.instruction_budget {
        if budget == 0 {
            anyhow::bail!("Invalid instruction budget '0': must be greater than 0");
        }
        runtime_options = runtime_options.with_instruction_budget(budget);
    }
    if args.controllable {
        runtime_options = runtime_options.with_controllable(true);
    }
    if let Some(rate_limit) = args.rate_limit {
        if rate_limit == 0 {
            anyhow::bail!("Invalid rate limit '0': must be greater than 0 ops/sec");
        }
        runtime_options = runtime_options.with_rate_limit(rate_limit);
    }
    if let Some(ref guest_mode_str) = args.thread_mode {
        let parsed_guest =
            solix_common::ThreadMode::parse_str(guest_mode_str).ok_or_else(|| {
                anyhow::anyhow!("Invalid thread mode '{guest_mode_str}': expected 'os' or 'fiber'")
            })?;
        runtime_options = runtime_options.with_guest_thread_mode(parsed_guest);
    }

    if let Some(ref entry_mode_str) = args.entry_thread_mode {
        let parsed_entry =
            solix_common::ThreadMode::parse_str(entry_mode_str).ok_or_else(|| {
                anyhow::anyhow!(
                    "Invalid entry thread mode '{entry_mode_str}': expected 'os' or 'fiber'"
                )
            })?;
        runtime_options = runtime_options.with_entry_thread_mode(parsed_entry);
    }

    if args.no_verify {
        eprintln!(
            "warning: checksum verification bypassed (--no-verify); running without cryptographic validation"
        );
    }

    // Set optional entry point override
    if let Some(entry) = &args.entry {
        runtime_options = runtime_options.with_entry_point(entry);
    }

    let mut temp_cache_dirs: Vec<tempfile::TempDir> = Vec::new();
    let mut loaded_binary_programs = Vec::new();

    // Mount extra libraries passed via -l, --lib
    for lib_path in &args.libs {
        let extension = lib_path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("");
        if extension.eq_ignore_ascii_case("so")
            || extension.eq_ignore_ascii_case("dll")
            || extension.eq_ignore_ascii_case("dylib")
        {
            runtime_options = runtime_options.with_native_library(lib_path);
        } else if extension.eq_ignore_ascii_case("slxp")
            || extension.eq_ignore_ascii_case("slxarc")
            || extension.eq_ignore_ascii_case("slxpac")
        {
            let cache_root = allocate_temp_cache_dir(&mut temp_cache_dirs)?;
            let loaded_archive =
                SlxarcArchive::extract_and_load_with_options(lib_path, cache_root, !args.no_verify)
                    .with_context(|| {
                        format!(
                            "Failed to extract dependency archive '{}'",
                            lib_path.display()
                        )
                    })?;
            for native_lib in loaded_archive.native_libraries {
                runtime_options = runtime_options.with_native_library(native_lib);
            }
            loaded_binary_programs.extend(loaded_archive.binaries);
            loaded_binary_programs.extend(loaded_archive.secondary_binaries);
        } else if extension.eq_ignore_ascii_case("slxb") {
            let bytes = fs::read(lib_path).with_context(|| {
                format!("Failed to read dependency binary '{}'", lib_path.display())
            })?;
            let program = BinaryProgram::from_bytes(&bytes).with_context(|| {
                format!(
                    "Failed to deserialize dependency binary from '{}'",
                    lib_path.display()
                )
            })?;
            loaded_binary_programs.push(program);
        }
    }

    let mut target_binaries = args.binaries.clone();
    let mut resolved_spec_profile: Option<String> = None;

    if target_binaries.len() == 1 {
        let single_target = &target_binaries[0];
        let spec_string = single_target.to_string_lossy().to_string();
        let looks_like_package_spec = !single_target.exists()
            && (spec_string.contains(':')
                || spec_string.contains('@')
                || single_target.extension().is_none()
                || single_target.extension().is_some_and(|extension| {
                    !extension.eq_ignore_ascii_case("slx")
                        && !extension.eq_ignore_ascii_case("slxb")
                        && !extension.eq_ignore_ascii_case("slxp")
                        && !extension.eq_ignore_ascii_case("slxarc")
                        && !extension.eq_ignore_ascii_case("slxpac")
                }));

        if looks_like_package_spec {
            let (package_name, spec_profile, spec_version) = parse_package_spec(&spec_string);
            let effective_profile = spec_profile
                .as_deref()
                .or(effective_profile_arg.as_deref())
                .unwrap_or("release");
            resolved_spec_profile = spec_profile.clone();

            let registry = PackageRegistry::load_or_sync(&store_directory)?;

            let mut candidates: Vec<&PackageRecord> = registry
                .packages
                .iter()
                .filter(|record| {
                    record.name == package_name && record.build_profile == effective_profile
                })
                .collect();

            if candidates.is_empty() && spec_profile.is_none() && effective_profile_arg.is_none() {
                candidates = registry
                    .packages
                    .iter()
                    .filter(|record| record.name == package_name)
                    .collect();
            }

            if let Some(ref version_query) = spec_version {
                candidates.retain(|record| &record.version == version_query);
            }

            candidates.sort_by(|record_alpha, record_beta| {
                let parsed_alpha = PackageVersion::parse(&record_alpha.version).ok();
                let parsed_beta = PackageVersion::parse(&record_beta.version).ok();
                parsed_beta.cmp(&parsed_alpha)
            });

            if let Some(matched_record) = candidates.first() {
                if !matched_record.artifact_path.exists() {
                    bail!(
                        "Package '{}@{}' ({}) artifact was not found at expected path '{}'",
                        matched_record.name,
                        matched_record.version,
                        matched_record.build_profile,
                        matched_record.artifact_path.display()
                    );
                }
                target_binaries = vec![matched_record.artifact_path.clone()];
            } else {
                let installed_summary: Vec<String> = registry
                    .packages
                    .iter()
                    .map(|record| {
                        format!(
                            "{}:{}@{}",
                            record.name, record.build_profile, record.version
                        )
                    })
                    .collect();
                bail!(
                    "Package '{}' (profile: '{}') was not found in installed packages store at '{}'. Available packages: [{}]",
                    package_name,
                    effective_profile,
                    store_directory.display(),
                    installed_summary.join(", ")
                );
            }
        }
    }

    // Partition target paths into source files (*.slx), archives (*.slxarc), and precompiled binaries (*.slxb)
    let mut source_paths: Vec<&PathBuf> = Vec::new();
    let mut binary_paths: Vec<&PathBuf> = Vec::new();

    for target_path in &target_binaries {
        let extension = target_path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("");

        if extension.eq_ignore_ascii_case("slx") {
            if runtime_options.container_kind.is_none() {
                runtime_options = runtime_options.with_container_kind("source");
            }
            source_paths.push(target_path);
        } else if extension.eq_ignore_ascii_case("slxp")
            || extension.eq_ignore_ascii_case("slxarc")
            || extension.eq_ignore_ascii_case("slxpac")
        {
            let cache_root = allocate_temp_cache_dir(&mut temp_cache_dirs)?;
            runtime_options = runtime_options.with_container_kind("package");
            let loaded_archive = SlxarcArchive::extract_and_load_with_options(
                target_path,
                cache_root,
                !args.no_verify,
            )
            .with_context(|| {
                format!(
                    "Failed to extract archive container '{}'",
                    target_path.display()
                )
            })?;
            let archive_manifest = loaded_archive.manifest.as_ref().ok_or_else(|| {
                anyhow::anyhow!(
                    "Invalid archive container '{}': missing or invalid 'manifest.yaml' / 'manifest.toml'",
                    target_path.display()
                )
            })?;
            runtime_options = runtime_options
                .with_container_resource_root(cache_root.join("resources"))
                .with_container_resources(
                    loaded_archive.resource_files.len() as u32,
                    loaded_archive.resource_total_bytes,
                );
            for native_lib in loaded_archive.native_libraries {
                runtime_options = runtime_options.with_native_library(native_lib);
            }
            if runtime_options.entry_point.is_none() {
                let primary_has_baked_entry =
                    loaded_archive.binaries.first().is_some_and(|binary| {
                        binary.entry_point_id.is_some()
                            || binary
                                .entry_point
                                .as_deref()
                                .is_some_and(|entry| !entry.is_empty())
                    });
                let explicit_profile = effective_profile_arg
                    .as_deref()
                    .or(resolved_spec_profile.as_deref());
                if let Some(target_profile) = explicit_profile {
                    if let Some(declared_profile) = archive_manifest.profiles.get(target_profile) {
                        if let Some(ref target_symbol) = declared_profile.entrypoint {
                            runtime_options = runtime_options.with_entry_point(target_symbol);
                        } else if !primary_has_baked_entry {
                            let resolved_profile = archive_manifest
                                .resolve_profile(target_profile)
                                .map_err(|error| anyhow::anyhow!("{error}"))?;
                            if let Some(target_symbol) = resolved_profile.entrypoint {
                                runtime_options = runtime_options.with_entry_point(target_symbol);
                            }
                        }
                    } else {
                        let resolved_profile = archive_manifest
                            .resolve_profile(target_profile)
                            .map_err(|error| anyhow::anyhow!("{error}"))?;
                        if let Some(target_symbol) = resolved_profile.entrypoint {
                            runtime_options = runtime_options.with_entry_point(target_symbol);
                        }
                    }
                } else if !primary_has_baked_entry {
                    let fallback_profile = loaded_archive
                        .binaries
                        .first()
                        .map(|binary| binary.build_profile.as_str())
                        .filter(|profile_name| !profile_name.is_empty())
                        .unwrap_or("release");
                    let selected_entry = archive_manifest
                        .resolve_profile(fallback_profile)
                        .ok()
                        .and_then(|profile| profile.entrypoint)
                        .or_else(|| archive_manifest.main_entrypoint());
                    if let Some(ref target_symbol) = selected_entry {
                        runtime_options = runtime_options.with_entry_point(target_symbol);
                    }
                }
            }
            loaded_binary_programs.extend(loaded_archive.binaries);
            loaded_binary_programs.extend(loaded_archive.secondary_binaries);
        } else {
            if extension.eq_ignore_ascii_case("slxb") {
                runtime_options = runtime_options.with_container_kind("binaries");
            }
            binary_paths.push(target_path);
        }
    }

    // Pre-load and deserialize any provided binary containers (*.slxb)
    for binary_path in &binary_paths {
        let bytes = fs::read(binary_path).with_context(|| {
            format!(
                "Failed to read binary container '{}'",
                binary_path.display()
            )
        })?;
        let program = BinaryProgram::from_bytes(&bytes).with_context(|| {
            format!(
                "Failed to deserialize binary container from '{}'",
                binary_path.display()
            )
        })?;
        if runtime_options.entry_point.is_none()
            && source_paths.is_empty()
            && let Some(entry) = &program.entry_point
            && !entry.is_empty()
        {
            runtime_options = runtime_options.with_entry_point(entry);
        }
        loaded_binary_programs.push(program);
    }

    // If source files are provided, compile them on-the-fly in memory
    if !source_paths.is_empty() {
        let mut read_sources = Vec::with_capacity(source_paths.len());
        let mut needs_packages_or_manifest =
            !args.libs.is_empty() || !loaded_binary_programs.is_empty();
        for source_path in &source_paths {
            let source_code = fs::read_to_string(source_path).with_context(|| {
                format!("Failed to read source file '{}'", source_path.display())
            })?;
            if source_code.contains("import") || source_code.contains("extern") {
                needs_packages_or_manifest = true;
            }
            read_sources.push((source_path, source_code));
        }

        let parent_manifest = source_paths
            .first()
            .and_then(|source_path| crate::commands::compile::find_parent_manifest(source_path))
            .and_then(|manifest_path| {
                solix_common::project::ProjectManifest::from_file(&manifest_path).ok()
            });

        let first_stem = source_paths
            .first()
            .and_then(|source_path| source_path.file_stem())
            .and_then(|stem| stem.to_str())
            .unwrap_or("app");
        let inferred_package_name = if let Some(ref manifest) = parent_manifest
            && !manifest.configuration.name.is_empty()
        {
            manifest.configuration.name.clone()
        } else {
            solix_common::infer_root_package_from_sources(
                read_sources.iter().map(|(_, code)| code.as_str()),
                first_stem,
            )
        };
        let package_version = parent_manifest
            .as_ref()
            .filter(|manifest| !manifest.configuration.version.is_empty())
            .map_or("0.1.0", |manifest| manifest.configuration.version.as_str());

        let mut compilation_options = CompilationOptions::new()
            .with_package_metadata(&inferred_package_name, package_version, "")
            .with_inline_threshold(args.inline_threshold)
            .with_emit_export_metadata(false)
            .with_verify_checksums(!args.no_verify)
            .with_solver(solver.clone());

        let _ = needs_packages_or_manifest;

        if let Some(ref manifest) = parent_manifest {
            let target_profile = effective_profile_arg.as_deref().unwrap_or("release");
            let resolved_profile_config = if effective_profile_arg.is_some() {
                Some(
                    manifest
                        .resolve_profile(target_profile)
                        .map_err(|error| anyhow::anyhow!("{error}"))?,
                )
            } else {
                manifest.resolve_profile(target_profile).ok()
            };
            if let Some(ref resolved_profile) = resolved_profile_config {
                let link_mode = if resolved_profile.is_static {
                    solix_compilation::LinkMode::Static
                } else {
                    solix_compilation::LinkMode::Dynamic
                };
                compilation_options = compilation_options
                    .with_link_mode(link_mode)
                    .with_inline_threshold(if args.inline_threshold != 8 {
                        args.inline_threshold
                    } else {
                        resolved_profile.inline_threshold
                    })
                    .with_debug_symbols(resolved_profile.debug_symbols)
                    .with_bytecode_optimization(resolved_profile.bytecode_optimization)
                    .with_jit_mode(resolved_profile.jit_mode)
                    .with_thread_mode(resolved_profile.thread_mode)
                    .with_heap_size(resolved_profile.heap_size)
                    .with_rate_limit(resolved_profile.rate_limit);
            }
            let (resolved_log_level, resolved_log_output, resolved_log_format) =
                crate::logging::resolve_log_config(
                    args.log_level.as_deref(),
                    args.log_file.as_deref(),
                    args.log_format.as_deref(),
                    resolved_profile_config.as_ref().map(|cfg| cfg.log_level),
                    resolved_profile_config.as_ref().map(|cfg| &cfg.log_output),
                    resolved_profile_config.as_ref().map(|cfg| cfg.log_format),
                )?;
            crate::logging::install_global_logger(
                resolved_log_level,
                &resolved_log_output,
                resolved_log_format,
            )?;
            compilation_options = compilation_options
                .with_log_level(resolved_log_level)
                .with_log_output(resolved_log_output)
                .with_log_format(resolved_log_format)
                .with_deny_warnings(
                    args.deny_warnings
                        || resolved_profile_config
                            .as_ref()
                            .is_some_and(|cfg| cfg.deny_warnings),
                )
                .with_cfg_flags(
                    resolved_profile_config
                        .as_ref()
                        .map(|cfg| cfg.flags.clone())
                        .unwrap_or_default(),
                )
                .with_cfg_flags(args.flags.clone());
            let deps = resolved_profile_config
                .as_ref()
                .map(|profile_cfg| profile_cfg.resolved_dependencies())
                .unwrap_or_else(|| manifest.resolved_dependencies());
            for resolved_dependency in deps {
                if let Ok(requirement) = resolved_dependency.to_requirement() {
                    compilation_options = compilation_options.with_dependency_spec(requirement);
                }
            }
            if runtime_options.entry_point.is_none() && args.entry.is_none() {
                let selected_entry = resolved_profile_config
                    .as_ref()
                    .and_then(|profile| profile.entrypoint.clone())
                    .or_else(|| manifest.main_entrypoint());
                if let Some(ref target_symbol) = selected_entry {
                    compilation_options =
                        compilation_options.with_entry_point(Some(target_symbol.clone()));
                    runtime_options = runtime_options.with_entry_point(target_symbol);
                }
            }
        } else if needs_packages_or_manifest {
        }

        let selected_build_profile = match effective_profile_arg.as_deref() {
            Some("debug") => solix_compilation::CompilationContext::BuildProfile::Debug,
            Some("test") => solix_compilation::CompilationContext::BuildProfile::Test,
            _ => solix_compilation::CompilationContext::BuildProfile::Release,
        };
        if parent_manifest.is_none() {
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
            compilation_options = compilation_options
                .with_log_level(resolved_log_level)
                .with_log_output(resolved_log_output)
                .with_log_format(resolved_log_format)
                .with_deny_warnings(args.deny_warnings)
                .with_cfg_flags(args.flags.clone())
                .with_debug_symbols(!matches!(
                    selected_build_profile,
                    solix_compilation::CompilationContext::BuildProfile::Release
                ))
                .with_bytecode_optimization(matches!(
                    selected_build_profile,
                    solix_compilation::CompilationContext::BuildProfile::Release
                ));
        }

        if let Some(entry) = &args.entry {
            compilation_options = compilation_options.with_entry_point(Some(entry.clone()));
        }

        for (source_path, source_code) in read_sources {
            compilation_options =
                compilation_options.with_source(source_path.display().to_string(), source_code);
        }

        // Mount preloaded binary programs into compilation_options as dependency binaries
        for binary_program in &loaded_binary_programs {
            compilation_options =
                compilation_options.with_dependency_binary(binary_program.clone());
        }

        for dep_spec in &args.deps {
            let requirement = solix_common::solver::DependencyRequirement::parse(dep_spec)
                .map_err(|parse_error| {
                    anyhow::anyhow!("Invalid dependency requirement '{dep_spec}': {parse_error}")
                })?;
            compilation_options = compilation_options.with_dependency_spec(requirement);
        }

        if parent_manifest.is_some() {
            let mut declared: std::collections::HashSet<String> = compilation_options
                .dependency_specs
                .iter()
                .map(|req| req.name.clone())
                .collect();
            for binary in &compilation_options.dependency_binaries {
                if !binary.package_name.is_empty() {
                    declared.insert(binary.package_name.clone());
                }
            }
            compilation_options = compilation_options
                .with_package_resolver(Arc::new(ManifestPackageResolver::new(declared)));
        } else {
            let dep_specs = compilation_options.dependency_specs.clone();
            compilation_options = compilation_options.with_package_resolver(Arc::new(
                InstalledPackageResolver::new(solver.clone(), dep_specs),
            ));
        }

        let mut pipeline = CompilationPipeline::for_profile(selected_build_profile);
        let mut compilation_context = CompilationContext::new(compilation_options);

        let compile_result = pipeline.execute(&mut compilation_context);

        if compilation_context
            .options
            .log_level
            .allows(solix_common::LogLevel::Warn)
            && !compilation_context.warnings.is_empty()
        {
            crate::diagnostics::render_warnings(
                &compilation_context.source_names,
                &compilation_context.sources,
                &compilation_context.warnings,
            );
        }

        if let Err(diagnostics) = compile_result {
            render_diagnostics(
                &compilation_context.source_names,
                &compilation_context.sources,
                &diagnostics,
            );
            crate::logging::flush_console_report();
            bail!("Compilation aborted due to previous error(s)");
        }

        crate::logging::flush_console_report();

        for dynamic_lib in compilation_context.options.dynamic_libraries {
            runtime_options = runtime_options.with_native_library(dynamic_lib);
        }

        let artifacts = compilation_context
            .emission_artifacts
            .take()
            .ok_or_else(|| anyhow::anyhow!("Bytecode emission phase produced no artifacts"))?;

        runtime_options = runtime_options.with_binary(artifacts.program);
    }

    // Mount all precompiled binary containers (*.slxb) into the VM runtime
    for binary_program in loaded_binary_programs {
        runtime_options = runtime_options.with_binary(binary_program);
    }

    // Expose container resource root & kind to native stdlib helpers for the duration of VM execution
    let _container_env_guard = solix_runtime::ScopedContainerEnvGuard::install(
        runtime_options.container_resource_root.as_deref(),
        runtime_options.container_kind.as_deref(),
    );

    // Initialize RuntimeContext and VirtualMachine
    let context = RuntimeContext::new(runtime_options)
        .map_err(|error| anyhow::anyhow!("Runtime initialization failed: {error}"))?;

    let mut vm = VirtualMachine::try_new(context)
        .map_err(|error| anyhow::anyhow!("Virtual machine initialization failed: {error}"))?;
    let binary_load_time_us = binary_load_timer.elapsed().as_micros() as u64;

    let entry_id = vm.context.entry_point_function_id.ok_or_else(|| {
        if let Some(ref requested_entry) = args.entry {
            anyhow::anyhow!(
                "Runtime error: [E0351] Specified entrypoint symbol '{requested_entry}' was not found in the loaded program or container."
            )
        } else if let Some(ref configured_entry) = vm.context.options.entry_point {
            anyhow::anyhow!(
                "Runtime error: [E0351] Specified entrypoint symbol '{configured_entry}' was not found in the loaded program or container."
            )
        } else {
            anyhow::anyhow!(
                "Runtime error: [R0008] Entry point not found: no explicit entrypoint configured and 'Main::main' does not exist in loaded binaries."
            )
        }
    })?;
    vm.validate_cli_entry_point(entry_id)
        .map_err(|error| anyhow::anyhow!("Invalid entry point signature: {error}"))?;

    // Install OS termination signal bridge (Stage 1 interrupt -> timeout -> Stage 2 abort)
    let _signal_guard = if args.no_signal_handlers {
        None
    } else {
        Some(install_vm_signal_watcher(
            Arc::clone(&vm.thread_manager),
            args.thread_stop_timeout_ms.max(0) as u64,
        ))
    };

    // Run virtual machine
    let run_result = vm.run();
    drop(_signal_guard);
    drop(_container_env_guard);
    let total_process_wall_time_us = total_start.elapsed().as_micros() as u64;
    let exit_code = vm.exit_code.unwrap_or(0);

    if is_json_metrics || is_text_metrics {
        let vm_telemetry = vm.telemetry();
        let heap_telemetry = vm.heap.telemetry();
        let active_guest_leaks = vm.active_guest_objects();
        let process_telemetry = capture_process_telemetry();

        let heap_amplification_ratio = if heap_telemetry.peak_allocated_bytes > 0 {
            let raw_ratio = (process_telemetry.peak_rss_kb as f64 * 1024.0)
                / (heap_telemetry.peak_allocated_bytes as f64);
            (raw_ratio * 100.0).round() / 100.0
        } else {
            1.0
        };

        let workload_name = target_binaries
            .first()
            .and_then(|path| path.file_stem())
            .and_then(|stem| stem.to_str())
            .unwrap_or("app")
            .to_string();

        let status_str = if run_result.is_ok() {
            "success"
        } else {
            "error"
        };

        if is_json_metrics {
            let report = RunMetricsReport {
                workload: workload_name,
                status: status_str.to_string(),
                exit_code,
                timings: TimingsTelemetry {
                    total_process_wall_time_us,
                    pure_vm_execution_time_us: vm_telemetry.pure_execution_time_ns / 1_000,
                    binary_load_time_us,
                    static_init_time_us: 0,
                },
                memory: MemoryTelemetry {
                    peak_virtual_heap_bytes: heap_telemetry.peak_allocated_bytes,
                    peak_os_rss_kb: process_telemetry.peak_rss_kb,
                    heap_amplification_ratio,
                    total_allocations: heap_telemetry.total_allocations_count,
                    total_deallocations: heap_telemetry.total_deallocations_count,
                    active_leaks: active_guest_leaks,
                    live_strings: vm_telemetry.live_strings,
                    live_arrays: vm_telemetry.live_arrays,
                    live_objects: vm_telemetry.live_objects,
                    live_closures: vm_telemetry.live_closures,
                    cycle_collector_runs: vm_telemetry.cycle_collector_runs,
                    cycle_collector_candidates: vm_telemetry.cycle_collector_candidates,
                    cycles_collected: vm_telemetry.cycles_collected,
                    cycle_collector_time_us: vm_telemetry.cycle_collector_time_us,
                    stw_pauses: vm_telemetry.stw_pauses,
                },
                execution: ExecutionTelemetry {
                    instructions_dispatched: vm_telemetry.instructions_dispatched,
                    peak_stack_depth: vm_telemetry.peak_call_stack_depth,
                    quickened_calls: vm_telemetry.quickened_instructions_count,
                    jit_compiled_functions: vm_telemetry.jit_compiled_functions,
                    jit_compile_time_ns: vm_telemetry.jit_compile_time_ns,
                    jit_unsupported_functions: vm_telemetry.jit_unsupported_functions,
                    jit_slow_calls: vm_telemetry.jit_slow_calls,
                    jit_slow_allocs: vm_telemetry.jit_slow_allocs,
                    threads_spawned: vm_telemetry.threads_spawned,
                    peak_active_threads: vm_telemetry.peak_active_threads,
                },
            };
            let json_output = serde_json::to_string_pretty(&report)
                .context("Failed to serialize run metrics to JSON")?;
            println!("{json_output}");
        } else {
            println!("{}", crate::logging::stdout_section_header("Telemetry"));
            println!("Workload:       {workload_name}");
            println!("Status:         {status_str} (exit code: {exit_code})");
            println!("Timings:");
            println!(
                "  Total Process Wall Time : {:.2} ms",
                total_process_wall_time_us as f64 / 1000.0
            );
            println!(
                "  Pure VM Execution Time  : {:.2} ms",
                vm_telemetry.pure_execution_time_ns as f64 / 1_000_000.0
            );
            println!(
                "  Binary Load Time        : {:.2} ms",
                binary_load_time_us as f64 / 1000.0
            );
            println!("Memory:");
            println!(
                "  Peak VirtualHeap Bytes  : {} B",
                heap_telemetry.peak_allocated_bytes
            );
            println!(
                "  Peak Host OS RSS        : {} KB",
                process_telemetry.peak_rss_kb
            );
            println!(
                "  Heap Amplification Ratio: {:.2}x",
                heap_amplification_ratio
            );
            println!(
                "  Total Allocations       : {}",
                heap_telemetry.total_allocations_count
            );
            println!(
                "  Total Deallocations     : {}",
                heap_telemetry.total_deallocations_count
            );
            println!("  Active Leaks            : {}", active_guest_leaks);
            println!("Execution:");
            println!(
                "  Instructions Dispatched : {}",
                vm_telemetry.instructions_dispatched
            );
            println!(
                "  Peak Call Stack Depth   : {}",
                vm_telemetry.peak_call_stack_depth
            );
            println!(
                "  Quickened Instructions  : {}",
                vm_telemetry.quickened_instructions_count
            );
            println!(
                "  JIT Compiled Functions  : {}",
                vm_telemetry.jit_compiled_functions
            );
            println!(
                "  JIT Unsupported Funcs   : {}",
                vm_telemetry.jit_unsupported_functions
            );
            println!(
                "  JIT Compile Time        : {:.2} ms",
                vm_telemetry.jit_compile_time_ns as f64 / 1_000_000.0
            );
            println!(
                "  JIT Slow Calls / Allocs : {} / {}",
                vm_telemetry.jit_slow_calls, vm_telemetry.jit_slow_allocs
            );
            println!(
                "  Cycle Collector         : {} runs, {} candidates, {} collected, {:.2} ms ({} STW)",
                vm_telemetry.cycle_collector_runs,
                vm_telemetry.cycle_collector_candidates,
                vm_telemetry.cycles_collected,
                vm_telemetry.cycle_collector_time_us as f64 / 1_000.0,
                vm_telemetry.stw_pauses,
            );
            println!(
                "  Threads (Spawn / Peak)  : {} / {}",
                vm_telemetry.threads_spawned, vm_telemetry.peak_active_threads
            );
            println!(
                "  Live Heap Blocks        : strings={}, arrays={}, objects={}, closures={}",
                vm_telemetry.live_strings,
                vm_telemetry.live_arrays,
                vm_telemetry.live_objects,
                vm_telemetry.live_closures,
            );
        }
    }

    if args.jit_report {
        eprint!("{}", vm.format_jit_report(30));
    }

    if let Err(runtime_error) = run_result {
        if let solix_runtime::exceptions::RuntimeError::EntryPointNotFound { symbol } =
            &runtime_error
        {
            bail!(
                "Runtime error: [E0351] Specified entrypoint symbol '{symbol}' was not found in the loaded program or container."
            );
        }
        let formatted_error = vm.format_runtime_error(&runtime_error);
        bail!("Runtime error: {formatted_error}");
    }

    if args.verbose {
        println!("\n{}", crate::logging::stdout_section_header("Execution"));
        println!("Exit Code:    {exit_code}");
        println!("Return Value: {:?}", vm.last_return_value);
        if let Err(leak) = vm.verify_clean_memory() {
            eprintln!("Warning: Memory integrity check reported: {leak:?}");
        } else {
            println!("Memory Check: Clean (0 leaks detected)");
        }
    }

    Ok(exit_code)
}

/// Allocates a fresh temporary directory for extracting an archive without collisions.
fn allocate_temp_cache_dir(cache_dirs: &mut Vec<tempfile::TempDir>) -> Result<&std::path::Path> {
    let created = tempfile::Builder::new()
        .prefix("solix_run_")
        .tempdir()
        .with_context(|| "Failed to create temporary directory for run extraction")?;
    cache_dirs.push(created);
    cache_dirs
        .last()
        .map(tempfile::TempDir::path)
        .ok_or_else(|| anyhow::anyhow!("Temporary cache directory unavailable"))
}

/// Checks whether a cached package artifact is older than `manifest.yaml` or any source file.
fn is_package_artifact_stale(
    project_root: &std::path::Path,
    manifest_path: &std::path::Path,
    manifest: &solix_common::project::ProjectManifest,
    profile_name: &str,
    artifact_path: &std::path::Path,
) -> bool {
    let Ok(artifact_meta) = fs::metadata(artifact_path) else {
        return true;
    };
    let Ok(artifact_mtime) = artifact_meta.modified() else {
        return true;
    };
    if let Ok(manifest_meta) = fs::metadata(manifest_path)
        && let Ok(manifest_mtime) = manifest_meta.modified()
        && manifest_mtime > artifact_mtime
    {
        return true;
    }
    let source_roots = manifest
        .resolve_profile(profile_name)
        .ok()
        .map(|prof| prof.sources)
        .unwrap_or_else(|| vec!["src".to_string()]);
    for source_rel in source_roots {
        if source_rel.contains('*') || source_rel.contains('?') || source_rel.contains('[') {
            let normalized_pattern = source_rel.replace('\\', "/");
            let base_prefix = normalized_pattern
                .split(['*', '?', '['])
                .next()
                .unwrap_or("");
            let walk_root = if base_prefix.is_empty() {
                project_root.to_path_buf()
            } else {
                let prefix_path = std::path::Path::new(base_prefix);
                let dir_part = if base_prefix.ends_with('/') {
                    prefix_path
                } else {
                    prefix_path
                        .parent()
                        .unwrap_or_else(|| std::path::Path::new(""))
                };
                if dir_part.as_os_str().is_empty() {
                    project_root.to_path_buf()
                } else {
                    project_root.join(dir_part)
                }
            };
            if glob_root_contains_newer_file(
                project_root,
                &walk_root,
                &normalized_pattern,
                artifact_mtime,
            ) {
                return true;
            }
        } else {
            let candidate = project_root.join(source_rel);
            if path_contains_newer_file(&candidate, artifact_mtime) {
                return true;
            }
        }
    }
    false
}

fn simple_glob_matches(pattern: &str, candidate: &str) -> bool {
    let pat_chars: Vec<char> = pattern.chars().collect();
    let cand_chars: Vec<char> = candidate.chars().collect();
    let pat_len = pat_chars.len();
    let cand_len = cand_chars.len();

    fn match_char_class(pat: &[char], target: char) -> Option<(bool, usize)> {
        if pat.first() != Some(&'[') || target == '/' {
            return None;
        }
        let mut cursor = 1usize;
        let negated = matches!(pat.get(cursor), Some('!') | Some('^'));
        if negated {
            cursor += 1;
        }
        let mut matched = false;
        while cursor < pat.len() {
            let current = pat[cursor];
            if current == ']' && cursor > usize::from(negated) + 1 {
                return Some((matched != negated, cursor + 1));
            }
            if pat.get(cursor + 1) == Some(&'-')
                && let Some(&range_end) = pat.get(cursor + 2)
                && range_end != ']'
            {
                if (current..=range_end).contains(&target) {
                    matched = true;
                }
                cursor += 3;
                continue;
            }
            if current == target {
                matched = true;
            }
            cursor += 1;
        }
        None
    }

    // Iterative DP using two rolling 1D rows: O(cand_len) memory, zero recursion, zero overflow.
    let mut prev = vec![false; cand_len + 1];
    let mut curr = vec![false; cand_len + 1];
    prev[0] = true;

    let mut pat_idx = 0usize;
    while pat_idx < pat_len {
        curr.fill(false);
        let ch = pat_chars[pat_idx];
        if ch == '*' {
            let is_globstar = pat_chars.get(pat_idx + 1) == Some(&'*');
            let is_globstar_dir = is_globstar && pat_chars.get(pat_idx + 2) == Some(&'/');
            let step = if is_globstar_dir {
                3
            } else if is_globstar {
                2
            } else {
                1
            };
            if is_globstar_dir {
                // `**/` matches zero path segments or any number of segments ending at `'/'`.
                for cand_idx in 0..=cand_len {
                    if prev[cand_idx] {
                        curr[cand_idx] = true;
                    } else if cand_idx > 0 && cand_chars[cand_idx - 1] == '/' {
                        curr[cand_idx] =
                            curr[cand_idx - 1] || (0..cand_idx).any(|prev_idx| prev[prev_idx]);
                    }
                }
            } else {
                for cand_idx in 0..=cand_len {
                    let mut ok = prev[cand_idx];
                    if !ok && cand_idx > 0 && (is_globstar || cand_chars[cand_idx - 1] != '/') {
                        ok = curr[cand_idx - 1];
                    }
                    curr[cand_idx] = ok;
                }
            }
            pat_idx += step;
        } else if ch == '?' {
            for cand_idx in 1..=cand_len {
                curr[cand_idx] = prev[cand_idx - 1] && cand_chars[cand_idx - 1] != '/';
            }
            pat_idx += 1;
        } else if ch == '['
            && let Some((_, consumed)) = match_char_class(&pat_chars[pat_idx..], 'a')
        {
            for cand_idx in 1..=cand_len {
                if prev[cand_idx - 1]
                    && let Some((class_ok, _)) =
                        match_char_class(&pat_chars[pat_idx..], cand_chars[cand_idx - 1])
                {
                    curr[cand_idx] = class_ok;
                }
            }
            pat_idx += consumed;
        } else {
            for cand_idx in 1..=cand_len {
                curr[cand_idx] = prev[cand_idx - 1] && cand_chars[cand_idx - 1] == ch;
            }
            pat_idx += 1;
        }
        std::mem::swap(&mut prev, &mut curr);
    }

    prev[cand_len]
}

fn glob_root_contains_newer_file(
    project_root: &std::path::Path,
    current_path: &std::path::Path,
    pattern: &str,
    threshold: std::time::SystemTime,
) -> bool {
    let Ok(meta) = fs::symlink_metadata(current_path) else {
        return false;
    };
    if meta.is_file() {
        let rel = current_path
            .strip_prefix(project_root)
            .unwrap_or(current_path)
            .to_string_lossy()
            .replace('\\', "/");
        if simple_glob_matches(pattern, &rel) {
            return meta.modified().is_ok_and(|mtime| mtime > threshold);
        }
        return false;
    }
    if meta.is_dir()
        && let Ok(entries) = fs::read_dir(current_path)
    {
        for entry in entries.flatten() {
            if glob_root_contains_newer_file(project_root, &entry.path(), pattern, threshold) {
                return true;
            }
        }
    }
    false
}

fn path_contains_newer_file(path: &std::path::Path, threshold: std::time::SystemTime) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if meta.is_file() {
        return meta.modified().is_ok_and(|mtime| mtime > threshold);
    }
    if meta.is_dir()
        && let Ok(entries) = fs::read_dir(path)
    {
        for entry in entries.flatten() {
            if path_contains_newer_file(&entry.path(), threshold) {
                return true;
            }
        }
    }
    false
}

struct SignalWatcherGuard {
    done_flag: Arc<std::sync::atomic::AtomicBool>,
    stop_notify: Arc<tokio::sync::Notify>,
    watcher_handle: Option<std::thread::JoinHandle<()>>,
}

impl Drop for SignalWatcherGuard {
    fn drop(&mut self) {
        self.done_flag
            .store(true, std::sync::atomic::Ordering::Release);
        self.stop_notify.notify_one();
        if let Some(handle) = self.watcher_handle.take() {
            let _ = handle.join();
        }
    }
}

fn install_vm_signal_watcher(
    thread_manager: Arc<solix_runtime::vm::ThreadManager>,
    stop_timeout_ms: u64,
) -> SignalWatcherGuard {
    let done_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_notify = Arc::new(tokio::sync::Notify::new());
    let done_clone = Arc::clone(&done_flag);
    let notify_clone = Arc::clone(&stop_notify);

    let watcher_handle = std::thread::Builder::new()
        .name("solix-signal-watcher".to_string())
        .spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            runtime.block_on(async move {
                let mut signal_count: u8 = 0;
                let mut escalation_deadline: Option<tokio::time::Instant> = None;

                #[cfg(unix)]
                let mut sigint =
                    tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt()).ok();
                #[cfg(unix)]
                let mut sigterm =
                    tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();
                #[cfg(unix)]
                let mut sighup =
                    tokio::signal::unix::signal(tokio::signal::unix::SignalKind::hangup()).ok();

                while !done_clone.load(std::sync::atomic::Ordering::Acquire) {
                    let wait_for_signal = async {
                        #[cfg(unix)]
                        {
                            tokio::select! {
                                _ = async {
                                    if let Some(ref mut stream) = sigint {
                                        let _ = stream.recv().await;
                                    } else {
                                        std::future::pending::<()>().await;
                                    }
                                } => {}
                                _ = async {
                                    if let Some(ref mut stream) = sigterm {
                                        let _ = stream.recv().await;
                                    } else {
                                        std::future::pending::<()>().await;
                                    }
                                } => {}
                                _ = async {
                                    if let Some(ref mut stream) = sighup {
                                        let _ = stream.recv().await;
                                    } else {
                                        std::future::pending::<()>().await;
                                    }
                                } => {}
                            }
                        }
                        #[cfg(not(unix))]
                        {
                            let _ = tokio::signal::ctrl_c().await;
                        }
                    };

                    if let Some(deadline) = escalation_deadline {
                        tokio::select! {
                            _ = notify_clone.notified() => break,
                            _ = tokio::time::sleep_until(deadline) => {
                                thread_manager.escalate_abort_all();
                                escalation_deadline = None;
                            }
                            _ = wait_for_signal => {
                                signal_count = signal_count.saturating_add(1);
                                if signal_count == 2 {
                                    thread_manager.escalate_abort_all();
                                    escalation_deadline = None;
                                } else if signal_count >= 3 {
                                    std::process::exit(130);
                                }
                            }
                        }
                    } else {
                        tokio::select! {
                            _ = notify_clone.notified() => break,
                            _ = wait_for_signal => {
                                signal_count = signal_count.saturating_add(1);
                                if signal_count == 1 {
                                    thread_manager.request_shutdown_all(-1, -1);
                                    escalation_deadline = Some(
                                        tokio::time::Instant::now()
                                            + std::time::Duration::from_millis(stop_timeout_ms),
                                    );
                                } else if signal_count == 2 {
                                    thread_manager.escalate_abort_all();
                                    escalation_deadline = None;
                                } else {
                                    std::process::exit(130);
                                }
                            }
                        }
                    }
                }
            });
        })
        .ok();

    SignalWatcherGuard {
        done_flag,
        stop_notify,
        watcher_handle,
    }
}
