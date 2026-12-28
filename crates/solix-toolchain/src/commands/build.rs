//! The `solix build` command driver implementing the locked declarative `manifest.yaml`
//! pipeline and automatic Cargo/CMake native compilation.

#![forbid(unsafe_code)]

use crate::cli::{BuildArgs, CompileSourceArgs};
use crate::commands::compile::collect_slx_sources_recursively;
use crate::github::{install_from_github, parse_owner_repo};
use crate::solver::{ClientModuleSolver, ModuleSolver, resolve_package_store_dir};
use anyhow::{Context, Result, bail};
use solix_common::hash::{sha256_file, sha256_hex};
use solix_common::project::{
    LockedPackageEntry, NativeTargetConfig, ProjectManifest, ResolvedProfile, SolixLockfile,
    expand_platform_list, expand_platforms_to_triples, find_manifest_path, host_platform_id,
    host_target_triple, normalize_platform_token, triple_to_platform_id,
    validate_archive_relative_path,
};
use solix_common::solver::{DependencyRequirement, PackageVersion};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use zip::ZipArchive;

/// Automatically detected native build backend based on marker files in `natives/<name>/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NativeBackend {
    Cargo,
    Cmake,
}

impl NativeBackend {
    fn label(self) -> &'static str {
        match self {
            Self::Cargo => "cargo",
            Self::Cmake => "cmake",
        }
    }
}

#[derive(Debug, Clone)]
struct ResolvedNativeEntry {
    name: String,
    directory: PathBuf,
    backend: NativeBackend,
    native_profile: String,
    target_triples: Vec<String>,
    flags: Vec<String>,
    has_solix_native_feature: bool,
    use_docker: bool,
    docker_image: Option<String>,
}

/// Canonical local Docker image tag used for Apple Darwin cross-compilation via OSXCross SDK.
pub const APPLE_DARWIN_CROSS_IMAGE: &str = "solix/apple-darwin-cross:15.5-ubuntu";

const APPLE_DARWIN_IMAGE_SCHEMA_LABEL: &str = "org.solix.osxcross.schema";
const APPLE_DARWIN_IMAGE_SCHEMA_VERSION: &str = "15.5-ubuntu-v1";
const APPLE_DARWIN_OSXCROSS_TOOLCHAIN_CMAKE: &str = "/osxcross/toolchain.cmake";
const APPLE_DARWIN_DEPLOYMENT_TARGET: &str = "11.0";
const APPLE_DARWIN_DOCKERFILE: &str = "\
FROM --platform=linux/amd64 ghcr.io/crazy-max/osxcross:15.5-ubuntu AS osxcross
FROM --platform=linux/amd64 ghcr.io/cross-rs/x86_64-unknown-linux-gnu:edge

LABEL org.solix.osxcross.schema=\"15.5-ubuntu-v1\"

RUN apt-get update && apt-get install -y --no-install-recommends \\
    clang \\
    lld \\
    cmake \\
    pkg-config \\
    libssl-dev \\
    libxml2-dev \\
    && rm -rf /var/lib/apt/lists/*

COPY --from=osxcross /osxcross /osxcross
ENV PATH=\"/osxcross/bin:${PATH}\"
ENV LD_LIBRARY_PATH=\"/osxcross/lib:${LD_LIBRARY_PATH}\"
ENV OSXCROSS_TARGET_DIR=\"/osxcross\"
ENV OSXCROSS_TARGET=\"darwin24.5\"
ENV OSXCROSS_SDK=\"/osxcross/SDK/MacOSX15.5.sdk\"
ENV CMAKE_OSX_SYSROOT=\"/osxcross/SDK/MacOSX15.5.sdk\"
";

/// Resolves the canonical container image name for CMake cross-compilation of a target triple.
#[must_use]
pub fn dockcross_image_for_triple(triple: &str) -> Option<&'static str> {
    match triple {
        "x86_64-unknown-linux-gnu" => Some("dockcross/linux-x64"),
        "aarch64-unknown-linux-gnu" => Some("dockcross/linux-arm64"),
        "x86_64-pc-windows-gnu" | "x86_64-pc-windows-msvc" => Some("dockcross/windows-static-x64"),
        "x86_64-apple-darwin" | "aarch64-apple-darwin" => Some(APPLE_DARWIN_CROSS_IMAGE),
        _ => None,
    }
}

/// Resolves the canonical container image name for Cargo/cross-rs compilation of a target triple.
#[must_use]
pub fn cross_image_for_triple(triple: &str) -> String {
    if is_apple_darwin_triple(triple) {
        return APPLE_DARWIN_CROSS_IMAGE.to_string();
    }
    let canonical_triple = match triple {
        "x86_64-pc-windows-msvc" => "x86_64-pc-windows-gnu",
        other => other,
    };
    format!("ghcr.io/cross-rs/{canonical_triple}:edge")
}

/// Native Cargo compilation strategy across all supported target platforms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CargoBuildStrategy {
    Docker,
}

/// Executes the `build` subcommand using declarative `manifest.yaml` (or legacy fallback).
///
/// # Errors
/// Returns an error if the project manifest is missing, environment verification fails,
/// hooks or native compilation fail, or Solix compilation/packaging fails.
pub fn execute_build(args: BuildArgs) -> Result<()> {
    let project_root = solix_common::canonicalize_host_path(&args.path).with_context(|| {
        format!(
            "failed to resolve project directory '{}'",
            args.path.display()
        )
    })?;

    let manifest_path = find_manifest_path(&project_root).ok_or_else(|| {
        anyhow::anyhow!(
            "Cannot build Solix project at '{}': manifest.yaml (or manifest.toml) not found",
            project_root.display()
        )
    })?;

    let is_toml_manifest = manifest_path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext_str| ext_str.eq_ignore_ascii_case("toml"));
    let legacy_script_path = project_root.join("scripts").join("build.py");

    let manifest_data =
        ProjectManifest::from_file(&manifest_path).map_err(|error| anyhow::anyhow!("{error}"))?;

    let effective_profile = args.resolved_profile();
    let resolved_profile = manifest_data
        .resolve_profile(effective_profile)
        .map_err(|error| anyhow::anyhow!("{error}"))?;

    let (resolved_log_level, resolved_log_output, resolved_log_format) =
        crate::logging::resolve_log_config(
            args.log_level.as_deref(),
            args.log_file.as_deref(),
            args.log_format.as_deref(),
            Some(resolved_profile.log_level),
            Some(&resolved_profile.log_output),
            Some(resolved_profile.log_format),
        )?;
    crate::logging::install_global_logger(
        resolved_log_level,
        &resolved_log_output,
        resolved_log_format,
    )?;

    let solix_bin = resolve_solix_binary();

    // Transitional compatibility for unmigrated legacy manifest.toml + scripts/build.py templates.
    if is_toml_manifest && legacy_script_path.is_file() {
        return execute_legacy_python_build(
            &args,
            &project_root,
            &legacy_script_path,
            &manifest_data,
            &resolved_profile,
            &solix_bin,
        );
    }

    execute_declarative_build(
        &args,
        &project_root,
        &manifest_path,
        &manifest_data,
        &resolved_profile,
        &solix_bin,
    )
}

fn execute_declarative_build(
    args: &BuildArgs,
    project_root: &Path,
    manifest_path: &Path,
    manifest_data: &ProjectManifest,
    resolved_profile: &ResolvedProfile,
    solix_bin: &Path,
) -> Result<()> {
    println!(
        "{}",
        crate::logging::stdout_section_header(&format!(
            "Build {} [{}]",
            manifest_data.configuration.name, resolved_profile.name
        ))
    );
    println!(
        "  project   {} v{}",
        manifest_data.configuration.name, manifest_data.configuration.version
    );
    println!("  path      {}", project_root.display());

    let native_entries = discover_native_entries(
        project_root,
        resolved_profile,
        args.target.as_deref(),
        args.platform.as_deref(),
        manifest_path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext_str| {
                ext_str.eq_ignore_ascii_case("yaml") || ext_str.eq_ignore_ascii_case("yml")
            }),
    )?;

    verify_build_environment(&native_entries, resolved_profile)?;
    if args.check_env {
        println!("  check     environment passed");
        return Ok(());
    }

    crate::commands::pkg::validate_safe_store_segment(
        &manifest_data.configuration.name,
        "package",
    )?;
    crate::commands::pkg::validate_safe_store_segment(&resolved_profile.name, "profile")?;

    let build_root = project_root.join("build");
    let cache_dir = build_root.join(".cache");
    let profile_dir = build_root.join(&resolved_profile.name);
    let output_slxp = profile_dir.join(format!("{}.slxp", manifest_data.configuration.name));

    let pre_mutation_profile = resolved_profile.clone();
    if !args.force {
        let current_fp = compute_build_fingerprint(
            args,
            project_root,
            manifest_path,
            &pre_mutation_profile,
            &output_slxp,
        )?;
        let fp_path = profile_dir.join(".build_fingerprint.json");
        if current_fp.output_slxp_stamp.is_some()
            && let Some(saved_fp) = load_json_fingerprint::<BuildFingerprint>(&fp_path)
            && saved_fp == current_fp
        {
            println!(
                "Up to date: '{}' ({})",
                manifest_data.configuration.name, resolved_profile.name
            );
            if args.install {
                crate::commands::pkg::install_package_artifact(
                    &output_slxp,
                    Some(project_root.to_path_buf()),
                    args.force,
                    Some(&resolved_profile.name),
                    args.pkg_dir.as_deref(),
                )?;
            }
            return Ok(());
        }
    }

    let stage_dir = profile_dir.join("stage");
    let stage_bin_dir = stage_dir.join("bin");
    let stage_resources_dir = stage_dir.join("resources");

    if stage_dir.exists() {
        fs::remove_dir_all(&stage_dir).with_context(|| {
            format!(
                "failed to reset staging directory '{}'",
                stage_dir.display()
            )
        })?;
    }
    fs::create_dir_all(&cache_dir)?;
    fs::create_dir_all(&stage_bin_dir)?;
    fs::create_dir_all(&stage_resources_dir)?;

    let hook_env = build_hook_environment(
        project_root,
        resolved_profile,
        solix_bin,
        &stage_dir,
        &cache_dir,
        None,
    );
    if !resolved_profile.pre_compile.is_empty() {
        println!(
            "\n{}",
            crate::logging::stdout_section_header(&format!(
                "Pre-Compile Hooks ({})",
                resolved_profile.pre_compile.len()
            ))
        );
        run_hook_commands(
            &resolved_profile.pre_compile,
            "pre_compile",
            project_root,
            &hook_env,
        )?;
    }

    // Verify required external pre-compiled libraries if declared
    if !resolved_profile.libraries.is_empty() {
        let profile_targets = expand_platforms_to_triples(&resolved_profile.platforms);
        for triple in &profile_targets {
            let triple_bin_dir = project_root.join("bin").join(triple);
            for library_name in &resolved_profile.libraries {
                if resolved_profile.natives.contains_key(library_name) {
                    continue;
                }
                if !check_precompiled_library_exists(&triple_bin_dir, library_name, triple) {
                    bail!(
                        "Profile '{}' requires pre-compiled library '{}' for target platform '{}', but no matching shared library was found in '{}'.",
                        resolved_profile.name,
                        library_name,
                        triple,
                        triple_bin_dir.display()
                    );
                }
            }
        }
    }

    println!("\n{}", crate::logging::stdout_section_header("Compilation"));

    for entry in &native_entries {
        let native_fp_path = entry.directory.join(".native_fingerprint.json");
        let native_stage_cache = cache_dir
            .join("native_stage")
            .join(&entry.name)
            .join(&entry.native_profile);
        let current_native_fp = compute_native_fingerprint(entry)?;
        let cache_hit = !args.force
            && native_stage_cache.is_dir()
            && load_json_fingerprint::<NativeFingerprint>(&native_fp_path)
                .is_some_and(|saved| saved == current_native_fp)
            && copy_cached_native_outputs(&native_stage_cache, &stage_bin_dir)?;

        if cache_hit {
            println!(
                "  native    up to date: '{}' ({})",
                entry.name, entry.native_profile
            );
            continue;
        }

        match entry.backend {
            NativeBackend::Cargo => {
                compile_cargo_native(entry, project_root, &cache_dir, &stage_bin_dir)?;
            }
            NativeBackend::Cmake => {
                compile_cmake_native(entry, project_root, &cache_dir, &stage_bin_dir)?;
            }
        }
        snapshot_native_stage_outputs(&stage_bin_dir, &native_stage_cache)?;
        save_json_fingerprint(&native_fp_path, &current_native_fp)?;
    }

    copy_project_tree_filtered(&project_root.join("bin"), &stage_bin_dir, true)?;
    copy_project_tree_filtered(&project_root.join("resources"), &stage_resources_dir, false)?;

    let mut resolved_profile = resolved_profile.clone();
    if args.docs {
        resolved_profile.docs = true;
    } else if args.no_docs {
        resolved_profile.docs = false;
    }
    stage_project_docs(
        project_root,
        &manifest_data.configuration,
        resolved_profile.docs,
        &stage_dir,
    )?;
    for flag in &args.flags {
        let trimmed = flag.trim();
        if !trimmed.is_empty() {
            resolved_profile.flags.insert(trimmed.to_string());
        }
    }
    let path_package_archives = resolve_and_lock_project_dependencies(
        project_root,
        &resolved_profile,
        args.pkg_dir.as_deref(),
    )?;
    let required_platforms = resolve_required_platform_ids(
        &resolved_profile,
        args.target.as_deref(),
        args.platform.as_deref(),
    );
    stage_dependency_native_libraries(
        &mut resolved_profile,
        args.pkg_dir.as_deref(),
        &path_package_archives,
        &stage_bin_dir,
        &required_platforms,
    )?;

    if let Some(ref kind_arg) = args.kind {
        let parsed_kind = solix_common::TargetKind::parse_str(kind_arg).ok_or_else(|| {
            anyhow::anyhow!("Invalid target kind '{kind_arg}': expected 'executable' or 'library'")
        })?;
        resolved_profile.apply_target_kind_defaults(parsed_kind);
    }
    if args.embed_ast {
        resolved_profile.embed_ast = true;
    } else if args.no_embed_ast {
        resolved_profile.embed_ast = false;
    }
    if args.strip_dead_code {
        resolved_profile.strip_dead_code = true;
    } else if args.no_strip_dead_code {
        resolved_profile.strip_dead_code = false;
    }
    if let Some(ref jit_arg) = args.jit {
        resolved_profile.jit_mode = solix_common::JitMode::parse_str(jit_arg).ok_or_else(|| {
            anyhow::anyhow!("Invalid JIT mode '{jit_arg}': expected 'off', 'tiered', or 'eager'")
        })?;
    }
    if let Some(ref thread_mode_arg) = args.thread_mode {
        resolved_profile.thread_mode = solix_common::ThreadMode::parse_str(thread_mode_arg)
            .ok_or_else(|| {
                anyhow::anyhow!("Invalid thread mode '{thread_mode_arg}': expected 'os' or 'fiber'")
            })?;
    }
    if let Some(ref heap_size_arg) = args.heap_size {
        let parsed = solix_common::parse_byte_size(heap_size_arg)
            .map_err(|reason| anyhow::anyhow!("Invalid heap size '{heap_size_arg}': {reason}"))?;
        if parsed == 0 {
            anyhow::bail!("Invalid heap size '{heap_size_arg}': must be greater than 0 bytes");
        }
        resolved_profile.heap_size = Some(parsed);
    }
    if let Some(rate_limit) = args.rate_limit {
        if rate_limit == 0 {
            anyhow::bail!("Invalid rate limit '0': must be greater than 0 ops/sec");
        }
        resolved_profile.rate_limit = Some(rate_limit);
    }
    if args.disasm {
        resolved_profile.emit_disassembly = true;
    }

    let path_archives_only: Vec<PathBuf> = path_package_archives
        .iter()
        .map(|(_, _, archive_path)| archive_path.clone())
        .collect();
    let out_slxb = stage_dir.join("binaries.slxb");
    compile_solix_project_sources(
        project_root,
        manifest_data,
        &resolved_profile,
        &stage_bin_dir,
        &out_slxb,
        args.pkg_dir.as_deref(),
        &path_archives_only,
    )?;

    let staged_slxasm = stage_dir.join("binaries.slxasm");
    let output_slxasm = profile_dir.join(format!("{}.slxasm", manifest_data.configuration.name));
    if resolved_profile.emit_disassembly && staged_slxasm.is_file() {
        fs::copy(&staged_slxasm, &output_slxasm)?;
    } else if output_slxasm.exists() {
        let _ = fs::remove_file(&output_slxasm);
    }
    if staged_slxasm.exists() {
        let _ = fs::remove_file(&staged_slxasm);
    }

    let (checksums, supported_platforms) = collect_native_checksums_and_platforms(&stage_bin_dir)?;
    if !checksums.is_empty() {
        let out_bytes = fs::read(&out_slxb).with_context(|| {
            format!(
                "Failed to read '{}' to embed native library checksums",
                out_slxb.display()
            )
        })?;
        let mut compiled_prog = solix_common::bytecode::BinaryProgram::from_bytes(&out_bytes)
            .map_err(|err| anyhow::anyhow!("Failed to decode '{}': {err}", out_slxb.display()))?;
        compiled_prog.native_library_checksums = checksums.clone();
        let rewritten_bytes = compiled_prog.try_to_bytes().map_err(|err| {
            anyhow::anyhow!("Failed to serialize '{}': {err}", out_slxb.display())
        })?;
        fs::write(&out_slxb, rewritten_bytes).with_context(|| {
            format!(
                "Failed to write updated native library checksums into '{}'",
                out_slxb.display()
            )
        })?;
    }
    let mut staged_manifest = manifest_data.clone();
    staged_manifest.extra_fields.clear();
    staged_manifest.native_library_checksums = checksums;
    staged_manifest.supported_platforms = supported_platforms;
    staged_manifest.dynamic_libraries = resolved_profile.dynamic_libraries.clone();

    // Emit a minimal packaged manifest containing only configuration, active profile runtime fields,
    // supported_platforms, and native_library_checksums.
    // Only record `entrypoint` when explicitly declared in the source manifest so that baked
    // `@EntryPoint` symbols (including those contributed by dependencies) are not shadowed by defaults.
    let explicit_manifest_entry = manifest_data
        .profiles
        .get(&resolved_profile.name)
        .and_then(|profile_cfg| profile_cfg.entrypoint.clone());
    let mut minimal_profiles = std::collections::BTreeMap::new();
    let packaged_profile = solix_common::project::ProfileConfig {
        entrypoint: explicit_manifest_entry,
        kind: Some(resolved_profile.kind),
        dependencies: resolved_profile.dependencies.clone(),
        dynamic_libraries: resolved_profile.dynamic_libraries.clone(),
        ..Default::default()
    };
    minimal_profiles.insert(resolved_profile.name.clone(), packaged_profile);
    staged_manifest.profiles = minimal_profiles;

    let staged_manifest_yaml = staged_manifest
        .to_yaml_string()
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    fs::write(stage_dir.join("manifest.yaml"), staged_manifest_yaml)?;

    let output_slxp = profile_dir.join(format!("{}.slxp", manifest_data.configuration.name));
    let output_slxarc = profile_dir.join(format!("{}.slxarc", manifest_data.configuration.name));
    if output_slxp.exists() {
        let _ = fs::remove_file(&output_slxp);
    }
    if output_slxarc.exists() {
        let _ = fs::remove_file(&output_slxarc);
    }
    let compression_method = if resolved_profile.name == "debug" || resolved_profile.name == "test"
    {
        zip::CompressionMethod::Stored
    } else {
        zip::CompressionMethod::Deflated
    };
    solix_common::project::SlxpPackage::pack_directory_with_compression(
        &stage_dir,
        &output_slxp,
        compression_method,
    )
    .map_err(|error| anyhow::anyhow!("{error}"))?;
    let _ = fs::copy(&output_slxp, &output_slxarc);

    if let Ok(final_fp) = compute_build_fingerprint(
        args,
        project_root,
        manifest_path,
        &pre_mutation_profile,
        &output_slxp,
    ) {
        let _ = save_json_fingerprint(&profile_dir.join(".build_fingerprint.json"), &final_fp);
    }

    if !resolved_profile.post_compile.is_empty() {
        println!(
            "\n{}",
            crate::logging::stdout_section_header(&format!(
                "Post-Compile Hooks ({})",
                resolved_profile.post_compile.len()
            ))
        );
        let post_env = build_hook_environment(
            project_root,
            &resolved_profile,
            solix_bin,
            &stage_dir,
            &cache_dir,
            Some(&output_slxarc),
        );
        run_hook_commands(
            &resolved_profile.post_compile,
            "post_compile",
            project_root,
            &post_env,
        )?;
    }

    println!();
    crate::logging::flush_console_report();

    let display_package_path = output_slxp
        .strip_prefix(project_root)
        .unwrap_or(&output_slxp);
    let package_bytes = fs::metadata(&output_slxp).map_or(0, |meta| meta.len());
    let package_size = if package_bytes >= 1024 * 1024 {
        format!("{:.2} MB", package_bytes as f64 / (1024.0 * 1024.0))
    } else if package_bytes >= 1024 {
        format!("{:.2} KB", package_bytes as f64 / 1024.0)
    } else {
        format!("{package_bytes} B")
    };
    println!("\n{}", crate::logging::stdout_section_header("Output"));
    println!("  package   {}", display_package_path.display());
    println!("  size      {package_size}");

    if args.install {
        crate::commands::pkg::install_package_artifact(
            &output_slxp,
            Some(project_root.to_path_buf()),
            args.force,
            Some(&resolved_profile.name),
            args.pkg_dir.as_deref(),
        )?;
    }

    Ok(())
}

fn build_hook_environment(
    project_root: &Path,
    resolved_profile: &ResolvedProfile,
    solix_bin: &Path,
    stage_dir: &Path,
    cache_dir: &Path,
    output_slxarc: Option<&Path>,
) -> Vec<(String, String)> {
    let mut env_pairs = vec![
        (
            "SOLIX_PROJECT_ROOT".to_string(),
            project_root.display().to_string(),
        ),
        ("SOLIX_PROFILE".to_string(), resolved_profile.name.clone()),
        ("SOLIX_BIN".to_string(), solix_bin.display().to_string()),
        (
            "SOLIX_STAGE_DIR".to_string(),
            stage_dir.display().to_string(),
        ),
        (
            "SOLIX_CACHE_DIR".to_string(),
            cache_dir.display().to_string(),
        ),
    ];
    if let Some(archive_path) = output_slxarc {
        env_pairs.push((
            "SOLIX_OUTPUT_SLXARC".to_string(),
            archive_path.display().to_string(),
        ));
    }
    env_pairs
}

#[cfg(windows)]
fn build_shell_hook_command(raw_command: &str) -> Command {
    use std::os::windows::process::CommandExt;
    let mut cmd = Command::new("cmd");
    // Use /S /C with raw_arg so Windows cmd.exe strips only the single outer quote pair
    // instead of having Rust's standard arg escaper backslash-escape embedded quotes.
    cmd.raw_arg("/S")
        .raw_arg("/C")
        .raw_arg(format!("\"{raw_command}\""));
    cmd
}

#[cfg(not(windows))]
fn build_shell_hook_command(raw_command: &str) -> Command {
    let mut cmd = Command::new("sh");
    cmd.args(["-c", raw_command]);
    cmd
}

fn run_hook_commands(
    commands: &[String],
    hook_name: &str,
    project_root: &Path,
    env_pairs: &[(String, String)],
) -> Result<()> {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;

    for raw_command in commands {
        let trimmed = raw_command.trim();
        if trimmed.is_empty() {
            continue;
        }
        println!("  $ {trimmed}");
        let mut command = build_shell_hook_command(trimmed);
        command
            .current_dir(project_root)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, value) in env_pairs {
            command.env(key, value);
        }
        let mut child = command
            .spawn()
            .with_context(|| format!("failed to spawn {hook_name} command '{trimmed}'"))?;

        let stderr_pipe = child.stderr.take();
        let stderr_handle = std::thread::spawn(move || {
            if let Some(stderr) = stderr_pipe {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    eprintln!("    {line}");
                }
            }
        });

        if let Some(stdout) = child.stdout.take() {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                println!("    {line}");
            }
        }

        let _ = stderr_handle.join();
        let status = child
            .wait()
            .with_context(|| format!("failed waiting for {hook_name} command '{trimmed}'"))?;
        if !status.success() {
            let code = status.code().unwrap_or(1);
            bail!("{hook_name} command '{trimmed}' exited with status {code}");
        }
    }
    Ok(())
}

fn discover_native_entries(
    project_root: &Path,
    resolved_profile: &ResolvedProfile,
    cli_target: Option<&str>,
    cli_platform: Option<&str>,
    is_yaml_manifest: bool,
) -> Result<Vec<ResolvedNativeEntry>> {
    let mut entries = Vec::new();
    let mut native_configs: BTreeMap<String, NativeTargetConfig> = resolved_profile.natives.clone();

    if native_configs.is_empty() && !is_yaml_manifest {
        let natives_root = project_root.join("natives");
        if natives_root.is_dir()
            && let Ok(read_dir) = fs::read_dir(&natives_root)
        {
            for dir_entry in read_dir.flatten() {
                let entry_path = dir_entry.path();
                if entry_path.is_dir()
                    && (entry_path.join("Cargo.toml").is_file()
                        || entry_path.join("CMakeLists.txt").is_file())
                    && let Some(dir_name) = entry_path.file_name().and_then(|name| name.to_str())
                {
                    native_configs.insert(dir_name.to_string(), NativeTargetConfig::default());
                }
            }
        }
    }

    for (native_name, native_cfg) in native_configs {
        let native_dir = match native_cfg.path {
            Some(ref rel_or_abs) => {
                let path_obj = PathBuf::from(rel_or_abs);
                if path_obj.is_absolute() {
                    path_obj
                } else {
                    project_root.join(path_obj)
                }
            }
            None => project_root.join("natives").join(&native_name),
        };

        if !native_dir.is_dir() {
            bail!(
                "Declared native project '{}' directory does not exist at '{}'",
                native_name,
                native_dir.display()
            );
        }

        let backend = detect_native_backend(&native_dir, &native_name)?;
        let native_profile = native_cfg
            .profile
            .clone()
            .unwrap_or_else(|| resolved_profile.name.clone());

        let target_triples = resolve_native_triples(
            native_cfg.platforms.as_deref(),
            &resolved_profile.platforms,
            cli_target,
            cli_platform,
        );

        let has_solix_native_feature = match backend {
            NativeBackend::Cargo => cargo_has_solix_native_feature(&native_dir.join("Cargo.toml")),
            NativeBackend::Cmake => false,
        };

        entries.push(ResolvedNativeEntry {
            name: native_name,
            directory: native_dir,
            backend,
            native_profile,
            target_triples,
            flags: native_cfg.flags,
            has_solix_native_feature,
            use_docker: native_cfg.docker.unwrap_or(true),
            docker_image: native_cfg.docker_image,
        });
    }

    Ok(entries)
}

fn detect_native_backend(native_dir: &Path, native_name: &str) -> Result<NativeBackend> {
    if native_dir.join("Cargo.toml").is_file() {
        Ok(NativeBackend::Cargo)
    } else if native_dir.join("CMakeLists.txt").is_file() {
        Ok(NativeBackend::Cmake)
    } else {
        bail!(
            "Cannot auto-detect native backend for '{}' at '{}': expected Cargo.toml or CMakeLists.txt",
            native_name,
            native_dir.display()
        )
    }
}

fn cargo_has_solix_native_feature(cargo_toml_path: &Path) -> bool {
    let Ok(raw_text) = fs::read_to_string(cargo_toml_path) else {
        return false;
    };
    let Ok(parsed_toml) = toml::from_str::<toml::Value>(&raw_text) else {
        return false;
    };
    parsed_toml
        .get("features")
        .and_then(|features| features.as_table())
        .is_some_and(|table| table.contains_key("solix-native"))
}

fn expand_comma_separated_targets(raw_targets: &str) -> Vec<String> {
    let mut resolved = Vec::new();
    for raw_token in raw_targets.split(',') {
        let trimmed = raw_token.trim();
        if trimmed.is_empty() {
            continue;
        }
        let target_triple = if trimmed.eq_ignore_ascii_case("host") {
            host_target_triple().to_string()
        } else {
            trimmed.to_string()
        };
        if !resolved.contains(&target_triple) {
            resolved.push(target_triple);
        }
    }
    resolved
}

fn expand_comma_separated_platform_tokens(raw_platforms: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    for raw_token in raw_platforms.split(',') {
        let trimmed = raw_token.trim();
        if !trimmed.is_empty() {
            tokens.push(trimmed.to_string());
        }
    }
    if tokens.is_empty() {
        return Vec::new();
    }
    expand_platforms_to_triples(&tokens)
}

/// Resolves target triples for a project profile given optional CLI overrides.
#[must_use]
pub fn resolve_native_triples_for_test(
    native_platforms: Option<&[String]>,
    profile_platforms: &[String],
    cli_target: Option<&str>,
    cli_platform: Option<&str>,
) -> Vec<String> {
    resolve_native_triples(
        native_platforms,
        profile_platforms,
        cli_target,
        cli_platform,
    )
}

fn resolve_native_triples(
    native_platforms: Option<&[String]>,
    profile_platforms: &[String],
    cli_target: Option<&str>,
    cli_platform: Option<&str>,
) -> Vec<String> {
    let env_target = std::env::var("SOLIX_TARGET_TRIPLE")
        .ok()
        .map(|val| val.trim().to_string())
        .filter(|val| !val.is_empty());
    if let Some(target_override) = cli_target.or(env_target.as_deref()) {
        let resolved_targets = expand_comma_separated_targets(target_override);
        if !resolved_targets.is_empty() {
            return resolved_targets;
        }
    }

    if native_platforms.is_some() {
        eprintln!(
            "[warning] 'natives.<name>.platforms' is deprecated and ignored. Native targets inherit directly from 'profiles.<profile>.platforms'."
        );
    }
    let chosen_platforms = profile_platforms;
    let all_triples = expand_platforms_to_triples(chosen_platforms);

    if let Some(platform_filter) = cli_platform {
        let platform_triples = expand_comma_separated_platform_tokens(platform_filter);
        let lower_tokens: Vec<String> = platform_filter
            .split(',')
            .map(|token_item| token_item.trim().to_ascii_lowercase())
            .filter(|token_item| !token_item.is_empty())
            .collect();
        let filtered: Vec<String> = all_triples
            .into_iter()
            .filter(|triple| {
                let triple_lower = triple.to_ascii_lowercase();
                platform_triples.contains(triple)
                    || lower_tokens
                        .iter()
                        .any(|token_item| triple_lower.contains(token_item))
            })
            .collect();
        if filtered.is_empty() {
            platform_triples
        } else {
            filtered
        }
    } else {
        all_triples
    }
}

/// Verifies that Docker is installed and the Docker daemon is reachable.
///
/// # Errors
/// Returns an actionable error if Docker is missing from PATH or if the Docker daemon is unreachable.
pub fn verify_docker_daemon_active() -> Result<String> {
    let docker_executable = find_executable("docker").ok_or_else(|| {
        anyhow::anyhow!(
            "[verify] Required build tool 'docker' was not found on PATH. Containerized native compilation mandates Docker."
        )
    })?;
    let mut version_command = crate::process::create_process_command(&docker_executable);
    let output = version_command
        .args(["version", "--format", "{{.Server.Version}}"])
        .env("PATH", build_search_path_env())
        .output()
        .with_context(|| format!("failed to execute '{}'", docker_executable.display()))?;
    if !output.status.success() {
        bail!(
            "Docker daemon is unreachable. Containerized compilation requires Docker. Please start the Docker daemon (e.g., `sudo systemctl start docker` or launch Docker Desktop) and retry."
        );
    }
    let server_version = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if server_version.is_empty() {
        bail!(
            "Docker daemon is unreachable. Containerized compilation requires Docker. Please start the Docker daemon (e.g., `sudo systemctl start docker` or launch Docker Desktop) and retry."
        );
    }
    Ok(format!(
        "Docker v{server_version} ({})",
        docker_executable.display()
    ))
}

fn is_apple_darwin_triple(triple: &str) -> bool {
    triple.ends_with("-apple-darwin")
}

fn osxcross_host_for_triple(triple: &str) -> Option<&'static str> {
    match triple {
        "x86_64-apple-darwin" => Some("x86_64-apple-darwin24.5"),
        "aarch64-apple-darwin" => Some("aarch64-apple-darwin24.5"),
        _ => None,
    }
}

fn cross_toml_custom_image(cargo_manifest: &Path, triple: &str) -> Option<String> {
    let cross_toml_path = cargo_manifest.parent()?.join("Cross.toml");
    let cross_toml_text = fs::read_to_string(cross_toml_path).ok()?;
    let parsed_toml: toml::Value = toml::from_str(&cross_toml_text).ok()?;
    let image_value = parsed_toml
        .get("target")?
        .get(triple)?
        .get("image")?
        .as_str()?
        .trim();
    if image_value.is_empty() {
        return None;
    }
    let unreachable_default = format!("ghcr.io/cross-rs/{triple}:edge");
    if image_value == unreachable_default {
        return None;
    }
    Some(image_value.to_string())
}

fn apple_darwin_uses_canonical_image(
    entry: &ResolvedNativeEntry,
    cargo_manifest: Option<&Path>,
    triple: &str,
) -> bool {
    if !is_apple_darwin_triple(triple) || entry.docker_image.is_some() {
        return false;
    }
    cargo_manifest
        .and_then(|manifest_path| cross_toml_custom_image(manifest_path, triple))
        .is_none_or(|configured| configured == APPLE_DARWIN_CROSS_IMAGE)
}

fn ensure_apple_darwin_docker_image(docker_executable: &Path) -> Result<()> {
    let format_arg = format!("{{{{index .Config.Labels \"{APPLE_DARWIN_IMAGE_SCHEMA_LABEL}\"}}}}");
    let mut inspect_command = crate::process::create_process_command(docker_executable);
    let inspect_output = inspect_command
        .args([
            "image",
            "inspect",
            APPLE_DARWIN_CROSS_IMAGE,
            "--format",
            &format_arg,
        ])
        .env("PATH", build_search_path_env())
        .output();

    if let Ok(output) = inspect_output
        && output.status.success()
        && String::from_utf8_lossy(&output.stdout).trim() == APPLE_DARWIN_IMAGE_SCHEMA_VERSION
    {
        return Ok(());
    }

    println!(
        "  [docker] Building canonical OSXCross container '{APPLE_DARWIN_CROSS_IMAGE}' for Apple Darwin targets..."
    );
    let context_dir = tempfile::tempdir()
        .context("failed to allocate temporary Docker build context for OSXCross image")?;
    fs::write(
        context_dir.path().join("Dockerfile"),
        APPLE_DARWIN_DOCKERFILE,
    )
    .context("failed to write OSXCross container Dockerfile")?;

    let mut build_command = crate::process::create_process_command(docker_executable);
    let build_status = build_command
        .args(["build", "-t", APPLE_DARWIN_CROSS_IMAGE])
        .arg(context_dir.path())
        .env("PATH", build_search_path_env())
        .status()
        .with_context(|| {
            format!("failed to invoke docker build for '{APPLE_DARWIN_CROSS_IMAGE}'")
        })?;
    if !build_status.success() {
        bail!(
            "Failed to build canonical OSXCross container image '{APPLE_DARWIN_CROSS_IMAGE}'. Ensure Docker can pull 'ghcr.io/crazy-max/osxcross:15.5-ubuntu' and 'ghcr.io/cross-rs/x86_64-unknown-linux-gnu:edge'."
        );
    }
    Ok(())
}

/// Returns OSXCross compiler, linker, and CMake toolchain environment variables for Darwin triples.
#[must_use]
pub fn osxcross_cargo_env_vars(triple: &str) -> Vec<(String, String)> {
    let Some(osxcross_host) = osxcross_host_for_triple(triple) else {
        return Vec::new();
    };
    let underscored = triple.replace('-', "_");
    let upper_underscored = underscored.to_ascii_uppercase();
    let clang_binary = format!("{osxcross_host}-clang");
    let clangxx_binary = format!("{osxcross_host}-clang++");
    let archiver_binary = format!("{osxcross_host}-ar");
    let ranlib_binary = format!("{osxcross_host}-ranlib");
    vec![
        ("OSXCROSS_HOST".to_string(), osxcross_host.to_string()),
        (
            format!("CMAKE_TOOLCHAIN_FILE_{underscored}"),
            APPLE_DARWIN_OSXCROSS_TOOLCHAIN_CMAKE.to_string(),
        ),
        (
            "MACOSX_DEPLOYMENT_TARGET".to_string(),
            APPLE_DARWIN_DEPLOYMENT_TARGET.to_string(),
        ),
        (
            "CMAKE_OSX_DEPLOYMENT_TARGET".to_string(),
            APPLE_DARWIN_DEPLOYMENT_TARGET.to_string(),
        ),
        (format!("CC_{underscored}"), clang_binary.clone()),
        (format!("CXX_{underscored}"), clangxx_binary),
        (format!("AR_{underscored}"), archiver_binary.clone()),
        (format!("RANLIB_{underscored}"), ranlib_binary),
        (
            format!("CARGO_TARGET_{upper_underscored}_LINKER"),
            clang_binary,
        ),
        (
            format!("CARGO_TARGET_{upper_underscored}_AR"),
            archiver_binary,
        ),
    ]
}

fn merge_passthrough_env_entries(root_table: &mut toml::Table, required_keys: &[String]) {
    let build_value = root_table
        .entry("build")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if !build_value.is_table() {
        *build_value = toml::Value::Table(toml::Table::new());
    }
    let Some(build_table) = build_value.as_table_mut() else {
        return;
    };

    let env_value = build_table
        .entry("env")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if !env_value.is_table() {
        *env_value = toml::Value::Table(toml::Table::new());
    }
    let Some(env_table) = env_value.as_table_mut() else {
        return;
    };

    let passthrough_value = env_table
        .entry("passthrough")
        .or_insert_with(|| toml::Value::Array(Vec::new()));
    if !passthrough_value.is_array() {
        *passthrough_value = toml::Value::Array(Vec::new());
    }
    let Some(passthrough_array) = passthrough_value.as_array_mut() else {
        return;
    };

    for required_key in required_keys {
        let already_present = passthrough_array
            .iter()
            .any(|item| item.as_str() == Some(required_key.as_str()));
        if !already_present {
            passthrough_array.push(toml::Value::String(required_key.clone()));
        }
    }
}

/// Generates or merges a `Cross.toml` configuration for container cross-compilation.
///
/// For any native Cargo target triple, produces a merged `Cross.toml` inside `output_dir`
/// wiring `[target.<triple>].image` (to `cross_image_for_triple(triple)` or custom overrides)
/// and `[build.env].passthrough` (including `SOLIX_NATIVE_BUILD` and OSXCross compiler/linker
/// variables for Darwin targets) while preserving user settings and custom target image overrides.
///
/// # Errors
/// Returns an error if an existing `Cross.toml` fails to parse or writing the merged config fails.
pub fn prepare_effective_cross_config(
    existing_cross_toml: Option<&Path>,
    output_dir: &Path,
    entry_name: &str,
    triple: &str,
    explicit_docker_image: Option<&str>,
) -> Result<Option<PathBuf>> {
    let existing_file = existing_cross_toml.filter(|candidate| candidate.is_file());
    let is_darwin = is_apple_darwin_triple(triple);

    let mut root_table = match existing_file {
        Some(path_ref) => {
            let raw_text = fs::read_to_string(path_ref).with_context(|| {
                format!("failed to read Cross.toml at '{}'", path_ref.display())
            })?;
            toml::from_str::<toml::Table>(&raw_text).with_context(|| {
                format!("failed to parse Cross.toml at '{}'", path_ref.display())
            })?
        }
        None => toml::Table::new(),
    };

    let target_section = root_table
        .entry("target")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if !target_section.is_table() {
        *target_section = toml::Value::Table(toml::Table::new());
    }
    if let Some(target_map) = target_section.as_table_mut() {
        let triple_entry = target_map
            .entry(triple)
            .or_insert_with(|| toml::Value::Table(toml::Table::new()));
        if !triple_entry.is_table() {
            *triple_entry = toml::Value::Table(toml::Table::new());
        }
        if let Some(triple_table) = triple_entry.as_table_mut() {
            if let Some(custom_image) = explicit_docker_image {
                triple_table.insert(
                    "image".to_string(),
                    toml::Value::String(custom_image.to_string()),
                );
            } else {
                let unreachable_darwin_default = format!("ghcr.io/cross-rs/{triple}:edge");
                let existing_image = triple_table
                    .get("image")
                    .and_then(|val| val.as_str())
                    .map(str::trim)
                    .filter(|img| !img.is_empty());
                let should_populate_canonical = match existing_image {
                    None => true,
                    Some(img) if is_darwin => img == unreachable_darwin_default,
                    Some(_) => false,
                };
                if should_populate_canonical {
                    triple_table.insert(
                        "image".to_string(),
                        toml::Value::String(cross_image_for_triple(triple)),
                    );
                }
            }
        }
    }

    let mut required_passthrough = vec!["SOLIX_NATIVE_BUILD".to_string()];
    for (env_key, _) in osxcross_cargo_env_vars(triple) {
        required_passthrough.push(env_key);
    }
    merge_passthrough_env_entries(&mut root_table, &required_passthrough);

    fs::create_dir_all(output_dir).with_context(|| {
        format!(
            "failed to create cross config cache directory '{}'",
            output_dir.display()
        )
    })?;
    let sanitized_name: String = entry_name
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    let generated_path = output_dir.join(format!("Cross.{sanitized_name}.{triple}.toml"));
    let serialized =
        toml::to_string_pretty(&root_table).context("failed to serialize effective Cross.toml")?;
    fs::write(&generated_path, serialized).with_context(|| {
        format!(
            "failed to write effective Cross.toml to '{}'",
            generated_path.display()
        )
    })?;
    Ok(Some(generated_path))
}

fn verify_build_environment(
    native_entries: &[ResolvedNativeEntry],
    resolved_profile: &ResolvedProfile,
) -> Result<()> {
    if native_entries.is_empty() {
        println!("  verify    environment ok (pure solix, universal)");
        return Ok(());
    }

    println!("  verify    environment [{}]", resolved_profile.name);
    let docker_version = verify_docker_daemon_active()?;
    println!("  docker    {docker_version} (daemon active)");

    for entry in native_entries {
        println!(
            "  native    {} ({}) targets: {}",
            entry.name,
            entry.backend.label(),
            entry.target_triples.join(", ")
        );
        for triple in &entry.target_triples {
            let cargo_manifest =
                (entry.backend == NativeBackend::Cargo).then(|| entry.directory.join("Cargo.toml"));
            let target_container_label = if let Some(ref custom_image) = entry.docker_image {
                custom_image.clone()
            } else if entry.backend == NativeBackend::Cargo {
                cargo_manifest
                    .as_deref()
                    .and_then(|manifest_path| cross_toml_custom_image(manifest_path, triple))
                    .unwrap_or_else(|| cross_image_for_triple(triple))
            } else {
                dockcross_image_for_triple(triple)
                    .map_or_else(|| "custom Docker image".to_string(), str::to_string)
            };

            if entry.backend == NativeBackend::Cargo {
                let cross_exe = find_executable("cross").ok_or_else(|| {
                    anyhow::anyhow!(
                        "Cargo native containerized compilation mandates 'cross' (cross-rs). Please install cross (e.g. `cargo install cross --git https://github.com/cross-rs/cross --tag v0.2.5` or download from https://github.com/cross-rs/cross/releases) and ensure it is on PATH."
                    )
                })?;
                println!(
                    "  cross     {} ({triple} via '{target_container_label}')",
                    cross_exe.display()
                );
            } else {
                println!("  docker    {docker_version} ({triple} via '{target_container_label}')");
            }
        }
    }

    Ok(())
}

fn build_search_path_env() -> std::ffi::OsString {
    let existing = std::env::var_os("PATH").unwrap_or_default();
    let Some(home_dir) = dirs_home() else {
        return existing;
    };
    let cargo_bin = home_dir.join(".cargo").join("bin");
    let mut paths: Vec<PathBuf> = std::env::split_paths(&existing).collect();
    if cargo_bin.is_dir() && !paths.iter().any(|item| item == &cargo_bin) {
        paths.insert(0, cargo_bin);
    }
    std::env::join_paths(paths).unwrap_or(existing)
}

fn dirs_home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn find_executable(tool_name: &str) -> Option<PathBuf> {
    let search_path = build_search_path_env();
    crate::process::find_executable_in_search_paths(tool_name, &search_path)
}

/// Selects the native Cargo build strategy for the given target triple.
///
/// Containerized Docker compilation (`Docker`) is mandated across all supported desktop targets
/// (Linux, Windows, and Apple Darwin via OSXCross).
///
/// # Errors
/// Returns `Ok(CargoBuildStrategy::Docker)` unconditionally.
pub fn select_cargo_strategy(
    _target_triple: &str,
    _host_triple: &str,
    _is_docker: bool,
) -> Result<CargoBuildStrategy> {
    Ok(CargoBuildStrategy::Docker)
}

#[must_use]
pub fn resolve_cargo_target_cache_dir(cache_dir: &Path, is_docker: bool) -> PathBuf {
    if is_docker {
        cache_dir.join("cargo-docker")
    } else {
        cache_dir.join("cargo")
    }
}

#[must_use]
pub fn resolve_cmake_target_cache_dir(
    cache_dir: &Path,
    native_name: &str,
    profile_name: &str,
    target_triple: &str,
    is_docker: bool,
) -> PathBuf {
    let cache_subdir = if is_docker { "cmake-docker" } else { "cmake" };
    cache_dir
        .join(cache_subdir)
        .join(native_name)
        .join(profile_name)
        .join(target_triple)
}

fn compile_cargo_native(
    entry: &ResolvedNativeEntry,
    project_root: &Path,
    cache_dir: &Path,
    stage_bin_dir: &Path,
) -> Result<()> {
    let cargo_manifest = entry.directory.join("Cargo.toml");
    let is_release = entry.native_profile.eq_ignore_ascii_case("release");
    let profile_subdir = if is_release { "release" } else { "debug" };
    let search_path = build_search_path_env();
    let flags_specify_features = entry.flags.iter().any(|flag| {
        flag == "--features" || flag.starts_with("--features=") || flag == "--all-features"
    });

    let ffi_rust_source_dir = resolve_ffi_rust_source_dir(project_root);
    let uses_git_solix_ffi = cargo_uses_git_solix_ffi(&cargo_manifest);
    let cargo_target_dir = resolve_cargo_target_cache_dir(cache_dir, true).join(&entry.name);
    let cross_config_cache_dir = cache_dir.join("cross");
    let native_crate_dir = cargo_manifest.parent().unwrap_or(project_root);
    let existing_cross_toml = native_crate_dir.join("Cross.toml");

    for triple in &entry.target_triples {
        if apple_darwin_uses_canonical_image(entry, Some(&cargo_manifest), triple) {
            let docker_executable = find_executable("docker").ok_or_else(|| {
                anyhow::anyhow!(
                    "[verify] Required build tool 'docker' was not found on PATH. Containerized native compilation mandates Docker."
                )
            })?;
            ensure_apple_darwin_docker_image(&docker_executable)?;
        }

        println!(
            "  [cargo] Building '{}' ({}, target: {}, strategy: Docker)...",
            entry.name, entry.native_profile, triple
        );

        let cross_executable = find_executable("cross").ok_or_else(|| {
            anyhow::anyhow!(
                "Cargo native containerized compilation for '{triple}' mandates 'cross'. Please install cross (e.g. `cargo install cross --git https://github.com/cross-rs/cross --tag v0.2.5` or download from https://github.com/cross-rs/cross/releases) and ensure it is on PATH."
            )
        })?;
        let mut command = crate::process::create_process_command(&cross_executable);
        command.arg("build");
        command
            .arg("--manifest-path")
            .arg(&cargo_manifest)
            .arg("--target-dir")
            .arg(&cargo_target_dir);

        if let Some(effective_cross_config) = prepare_effective_cross_config(
            Some(&existing_cross_toml),
            &cross_config_cache_dir,
            &entry.name,
            triple,
            entry.docker_image.as_deref(),
        )? {
            command.env("CROSS_CONFIG", &effective_cross_config);
        }

        if let Some(ref rust_ffi_dir) = ffi_rust_source_dir {
            let existing_container_opts = std::env::var("CROSS_CONTAINER_OPTS").unwrap_or_default();
            let mount_flag = format!("-v {}:{}", rust_ffi_dir.display(), rust_ffi_dir.display());
            let combined_opts = if existing_container_opts.is_empty() {
                mount_flag
            } else {
                format!("{existing_container_opts} {mount_flag}")
            };
            command.env("CROSS_CONTAINER_OPTS", combined_opts);
        }

        for (env_key, env_value) in osxcross_cargo_env_vars(triple) {
            command.env(env_key, env_value);
        }

        if is_release {
            command.arg("--release");
            if !is_apple_darwin_triple(triple) {
                command.env("CARGO_PROFILE_RELEASE_STRIP", "symbols");
            }
        }
        if entry.has_solix_native_feature && !flags_specify_features {
            command.args(["--features", "solix-native"]);
        }
        command.env("SOLIX_NATIVE_BUILD", "1");
        if uses_git_solix_ffi && let Some(ref rust_ffi_dir) = ffi_rust_source_dir {
            let patch_path = cmake_path_string(rust_ffi_dir);
            command.arg("--config").arg(format!(
                "patch.\"https://github.com/Jehudme/solix-language.git\".solix-ffi.path=\"{patch_path}\""
            ));
        }
        command.args(["--target", triple]);
        for flag in &entry.flags {
            command.arg(flag);
        }

        command
            .current_dir(project_root)
            .env("PATH", &search_path)
            .env("SOLIX_NATIVE_BUILD", "1")
            .env("CARGO_TARGET_DIR", &cargo_target_dir);

        let status = command.status().with_context(|| {
            format!("failed to invoke cargo for native project '{}'", entry.name)
        })?;
        if !status.success() {
            bail!(
                "Cargo native build failed for '{}' (target: '{triple}')",
                entry.name
            );
        }

        let emitted_dir = cargo_target_dir.join(triple).join(profile_subdir);
        let stage_triple_dir = stage_bin_dir.join(triple);
        let staged_count = copy_shared_libs_flat(&emitted_dir, &stage_triple_dir)?;
        if staged_count == 0 {
            bail!(
                "Cargo build succeeded for '{}' ({triple}) but emitted no shared library (.so/.dll/.dylib) in '{}'",
                entry.name,
                emitted_dir.display()
            );
        }
    }
    Ok(())
}

fn cmake_path_string(path: &Path) -> String {
    let raw = path.display().to_string();
    let stripped = if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(drive) = raw.strip_prefix(r"\\?\") {
        drive.to_string()
    } else {
        raw
    };
    stripped.replace('\\', "/")
}

fn resolve_local_ffi_subdir(
    project_root: &Path,
    env_var: &str,
    subdir: &str,
    marker_file: &str,
) -> Option<PathBuf> {
    if let Ok(explicit_dir) = std::env::var(env_var) {
        let candidate = PathBuf::from(explicit_dir);
        if candidate.join(marker_file).is_file() {
            return Some(candidate);
        }
    }

    let mut search_roots = Vec::new();
    search_roots.push(project_root.to_path_buf());
    if let Ok(exe_path) = std::env::current_exe() {
        search_roots.push(exe_path);
    }
    search_roots.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));

    for start_path in search_roots {
        let mut cursor = Some(start_path.as_path());
        while let Some(current_dir) = cursor {
            let ffi_sub = current_dir.join("ffi").join(subdir);
            if ffi_sub.join(marker_file).is_file() {
                return Some(ffi_sub);
            }
            cursor = current_dir.parent();
        }
    }
    None
}

fn resolve_ffi_c_source_dir(project_root: &Path) -> Option<PathBuf> {
    resolve_local_ffi_subdir(project_root, "SOLIX_FFI_SOURCE_DIR", "c", "CMakeLists.txt")
}

fn resolve_ffi_rust_source_dir(project_root: &Path) -> Option<PathBuf> {
    if let Ok(explicit_dir) = std::env::var("SOLIX_FFI_RUST_DIR") {
        let candidate = PathBuf::from(explicit_dir);
        if candidate.join("Cargo.toml").is_file() {
            return Some(candidate);
        }
    }

    let mut search_roots = Vec::new();
    search_roots.push(project_root.to_path_buf());
    if let Ok(exe_path) = std::env::current_exe() {
        search_roots.push(exe_path);
    }
    search_roots.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));

    for start_path in search_roots {
        let mut cursor = Some(start_path.as_path());
        while let Some(current_dir) = cursor {
            let crates_ffi = current_dir.join("crates").join("solix-ffi");
            if crates_ffi.join("Cargo.toml").is_file() {
                return Some(crates_ffi);
            }
            let legacy_ffi = current_dir.join("ffi").join("rust");
            if legacy_ffi.join("Cargo.toml").is_file() {
                return Some(legacy_ffi);
            }
            cursor = current_dir.parent();
        }
    }
    None
}

fn cargo_uses_git_solix_ffi(cargo_manifest_path: &Path) -> bool {
    let Ok(raw_text) = fs::read_to_string(cargo_manifest_path) else {
        return false;
    };
    raw_text.contains("solix-ffi") && raw_text.contains("github.com/Jehudme/solix-language")
}

fn cmake_target_descriptor(triple: &str) -> Option<(&'static str, &'static str, &'static str)> {
    match triple {
        "x86_64-unknown-linux-gnu" => Some(("Linux", "x86_64", "x86_64-linux-gnu.2.28")),
        "aarch64-unknown-linux-gnu" => Some(("Linux", "aarch64", "aarch64-linux-gnu.2.28")),
        "x86_64-pc-windows-gnu" | "x86_64-pc-windows-msvc" => {
            Some(("Windows", "x86_64", "x86_64-windows-gnu"))
        }
        "x86_64-apple-darwin" => Some(("Darwin", "x86_64", "x86_64-macos")),
        "aarch64-apple-darwin" => Some(("Darwin", "arm64", "aarch64-macos")),
        _ => None,
    }
}

pub fn write_zig_toolchain_file_for_test(
    toolchain_dir: &Path,
    triple: &str,
    zig_exe: &Path,
) -> Result<PathBuf> {
    write_zig_toolchain_file(toolchain_dir, triple, zig_exe)
}

fn write_zig_toolchain_file(toolchain_dir: &Path, triple: &str, zig_exe: &Path) -> Result<PathBuf> {
    let Some((system_name, processor_name, zig_target)) = cmake_target_descriptor(triple) else {
        bail!("Unsupported CMake cross-compilation target triple '{triple}'");
    };

    fs::create_dir_all(toolchain_dir)?;
    let bin_dir = toolchain_dir.join("bin");
    fs::create_dir_all(&bin_dir)?;

    let zig_path_str = zig_exe.display().to_string().replace('\\', "/");
    let wrapper_ext = if cfg!(windows) { ".cmd" } else { "" };

    let cc_wrapper = bin_dir.join(format!("zig-cc-{triple}{wrapper_ext}"));
    let cxx_wrapper = bin_dir.join(format!("zig-cxx-{triple}{wrapper_ext}"));
    let ar_wrapper = bin_dir.join(format!("zig-ar{wrapper_ext}"));
    let ranlib_wrapper = bin_dir.join(format!("zig-ranlib{wrapper_ext}"));

    if cfg!(windows) {
        fs::write(
            &cc_wrapper,
            format!(
                "@echo off\r\n\"{}\" cc -target {zig_target} %*\r\n",
                zig_exe.display()
            ),
        )?;
        fs::write(
            &cxx_wrapper,
            format!(
                "@echo off\r\n\"{}\" c++ -target {zig_target} %*\r\n",
                zig_exe.display()
            ),
        )?;
        fs::write(
            &ar_wrapper,
            format!("@echo off\r\n\"{}\" ar %*\r\n", zig_exe.display()),
        )?;
        fs::write(
            &ranlib_wrapper,
            format!("@echo off\r\n\"{}\" ranlib %*\r\n", zig_exe.display()),
        )?;
    } else {
        write_executable_script(
            &cc_wrapper,
            &format!("#!/bin/sh\nexec \"{zig_path_str}\" cc -target {zig_target} \"$@\"\n"),
        )?;
        write_executable_script(
            &cxx_wrapper,
            &format!("#!/bin/sh\nexec \"{zig_path_str}\" c++ -target {zig_target} \"$@\"\n"),
        )?;
        write_executable_script(
            &ar_wrapper,
            &format!("#!/bin/sh\nexec \"{zig_path_str}\" ar \"$@\"\n"),
        )?;
        write_executable_script(
            &ranlib_wrapper,
            &format!("#!/bin/sh\nexec \"{zig_path_str}\" ranlib \"$@\"\n"),
        )?;
    }

    let cmake_toolchain_path = toolchain_dir.join(format!("toolchain-{triple}.cmake"));
    let host_matches_target = triple == host_target_triple();
    let find_mode = if host_matches_target { "BOTH" } else { "ONLY" };

    let darwin_extra = if system_name == "Darwin" {
        "set(CMAKE_OSX_DEPLOYMENT_TARGET \"11.0\")\nset(CMAKE_INSTALL_RPATH \"@loader_path\")\n"
    } else if system_name == "Linux" {
        "set(CMAKE_INSTALL_RPATH \"$ORIGIN\")\n"
    } else {
        ""
    };

    let root_path_setting = if host_matches_target {
        String::new()
    } else {
        "set(CMAKE_FIND_ROOT_PATH \"/__solix_no_sysroot__\")\n".to_string()
    };

    let toolchain_content = format!(
        "set(CMAKE_SYSTEM_NAME {system_name})\n\
         set(CMAKE_SYSTEM_PROCESSOR {processor_name})\n\
         set(CMAKE_C_COMPILER \"{}\")\n\
         set(CMAKE_CXX_COMPILER \"{}\")\n\
         set(CMAKE_AR \"{}\")\n\
         set(CMAKE_RANLIB \"{}\")\n\
         {darwin_extra}\
         set(CMAKE_BUILD_WITH_INSTALL_RPATH ON)\n\
         {root_path_setting}\
         set(CMAKE_FIND_ROOT_PATH_MODE_PROGRAM NEVER)\n\
         set(CMAKE_FIND_ROOT_PATH_MODE_LIBRARY {find_mode})\n\
         set(CMAKE_FIND_ROOT_PATH_MODE_INCLUDE {find_mode})\n\
         set(CMAKE_FIND_ROOT_PATH_MODE_PACKAGE {find_mode})\n",
        cc_wrapper.display().to_string().replace('\\', "/"),
        cxx_wrapper.display().to_string().replace('\\', "/"),
        ar_wrapper.display().to_string().replace('\\', "/"),
        ranlib_wrapper.display().to_string().replace('\\', "/"),
    );
    fs::write(&cmake_toolchain_path, toolchain_content)?;
    Ok(cmake_toolchain_path)
}

#[cfg(unix)]
fn write_executable_script(script_path: &Path, body: &str) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::write(script_path, body)?;
    let mut perms = fs::metadata(script_path)?.permissions();
    perms.set_mode(0o755);
    fs::set_permissions(script_path, perms)?;
    Ok(())
}

#[cfg(not(unix))]
fn write_executable_script(script_path: &Path, body: &str) -> Result<()> {
    fs::write(script_path, body)?;
    Ok(())
}

fn build_cmake_docker_command(
    docker_executable: &Path,
    project_root: &Path,
    entry: &ResolvedNativeEntry,
    ffi_c_source_dir: Option<&Path>,
    triple: &str,
    container_image: &str,
) -> Command {
    let entry_dir_in_container = entry
        .directory
        .strip_prefix(project_root)
        .map(|relative_path| PathBuf::from("/work").join(relative_path))
        .unwrap_or_else(|_| entry.directory.clone());

    let mut command = crate::process::create_process_command(docker_executable);
    command.args(["run", "--rm"]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let Ok(metadata) = project_root.metadata() {
            let user_id = metadata.uid();
            let group_id = metadata.gid();
            command.args(["-u", &format!("{user_id}:{group_id}")]);
        }
    }
    command
        .arg("-v")
        .arg(format!("{}:/work", project_root.display()));
    if !entry.directory.starts_with(project_root) {
        command.arg("-v").arg(format!(
            "{}:{}",
            entry.directory.display(),
            entry_dir_in_container.display()
        ));
    }
    if let Some(local_ffi_dir) = ffi_c_source_dir {
        if let Ok(relative_ffi) = local_ffi_dir.strip_prefix(project_root) {
            command.args([
                "-e",
                &format!("SOLIX_FFI_SOURCE_DIR=/work/{}", relative_ffi.display()),
            ]);
        } else {
            command
                .arg("-v")
                .arg(format!("{}:/ffi_c:ro", local_ffi_dir.display()));
            command.args(["-e", "SOLIX_FFI_SOURCE_DIR=/ffi_c"]);
        }
    }
    if let Some(osxcross_host) = osxcross_host_for_triple(triple) {
        command.args(["-e", &format!("OSXCROSS_HOST={osxcross_host}")]);
        command.args([
            "-e",
            &format!("MACOSX_DEPLOYMENT_TARGET={APPLE_DARWIN_DEPLOYMENT_TARGET}"),
        ]);
    }
    command.args(["-w", "/work"]);
    command.arg(container_image);
    command
}

fn compile_cmake_native(
    entry: &ResolvedNativeEntry,
    project_root: &Path,
    cache_dir: &Path,
    stage_bin_dir: &Path,
) -> Result<()> {
    let is_release = entry.native_profile.eq_ignore_ascii_case("release");
    let cmake_build_type = if is_release { "Release" } else { "Debug" };
    let ffi_c_source_dir = resolve_ffi_c_source_dir(project_root);
    let host_triple = host_target_triple();

    let needs_docker = entry
        .target_triples
        .iter()
        .any(|triple| entry.use_docker || triple != host_triple);
    let docker_executable = if needs_docker {
        Some(find_executable("docker").ok_or_else(|| {
            anyhow::anyhow!(
                "[verify] Required build tool 'docker' was not found on PATH. Containerized native compilation mandates Docker."
            )
        })?)
    } else {
        None
    };

    for triple in &entry.target_triples {
        let use_host_cmake = !entry.use_docker && triple == host_triple;
        let cmake_build_dir = resolve_cmake_target_cache_dir(
            cache_dir,
            &entry.name,
            &entry.native_profile,
            triple,
            !use_host_cmake,
        );
        let stage_triple_dir = stage_bin_dir.join(triple);
        let archive_cache_dir = cache_dir.join("archives").join(&entry.name).join(triple);
        fs::create_dir_all(&cmake_build_dir)?;
        fs::create_dir_all(&stage_triple_dir)?;
        fs::create_dir_all(&archive_cache_dir)?;

        if use_host_cmake {
            println!(
                "  [cmake] Building '{}' ({cmake_build_type}, target: {triple} on host)...",
                entry.name
            );
            let cmake_executable = find_executable("cmake").ok_or_else(|| {
                anyhow::anyhow!(
                    "[verify] Required build tool 'cmake' was not found on PATH for host CMake native compilation."
                )
            })?;
            let stage_triple_cmake = cmake_path_string(&stage_triple_dir);
            let archive_cache_cmake = cmake_path_string(&archive_cache_dir);
            let mut configure_command = crate::process::create_process_command(&cmake_executable);
            configure_command.args(["-S"]);
            configure_command.arg(cmake_path_string(&entry.directory));
            configure_command.args(["-B"]);
            configure_command.arg(cmake_path_string(&cmake_build_dir));
            configure_command.arg(format!("-DCMAKE_BUILD_TYPE={cmake_build_type}"));
            configure_command.arg("-DSOLIX_NATIVE_BUILD=ON");
            configure_command.arg("-DBUILD_SHARED_LIBS=ON");
            configure_command.arg("-DCMAKE_POSITION_INDEPENDENT_CODE=ON");
            configure_command.arg("-DBUILD_TESTING=OFF");
            configure_command.arg(format!(
                "-DCMAKE_LIBRARY_OUTPUT_DIRECTORY={stage_triple_cmake}"
            ));
            configure_command.arg(format!(
                "-DCMAKE_LIBRARY_OUTPUT_DIRECTORY_RELEASE={stage_triple_cmake}"
            ));
            configure_command.arg(format!(
                "-DCMAKE_LIBRARY_OUTPUT_DIRECTORY_DEBUG={stage_triple_cmake}"
            ));
            configure_command.arg(format!(
                "-DCMAKE_RUNTIME_OUTPUT_DIRECTORY={stage_triple_cmake}"
            ));
            configure_command.arg(format!(
                "-DCMAKE_RUNTIME_OUTPUT_DIRECTORY_RELEASE={stage_triple_cmake}"
            ));
            configure_command.arg(format!(
                "-DCMAKE_RUNTIME_OUTPUT_DIRECTORY_DEBUG={stage_triple_cmake}"
            ));
            configure_command.arg(format!(
                "-DCMAKE_ARCHIVE_OUTPUT_DIRECTORY={archive_cache_cmake}"
            ));
            for flag in &entry.flags {
                configure_command.arg(flag);
            }
            if let Some(ref local_ffi_dir) = ffi_c_source_dir {
                configure_command.env("SOLIX_FFI_SOURCE_DIR", local_ffi_dir);
            }
            let configure_status = configure_command.status().with_context(|| {
                format!("failed to configure host CMake project '{}'", entry.name)
            })?;
            if !configure_status.success() {
                bail!(
                    "Host CMake configure failed for '{}' (target: '{triple}')",
                    entry.name
                );
            }

            let mut build_command = crate::process::create_process_command(&cmake_executable);
            build_command.args([
                "--build",
                &cmake_path_string(&cmake_build_dir),
                "--config",
                cmake_build_type,
                "--parallel",
            ]);
            if let Some(ref local_ffi_dir) = ffi_c_source_dir {
                build_command.env("SOLIX_FFI_SOURCE_DIR", local_ffi_dir);
            }
            let build_status = build_command
                .status()
                .with_context(|| format!("failed to build host CMake project '{}'", entry.name))?;
            if !build_status.success() {
                bail!(
                    "Host CMake build failed for '{}' (target: '{triple}')",
                    entry.name
                );
            }

            copy_shared_libs_recursive(&cmake_build_dir, &stage_triple_dir)?;
            let staged_count = count_shared_libs_in_dir(&stage_triple_dir);
            if staged_count == 0 {
                bail!(
                    "Host CMake build succeeded for '{}' ({triple}) but emitted no shared library (.so/.dll/.dylib)",
                    entry.name
                );
            }
            continue;
        }

        let docker_executable = docker_executable.as_ref().ok_or_else(|| {
            anyhow::anyhow!("Docker executable missing for containerized CMake build")
        })?;
        if apple_darwin_uses_canonical_image(entry, None, triple) {
            ensure_apple_darwin_docker_image(docker_executable)?;
        }

        let stage_triple_dir = stage_bin_dir.join(triple);
        let archive_cache_dir = cache_dir.join("archives").join(&entry.name).join(triple);

        println!(
            "  [cmake] Building '{}' ({cmake_build_type}, target: {triple} via Docker container)...",
            entry.name
        );

        let container_image = entry
            .docker_image
            .clone()
            .or_else(|| dockcross_image_for_triple(triple).map(str::to_string))
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "No default container image known for target '{triple}'. Please specify 'docker_image: <image>' in manifest.yaml"
                )
            })?;

        let entry_dir_in_container = entry
            .directory
            .strip_prefix(project_root)
            .map(|relative_path| PathBuf::from("/work").join(relative_path))
            .unwrap_or_else(|_| entry.directory.clone());
        let build_dir_in_container = cmake_build_dir
            .strip_prefix(project_root)
            .map(|relative_path| PathBuf::from("/work").join(relative_path))
            .unwrap_or_else(|_| cmake_build_dir.clone());
        let stage_triple_in_container = stage_triple_dir
            .strip_prefix(project_root)
            .map(|relative_path| PathBuf::from("/work").join(relative_path))
            .unwrap_or_else(|_| stage_triple_dir.clone());
        let archive_cache_in_container = archive_cache_dir
            .strip_prefix(project_root)
            .map(|relative_path| PathBuf::from("/work").join(relative_path))
            .unwrap_or_else(|_| archive_cache_dir.clone());

        let stage_triple_cmake = cmake_path_string(&stage_triple_in_container);
        let archive_cache_cmake = cmake_path_string(&archive_cache_in_container);
        let mut configure_command = build_cmake_docker_command(
            docker_executable,
            project_root,
            entry,
            ffi_c_source_dir.as_deref(),
            triple,
            &container_image,
        );
        configure_command.args(["cmake", "-S"]);
        configure_command.arg(cmake_path_string(&entry_dir_in_container));
        configure_command.args(["-B"]);
        configure_command.arg(cmake_path_string(&build_dir_in_container));
        configure_command.arg(format!("-DCMAKE_BUILD_TYPE={cmake_build_type}"));
        if is_apple_darwin_triple(triple) {
            let osx_arch = if triple.starts_with("x86_64-") {
                "x86_64"
            } else {
                "arm64"
            };
            configure_command.arg(format!(
                "-DCMAKE_TOOLCHAIN_FILE={APPLE_DARWIN_OSXCROSS_TOOLCHAIN_CMAKE}"
            ));
            configure_command.arg(format!("-DCMAKE_OSX_ARCHITECTURES={osx_arch}"));
            configure_command.arg(format!(
                "-DCMAKE_OSX_DEPLOYMENT_TARGET={APPLE_DARWIN_DEPLOYMENT_TARGET}"
            ));
            configure_command.arg("-DCMAKE_INSTALL_RPATH=@loader_path");
            configure_command.arg("-DCMAKE_BUILD_WITH_INSTALL_RPATH=ON");
        }
        configure_command.arg("-DSOLIX_NATIVE_BUILD=ON");
        configure_command.arg("-DBUILD_SHARED_LIBS=ON");
        configure_command.arg("-DCMAKE_POSITION_INDEPENDENT_CODE=ON");
        configure_command.arg("-DBUILD_TESTING=OFF");
        configure_command.arg(format!(
            "-DCMAKE_LIBRARY_OUTPUT_DIRECTORY={stage_triple_cmake}"
        ));
        configure_command.arg(format!(
            "-DCMAKE_LIBRARY_OUTPUT_DIRECTORY_RELEASE={stage_triple_cmake}"
        ));
        configure_command.arg(format!(
            "-DCMAKE_LIBRARY_OUTPUT_DIRECTORY_DEBUG={stage_triple_cmake}"
        ));
        configure_command.arg(format!(
            "-DCMAKE_RUNTIME_OUTPUT_DIRECTORY={stage_triple_cmake}"
        ));
        configure_command.arg(format!(
            "-DCMAKE_RUNTIME_OUTPUT_DIRECTORY_RELEASE={stage_triple_cmake}"
        ));
        configure_command.arg(format!(
            "-DCMAKE_RUNTIME_OUTPUT_DIRECTORY_DEBUG={stage_triple_cmake}"
        ));
        configure_command.arg(format!(
            "-DCMAKE_ARCHIVE_OUTPUT_DIRECTORY={archive_cache_cmake}"
        ));
        for flag in &entry.flags {
            configure_command.arg(flag);
        }
        let configure_status = configure_command.status().with_context(|| {
            format!(
                "failed to configure CMake project '{}' via Docker container '{}'",
                entry.name, container_image
            )
        })?;
        if !configure_status.success() {
            bail!(
                "Docker CMake configure failed for '{}' (target: '{triple}', image: '{container_image}')",
                entry.name
            );
        }

        let mut build_command = build_cmake_docker_command(
            docker_executable,
            project_root,
            entry,
            ffi_c_source_dir.as_deref(),
            triple,
            &container_image,
        );
        build_command.args([
            "cmake",
            "--build",
            &cmake_path_string(&build_dir_in_container),
            "--config",
            cmake_build_type,
        ]);
        let build_status = build_command.status().with_context(|| {
            format!(
                "failed to build CMake project '{}' via Docker container '{}'",
                entry.name, container_image
            )
        })?;
        if !build_status.success() {
            bail!(
                "Docker CMake build failed for '{}' (target: '{triple}', image: '{container_image}')",
                entry.name
            );
        }

        copy_shared_libs_recursive(&cmake_build_dir, &stage_triple_dir)?;
        let staged_count = count_shared_libs_in_dir(&stage_triple_dir);
        if staged_count == 0 {
            bail!(
                "Docker CMake build succeeded for '{}' ({triple}) but emitted no shared library (.so/.dll/.dylib)",
                entry.name
            );
        }
    }

    Ok(())
}

fn is_versioned_so_name(lower_name: &str) -> bool {
    if let Some(dot_so_pos) = lower_name.find(".so.") {
        let suffix = &lower_name[dot_so_pos + 4..];
        !suffix.is_empty()
            && suffix
                .split('.')
                .all(|part| !part.is_empty() && part.chars().all(|ch| ch.is_ascii_digit()))
    } else {
        false
    }
}

fn is_shared_library_file(path: &Path) -> bool {
    let Some(name_str) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let lower = name_str.to_ascii_lowercase();
    lower.ends_with(".so")
        || is_versioned_so_name(&lower)
        || lower.ends_with(".dll")
        || lower.ends_with(".dylib")
}

fn copy_shared_lib_entry(src_path: &Path, dest_path: &Path) -> Result<()> {
    if fs::symlink_metadata(dest_path).is_ok() {
        let _ = fs::remove_file(dest_path);
    }

    #[cfg(unix)]
    if let Ok(meta) = fs::symlink_metadata(src_path)
        && meta.file_type().is_symlink()
        && let Ok(link_target) = fs::read_link(src_path)
        && !link_target.is_absolute()
        && link_target.components().count() == 1
    {
        std::os::unix::fs::symlink(&link_target, dest_path)?;
        return Ok(());
    }

    fs::copy(src_path, dest_path)?;
    Ok(())
}

fn copy_shared_libs_flat(source_dir: &Path, dest_dir: &Path) -> Result<usize> {
    if !source_dir.is_dir() {
        return Ok(0);
    }
    fs::create_dir_all(dest_dir)?;
    let mut copied = 0usize;
    for entry_result in fs::read_dir(source_dir)? {
        let entry = entry_result?;
        let src_path = entry.path();
        if src_path.is_file()
            && is_shared_library_file(&src_path)
            && let Some(file_name) = src_path.file_name()
        {
            copy_shared_lib_entry(&src_path, &dest_dir.join(file_name))?;
            copied += 1;
        }
    }
    Ok(copied)
}

fn count_shared_libs_in_dir(dir: &Path) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|entry| entry.path().is_file() && is_shared_library_file(&entry.path()))
        .count()
}

fn copy_shared_libs_recursive(source_dir: &Path, dest_dir: &Path) -> Result<usize> {
    if !source_dir.is_dir() {
        return Ok(0);
    }
    fs::create_dir_all(dest_dir)?;
    let mut copied = 0usize;
    for entry_result in fs::read_dir(source_dir)? {
        let entry = entry_result?;
        let src_path = entry.path();
        let meta = fs::symlink_metadata(&src_path)?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            if src_path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|dir_name| dir_name == "CMakeFiles" || dir_name == "_deps")
            {
                continue;
            }
            copied += copy_shared_libs_recursive(&src_path, dest_dir)?;
        } else if meta.is_file()
            && is_shared_library_file(&src_path)
            && let Some(file_name) = src_path.file_name()
        {
            copy_shared_lib_entry(&src_path, &dest_dir.join(file_name))?;
            copied += 1;
        }
    }
    Ok(copied)
}

/// Maximum total uncompressed size (10 MiB) of bundled `docs/` staged into a `.slxp` package.
const MAX_PACKAGED_DOCS_BYTES: u64 = 10 * 1024 * 1024;

/// Returns whether a filename has an allowed documentation extension for `.slxp` bundling.
pub fn is_allowed_doc_asset(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .is_some_and(|ext| {
            matches!(
                ext.as_str(),
                "md" | "png" | "jpg" | "jpeg" | "webp" | "svg" | "gif"
            )
        })
}

const MAX_DOCS_RECURSION_DEPTH: usize = 32;

/// Stages raw Markdown documentation and safe image assets into `<stage_dir>/docs/`.
pub fn stage_project_docs(
    project_root: &Path,
    configuration: &solix_common::project::ProjectConfiguration,
    profile_docs_enabled: bool,
    stage_dir: &Path,
) -> Result<()> {
    use solix_common::project::DocsConfig;

    if !profile_docs_enabled {
        return Ok(());
    }

    let docs_rel = match &configuration.docs {
        Some(DocsConfig::Enabled(false)) => return Ok(()),
        Some(DocsConfig::Enabled(true)) | None => "docs",
        Some(DocsConfig::Path(custom_path)) => custom_path.trim(),
    };
    if docs_rel.is_empty() {
        return Ok(());
    }
    let rel_path = Path::new(docs_rel);
    if rel_path.is_absolute()
        || rel_path
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir))
    {
        bail!(
            "configuration.docs path '{}' must be a safe relative path without '..'",
            docs_rel
        );
    }

    let docs_src = project_root.join(rel_path);
    let root_readme = project_root.join("README.md");
    let has_docs_dir = docs_src.is_dir();
    let has_root_readme = root_readme.is_file()
        && !fs::symlink_metadata(&root_readme)
            .map(|meta| meta.file_type().is_symlink())
            .unwrap_or(true);
    if !has_docs_dir && !has_root_readme {
        return Ok(());
    }

    let stage_docs_dir = stage_dir.join("docs");
    let mut total_bytes: u64 = 0;
    if has_docs_dir {
        copy_docs_tree_safe(&docs_src, &stage_docs_dir, &mut total_bytes, 0)?;
    }

    let staged_readme = stage_docs_dir.join("README.md");
    if has_root_readme && !staged_readme.exists() {
        let readme_size = fs::metadata(&root_readme)?.len();
        if total_bytes.saturating_add(readme_size) <= MAX_PACKAGED_DOCS_BYTES {
            fs::create_dir_all(&stage_docs_dir)?;
            fs::copy(&root_readme, &staged_readme)?;
        }
    }
    Ok(())
}

fn copy_docs_tree_safe(
    source_dir: &Path,
    dest_dir: &Path,
    total_bytes: &mut u64,
    depth: usize,
) -> Result<()> {
    if depth > MAX_DOCS_RECURSION_DEPTH {
        bail!(
            "Bundled docs/ exceeds maximum directory nesting depth ({MAX_DOCS_RECURSION_DEPTH}) at '{}'",
            source_dir.display()
        );
    }
    let entries = fs::read_dir(source_dir)?;
    for entry_result in entries {
        let entry = entry_result?;
        let src_path = entry.path();
        let Some(name_str) = src_path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if name_str.starts_with('.') {
            continue;
        }
        let metadata = fs::symlink_metadata(&src_path)?;
        if metadata.file_type().is_symlink() {
            continue;
        }
        let dst_path = dest_dir.join(name_str);
        if metadata.is_dir() {
            copy_docs_tree_safe(&src_path, &dst_path, total_bytes, depth + 1)?;
        } else if metadata.is_file() && is_allowed_doc_asset(&src_path) {
            let file_size = metadata.len();
            if total_bytes.saturating_add(file_size) > MAX_PACKAGED_DOCS_BYTES {
                bail!(
                    "Bundled docs/ exceeds the {} MiB limit at '{}'",
                    MAX_PACKAGED_DOCS_BYTES / (1024 * 1024),
                    src_path.display()
                );
            }
            fs::create_dir_all(dest_dir)?;
            fs::copy(&src_path, &dst_path)?;
            *total_bytes = total_bytes.saturating_add(file_size);
        }
    }
    Ok(())
}

fn copy_project_tree_filtered(source_dir: &Path, dest_dir: &Path, only_libs: bool) -> Result<()> {
    if !source_dir.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(dest_dir)?;
    for entry_result in fs::read_dir(source_dir)? {
        let entry = entry_result?;
        let src_path = entry.path();
        let Some(name_str) = src_path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if name_str.starts_with('.') {
            continue;
        }
        let dst_path = dest_dir.join(name_str);
        if src_path.is_dir() {
            copy_project_tree_filtered(&src_path, &dst_path, only_libs)?;
        } else if src_path.is_file() {
            let should_copy = if only_libs {
                name_str.ends_with(".slxb")
                    || name_str.ends_with(".slxarc")
                    || is_shared_library_file(&src_path)
            } else {
                true
            };
            if should_copy {
                copy_shared_lib_entry(&src_path, &dst_path)?;
            }
        }
    }
    Ok(())
}

fn resolve_required_platform_ids(
    resolved_profile: &ResolvedProfile,
    cli_target: Option<&str>,
    cli_platform: Option<&str>,
) -> Vec<String> {
    let required_triples =
        resolve_native_triples(None, &resolved_profile.platforms, cli_target, cli_platform);
    let mut platform_ids = Vec::new();
    for triple in required_triples {
        let normalized = normalize_platform_token(&triple);
        if !normalized.is_empty() && !platform_ids.contains(&normalized) {
            platform_ids.push(normalized);
        }
    }
    platform_ids
}

fn resolve_and_lock_project_dependencies(
    project_root: &Path,
    resolved_profile: &ResolvedProfile,
    pkg_dir_override: Option<&Path>,
) -> Result<Vec<(String, String, PathBuf)>> {
    if resolved_profile.dependencies.is_empty() {
        return Ok(Vec::new());
    }

    let mut lockfile =
        SolixLockfile::load_from_project_root(project_root)?.unwrap_or_else(SolixLockfile::new);
    let mut lockfile_dirty = false;
    let mut path_package_archives = Vec::new();
    let store_dir = resolve_package_store_dir(pkg_dir_override);

    for (dep_name, dep_spec) in &resolved_profile.dependencies {
        if let Some(ref local_path) = dep_spec.path {
            let raw_dep = Path::new(local_path);
            let dep_root = if raw_dep.is_absolute() {
                raw_dep.to_path_buf()
            } else {
                project_root.join(raw_dep)
            };
            let dep_root = solix_common::canonicalize_host_path(&dep_root).with_context(|| {
                format!(
                    "Failed to resolve path dependency '{dep_name}' at '{}'",
                    dep_root.display()
                )
            })?;
            let dep_manifest_path = find_manifest_path(&dep_root).ok_or_else(|| {
                anyhow::anyhow!(
                    "Path dependency '{dep_name}' at '{}' does not contain manifest.yaml or manifest.toml",
                    dep_root.display()
                )
            })?;
            let dep_manifest = ProjectManifest::from_file(&dep_manifest_path)
                .map_err(|err| anyhow::anyhow!("{err}"))?;
            if dep_manifest.configuration.name != *dep_name {
                bail!(
                    "Path dependency '{dep_name}' at '{}' declares configuration.name '{}', expected '{dep_name}'",
                    dep_root.display(),
                    dep_manifest.configuration.name
                );
            }

            execute_build(BuildArgs {
                path: dep_root.clone(),
                platform: None,
                profile: Some(dep_spec.profile.clone()),
                debug: false,
                release: false,
                test: false,
                pkg_dir: pkg_dir_override.map(Path::to_path_buf),
                install: false,
                force: false,
                check_env: false,
                target: None,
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
            })?;

            let built_slxp = dep_root
                .join("build")
                .join(&dep_spec.profile)
                .join(format!("{}.slxp", dep_manifest.configuration.name));
            let built_slxarc = dep_root
                .join("build")
                .join(&dep_spec.profile)
                .join(format!("{}.slxarc", dep_manifest.configuration.name));
            let archive_path = if built_slxp.exists() {
                built_slxp
            } else if built_slxarc.exists() {
                built_slxarc
            } else {
                bail!(
                    "Path dependency '{dep_name}' built without producing '{}'",
                    built_slxp.display()
                );
            };
            let actual_sha256 = sha256_file(&archive_path)?;
            let next_entry = LockedPackageEntry {
                name: dep_manifest.configuration.name.clone(),
                version: dep_manifest.configuration.version.clone(),
                github: None,
                path: Some(local_path.clone()),
                profile: dep_spec.profile.clone(),
                sha256: actual_sha256,
            };
            if lockfile.packages.get(dep_name) != Some(&next_entry) {
                lockfile.packages.insert(dep_name.clone(), next_entry);
                lockfile_dirty = true;
            }
            path_package_archives.push((dep_name.clone(), dep_spec.profile.clone(), archive_path));
            continue;
        }

        let solver = ClientModuleSolver::with_store_dir(store_dir.clone());
        let effective_ver = match lockfile.packages.get(dep_name) {
            Some(locked)
                if locked.profile == dep_spec.profile
                    && locked.github == dep_spec.github
                    && dep_spec.version == "*" =>
            {
                locked.version.as_str()
            }
            _ => dep_spec.version.as_str(),
        };
        let lookup_spec = if dep_spec.profile.is_empty() {
            format!("{dep_name}@{effective_ver}")
        } else {
            format!("{dep_name}@{effective_ver}#{}", dep_spec.profile)
        };
        let req =
            DependencyRequirement::parse(&lookup_spec).map_err(|err| anyhow::anyhow!("{err}"))?;

        let lookup_name = if dep_spec.profile.is_empty() {
            dep_name.clone()
        } else {
            format!("{dep_name}-{}", dep_spec.profile)
        };
        let is_exact_pin = effective_ver != "*"
            && !effective_ver.is_empty()
            && PackageVersion::parse(effective_ver.trim().trim_start_matches('v')).is_ok();
        let exact_match = if is_exact_pin {
            solver
                .resolve_exact_container_path(&lookup_name, req.version)
                .ok()
        } else {
            None
        };
        let (resolved_version, artifact_path) = if let Some((exact_ver, container_path)) =
            exact_match
        {
            (exact_ver.to_string(), container_path)
        } else if is_exact_pin && dep_spec.github.is_some() {
            let Some(ref github_repo) = dep_spec.github else {
                continue;
            };
            let (owner, repo) = parse_owner_repo(github_repo)?;
            let record = install_from_github(
                owner,
                repo,
                effective_ver,
                &dep_spec.profile,
                Some(dep_name),
                false,
                pkg_dir_override,
            )?;
            let resolved_ver = PackageVersion::parse(&record.version)
                .map_or_else(|_| record.version.clone(), |ver| ver.to_string());
            (resolved_ver, record.artifact_path)
        } else {
            match (
                solver.resolve_constraint(&req.name, req.version, req.constraint_kind),
                solver.resolve_container_path(&lookup_name, req.version),
            ) {
                (Ok(solved), Ok(container_path)) => (solved.version.to_string(), container_path),
                _ => {
                    if let Some(ref github_repo) = dep_spec.github {
                        let (owner, repo) = parse_owner_repo(github_repo)?;
                        let record = install_from_github(
                            owner,
                            repo,
                            effective_ver,
                            &dep_spec.profile,
                            Some(dep_name),
                            false,
                            pkg_dir_override,
                        )?;
                        let resolved_ver = PackageVersion::parse(&record.version)
                            .map_or_else(|_| record.version.clone(), |ver| ver.to_string());
                        (resolved_ver, record.artifact_path)
                    } else {
                        continue;
                    }
                }
            }
        };

        let actual_sha256 = sha256_file(&artifact_path)?;
        if let Some(locked) = lockfile.packages.get(dep_name)
            && locked.version == resolved_version
            && locked.profile == dep_spec.profile
            && locked.sha256 != actual_sha256
        {
            bail!(
                "SHA-256 checksum mismatch for locked dependency '{dep_name}@{resolved_version}' in solix.lock: expected {}, got {}. Run 'solix update {dep_name}' if this change was intentional.",
                locked.sha256,
                actual_sha256
            );
        }

        let next_entry = LockedPackageEntry {
            name: dep_name.clone(),
            version: resolved_version,
            github: dep_spec.github.clone(),
            path: None,
            profile: dep_spec.profile.clone(),
            sha256: actual_sha256,
        };
        if lockfile.packages.get(dep_name) != Some(&next_entry) {
            lockfile.packages.insert(dep_name.clone(), next_entry);
            lockfile_dirty = true;
        }
    }

    if lockfile_dirty {
        lockfile.save_to_project_root(project_root)?;
    }

    Ok(path_package_archives)
}

fn stage_dependency_native_libraries(
    resolved_profile: &mut ResolvedProfile,
    pkg_dir_override: Option<&Path>,
    extra_archives: &[(String, String, PathBuf)],
    stage_bin_dir: &Path,
    required_platforms: &[String],
) -> Result<()> {
    if resolved_profile.dependencies.is_empty() && extra_archives.is_empty() {
        return Ok(());
    }

    let store_dir = resolve_package_store_dir(pkg_dir_override);
    let solver = ClientModuleSolver::with_store_dir(store_dir.clone());
    let mut pending: Vec<DependencyRequirement> = Vec::new();
    let mut total_staged_native_bytes: u64 = 0;
    for resolved_dep in resolved_profile.resolved_dependencies() {
        if resolved_dep.path.is_some() {
            continue;
        }
        if let Ok(req) = resolved_dep.to_requirement() {
            pending.push(req);
        }
    }

    let mut visited_archives: HashSet<PathBuf> = HashSet::new();
    let mut extra_index = 0usize;
    let mut index = 0usize;
    while extra_index < extra_archives.len() || index < pending.len() {
        let (req_name, req_version_display, req_profile, archive_path) =
            if extra_index < extra_archives.len() {
                let (dep_name, dep_profile, path) = &extra_archives[extra_index];
                extra_index += 1;
                (
                    dep_name.clone(),
                    "path".to_string(),
                    dep_profile.clone(),
                    path.clone(),
                )
            } else {
                let req = pending[index].clone();
                index += 1;
                if !store_dir.is_dir() {
                    continue;
                }
                let lookup_name = match &req.profile {
                    Some(prof) => format!("{}-{prof}", req.name),
                    None => req.name.clone(),
                };
                let Ok(resolved_archive) = solver.resolve_container_path(&lookup_name, req.version)
                else {
                    continue;
                };
                (
                    req.name.clone(),
                    req.version.to_string(),
                    req.profile.clone().unwrap_or_else(|| "release".to_string()),
                    resolved_archive,
                )
            };
        let is_container = archive_path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext_str| {
                ext_str.eq_ignore_ascii_case("slxarc") || ext_str.eq_ignore_ascii_case("slxp")
            });
        if !is_container || !visited_archives.insert(archive_path.clone()) {
            continue;
        }

        let archive_file = File::open(&archive_path)?;
        let mut zip_reader = ZipArchive::new(archive_file).with_context(|| {
            format!(
                "failed to open dependency archive '{}'",
                archive_path.display()
            )
        })?;

        let mut qualified_basenames: HashSet<String> = HashSet::new();
        let mut packaged_platforms: BTreeSet<String> = BTreeSet::new();
        let mut has_any_native_libs = false;
        for zip_idx in 0..zip_reader.len() {
            let entry = zip_reader.by_index(zip_idx)?;
            if entry.is_dir() {
                continue;
            }
            let name = entry.name()?.replace('\\', "/");
            let stripped_name = name
                .strip_prefix("bin/")
                .or_else(|| name.strip_prefix("lib/"));
            if let Some(rel) = stripped_name
                && is_shared_library_file(Path::new(&name))
            {
                has_any_native_libs = true;
                if let Some((subdir, _)) = rel.split_once('/') {
                    let normalized = normalize_platform_token(subdir);
                    if !normalized.is_empty() {
                        packaged_platforms.insert(normalized);
                    }
                    if let Some(file_name) =
                        Path::new(&name).file_name().and_then(|val| val.to_str())
                    {
                        qualified_basenames.insert(file_name.to_string());
                    }
                }
            }
        }

        let inspection = solix_common::project::SlxpPackage::inspect(&archive_path).ok();
        let dep_manifest = inspection.and_then(|insp| insp.manifest);

        if packaged_platforms.is_empty()
            && let Some(ref manifest) = dep_manifest
        {
            for plat in expand_platform_list(&manifest.supported_platforms) {
                if !plat.is_empty() {
                    packaged_platforms.insert(plat);
                }
            }
        }

        if (has_any_native_libs || !packaged_platforms.is_empty())
            && !packaged_platforms.contains("universal")
            && !packaged_platforms.contains("all")
        {
            let missing_platforms: Vec<String> = required_platforms
                .iter()
                .filter(|req_plat| !packaged_platforms.contains(*req_plat))
                .cloned()
                .collect();

            if !missing_platforms.is_empty() {
                let packaged_display = if packaged_platforms.is_empty() {
                    "none".to_string()
                } else {
                    packaged_platforms
                        .iter()
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                bail!(
                    "Dependency '{}@{}' (profile '{}') does not support requested target platform(s) [{}]: missing native shared library (.so/.dll/.dylib) (packaged platforms: [{}]). Rebuild the dependency with matching 'platforms'.",
                    req_name,
                    req_version_display,
                    req_profile,
                    missing_platforms.join(", "),
                    packaged_display
                );
            }
        }

        if resolved_profile.is_static {
            for zip_idx in 0..zip_reader.len() {
                let entry = zip_reader.by_index(zip_idx)?;
                if entry.is_dir() {
                    continue;
                }
                let entry_name = entry.name()?.replace('\\', "/");
                let stripped_subpath = entry_name
                    .strip_prefix("bin/")
                    .or_else(|| entry_name.strip_prefix("lib/"));
                if let Some(rel_subpath) = stripped_subpath
                    && is_shared_library_file(Path::new(&entry_name))
                {
                    let safe_rel = validate_archive_relative_path(rel_subpath)
                        .map_err(|error| anyhow::anyhow!("{error}"))?;
                    let is_qualified = rel_subpath.contains('/');
                    if !is_qualified
                        && Path::new(&entry_name)
                            .file_name()
                            .and_then(|val| val.to_str())
                            .is_some_and(|file_name| qualified_basenames.contains(file_name))
                    {
                        continue;
                    }
                    let dst_path = stage_bin_dir.join(&safe_rel);
                    if dst_path.exists() {
                        continue;
                    }
                    if let Some(parent_dir) = dst_path.parent() {
                        fs::create_dir_all(parent_dir)?;
                    }
                    const MAX_NATIVE_LIB_BYTES: u64 = 256 * 1024 * 1024;
                    const MAX_TOTAL_NATIVE_BYTES: u64 = 512 * 1024 * 1024;
                    let mut payload = Vec::new();
                    entry
                        .take(MAX_NATIVE_LIB_BYTES + 1)
                        .read_to_end(&mut payload)?;
                    if payload.len() as u64 > MAX_NATIVE_LIB_BYTES {
                        anyhow::bail!(
                            "Dependency native library entry '{}' exceeds maximum size ({MAX_NATIVE_LIB_BYTES} bytes)",
                            entry_name
                        );
                    }
                    total_staged_native_bytes =
                        total_staged_native_bytes.saturating_add(payload.len() as u64);
                    if total_staged_native_bytes > MAX_TOTAL_NATIVE_BYTES {
                        anyhow::bail!(
                            "Total staged dependency native libraries exceed maximum limit ({MAX_TOTAL_NATIVE_BYTES} bytes)"
                        );
                    }
                    fs::write(&dst_path, payload)?;
                }
            }
        }

        if let Some(ref manifest) = dep_manifest {
            for dep_lib in &manifest.dynamic_libraries {
                if !resolved_profile.dynamic_libraries.contains(dep_lib) {
                    resolved_profile.dynamic_libraries.push(dep_lib.clone());
                }
            }
            let target_prof = req_profile.as_str();
            if let Ok(dep_resolved) = manifest.resolve_profile(target_prof) {
                for dep_lib in &dep_resolved.dynamic_libraries {
                    if !resolved_profile.dynamic_libraries.contains(dep_lib) {
                        resolved_profile.dynamic_libraries.push(dep_lib.clone());
                    }
                }
                for native_name in dep_resolved.natives.keys() {
                    if !resolved_profile.dynamic_libraries.contains(native_name) {
                        resolved_profile.dynamic_libraries.push(native_name.clone());
                    }
                }
                for trans_resolved in dep_resolved.resolved_dependencies() {
                    if let Ok(trans_req) = trans_resolved.to_requirement() {
                        pending.push(trans_req);
                    }
                }
            }
        }
    }

    Ok(())
}

fn compile_solix_project_sources(
    project_root: &Path,
    manifest_data: &ProjectManifest,
    resolved_profile: &ResolvedProfile,
    stage_bin_dir: &Path,
    output_slxb: &Path,
    pkg_dir_override: Option<&Path>,
    path_package_archives: &[PathBuf],
) -> Result<()> {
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
    if discovered_files.is_empty() {
        bail!(
            "No Solix source files (*.slx) found in profile '{}' sources",
            resolved_profile.name
        );
    }

    let mut libs = Vec::new();
    collect_slxb_libs_recursively(stage_bin_dir, &mut libs);

    let store_dependencies: BTreeMap<String, solix_common::project::DependencySpec> =
        resolved_profile
            .dependencies
            .iter()
            .filter(|(_, spec)| spec.path.is_none())
            .map(|(name, spec)| (name.clone(), spec.clone()))
            .collect();
    let dep_specs = crate::commands::compile::format_manifest_dependency_specs(&store_dependencies);

    let compiler_profile = if resolved_profile.name == "test" {
        "test".to_string()
    } else if resolved_profile.opt_level >= 2 && !resolved_profile.debug_symbols {
        "release".to_string()
    } else {
        "debug".to_string()
    };

    let source_label = if discovered_files.len() == 1 {
        "file"
    } else {
        "files"
    };
    println!("  sources   {} {source_label}", discovered_files.len());

    crate::commands::compile::execute_compile_source_with_resolved(
        CompileSourceArgs {
            sources: discovered_files,
            output: Some(output_slxb.to_path_buf()),
            deps_source: Vec::new(),
            deps_package: path_package_archives.to_vec(),
            deps_binaries: Vec::new(),
            deps: dep_specs,
            libs,
            name: Some(manifest_data.configuration.name.clone()),
            version: manifest_data.configuration.version.clone(),
            description: manifest_data.configuration.description.clone(),
            profile: compiler_profile,
            emit_api: None,
            check: false,
            time: false,
            metrics: None,
            metrics_json: false,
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
            no_verify: !resolved_profile.verify_checksum,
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
            disasm: resolved_profile.emit_disassembly,
            log_level: None,
            log_file: None,
            log_format: None,
            deny_warnings: resolved_profile.deny_warnings,
            flags: resolved_profile.flags.iter().cloned().collect(),
        },
        Some(resolved_profile),
        true,
    )
}

fn collect_slxb_libs_recursively(dir: &Path, collected: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let entry_path = entry.path();
        if entry_path.is_dir() {
            collect_slxb_libs_recursively(&entry_path, collected);
        } else if entry_path.is_file()
            && entry_path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext_str| ext_str == "slxb" || ext_str == "slxarc")
        {
            collected.push(entry_path);
        }
    }
}

fn collect_native_checksums_and_platforms(
    stage_bin_dir: &Path,
) -> Result<(std::collections::HashMap<String, String>, Vec<String>)> {
    let mut checksums = std::collections::HashMap::new();
    let mut platform_set: BTreeSet<String> = BTreeSet::new();
    let mut has_unqualified_native = false;

    let mut native_files = Vec::new();
    collect_native_files_recursively(stage_bin_dir, &mut native_files);
    native_files.sort();

    for file_path in native_files {
        let rel_path = file_path
            .strip_prefix(stage_bin_dir)
            .unwrap_or(&file_path)
            .to_string_lossy()
            .replace('\\', "/");
        let digest = sha256_file(&file_path)
            .with_context(|| format!("failed to hash native library '{}'", file_path.display()))?;
        checksums.insert(format!("bin/{rel_path}"), digest);

        let parts: Vec<&str> = rel_path.split('/').collect();
        if parts.len() > 1 {
            if let Some(canonical_platform) = triple_to_platform_id(parts[0]) {
                platform_set.insert(canonical_platform.to_string());
            } else {
                platform_set.insert(parts[0].to_string());
            }
        } else {
            has_unqualified_native = true;
        }
    }

    let supported_platforms = if checksums.is_empty() {
        vec!["universal".to_string()]
    } else {
        if platform_set.is_empty() && has_unqualified_native {
            platform_set.insert(host_platform_id().to_string());
        }
        platform_set.into_iter().collect()
    };

    Ok((checksums, supported_platforms))
}

fn check_precompiled_library_exists(
    triple_bin_dir: &Path,
    library_name: &str,
    target_triple: &str,
) -> bool {
    if !triple_bin_dir.is_dir() {
        return false;
    }
    if triple_bin_dir.join(library_name).is_file() {
        return true;
    }

    let is_windows = target_triple.contains("windows");
    let is_macos = target_triple.contains("apple") || target_triple.contains("darwin");
    let is_linux = target_triple.contains("linux");

    let clean_stem = library_name
        .strip_suffix(".so")
        .or_else(|| library_name.strip_suffix(".dll"))
        .or_else(|| library_name.strip_suffix(".dylib"))
        .unwrap_or(library_name);
    let base_name = clean_stem.strip_prefix("lib").unwrap_or(clean_stem);

    let candidates: Vec<String> = if is_windows {
        vec![
            format!("{base_name}.dll"),
            format!("lib{base_name}.dll"),
            format!("{clean_stem}.dll"),
        ]
    } else if is_macos {
        vec![
            format!("lib{base_name}.dylib"),
            format!("{base_name}.dylib"),
            format!("{clean_stem}.dylib"),
        ]
    } else if is_linux {
        vec![
            format!("lib{base_name}.so"),
            format!("{base_name}.so"),
            format!("{clean_stem}.so"),
        ]
    } else {
        vec![
            format!("lib{base_name}.so"),
            format!("{base_name}.dll"),
            format!("lib{base_name}.dylib"),
        ]
    };

    for candidate in candidates {
        if triple_bin_dir.join(&candidate).is_file() {
            return true;
        }
    }

    if let Ok(entries) = fs::read_dir(triple_bin_dir) {
        for entry_result in entries.flatten() {
            let path = entry_result.path();
            if path.is_file()
                && let Some(file_name) = path.file_name().and_then(|val| val.to_str())
            {
                let file_lower = file_name.to_ascii_lowercase();
                if file_lower.starts_with(&format!("lib{base_name}.so"))
                    || file_lower.starts_with(&format!("{base_name}.so"))
                {
                    return true;
                }
            }
        }
    }

    false
}

fn collect_native_files_recursively(dir: &Path, collected: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let entry_path = entry.path();
        if entry_path.is_dir() {
            collect_native_files_recursively(&entry_path, collected);
        } else if entry_path.is_file() && is_shared_library_file(&entry_path) {
            collected.push(entry_path);
        }
    }
}

fn resolve_solix_binary() -> PathBuf {
    let current_exe = std::env::current_exe().unwrap_or_else(|_| "solix".into());
    let binary_name = if cfg!(windows) { "solix.exe" } else { "solix" };
    if let Ok(custom_bin) = std::env::var("SOLIX_BIN") {
        PathBuf::from(custom_bin)
    } else if let Ok(cargo_bin_env) = std::env::var("CARGO_BIN_EXE_solix") {
        PathBuf::from(cargo_bin_env)
    } else if current_exe
        .file_name()
        .is_some_and(|name| name == "solix" || name == "solix.exe")
    {
        current_exe
    } else if let Some(parent_dir) = current_exe.parent() {
        let sibling_candidate = parent_dir.join(binary_name);
        if sibling_candidate.exists() {
            sibling_candidate
        } else if let Some(grandparent_dir) = parent_dir.parent() {
            let ancestor_candidate = grandparent_dir.join(binary_name);
            if ancestor_candidate.exists() {
                ancestor_candidate
            } else {
                current_exe
            }
        } else {
            current_exe
        }
    } else {
        current_exe
    }
}

fn execute_legacy_python_build(
    args: &BuildArgs,
    project_root: &Path,
    build_script_path: &Path,
    manifest_data: &ProjectManifest,
    resolved_profile: &ResolvedProfile,
    solix_bin: &Path,
) -> Result<()> {
    let effective_profile = resolved_profile.name.as_str();
    let effective_link_mode = if resolved_profile.is_static {
        "static"
    } else {
        "dynamic"
    };

    println!(
        "Building Solix project '{}' (profile: {effective_profile})...",
        project_root.display()
    );

    let python_binary = std::env::var("PYTHON").unwrap_or_else(|_| {
        if cfg!(windows) {
            "python".into()
        } else {
            "python3".into()
        }
    });
    let mut command = Command::new(python_binary);
    command
        .arg(build_script_path)
        .arg("--profile")
        .arg(effective_profile)
        .current_dir(project_root)
        .env("SOLIX_BIN", solix_bin)
        .env("SOLIX_PROFILE", effective_profile)
        .env("SOLIX_LINK_MODE", effective_link_mode)
        .env(
            "SOLIX_INLINE_THRESHOLD",
            resolved_profile.inline_threshold.to_string(),
        )
        .env(
            "SOLIX_VERIFY_CHECKSUM",
            resolved_profile.verify_checksum.to_string(),
        );

    if args.check_env {
        command.arg("--check-env");
        command.env("SOLIX_VERIFY_ONLY", "1");
    }

    if let Some(ref platform) = args.platform {
        command.arg("--platform").arg(platform);
        command.env("SOLIX_PLATFORM", platform);
    }

    if let Some(ref target_override) = args.target {
        let resolved_triple = if target_override.eq_ignore_ascii_case("host") {
            host_target_triple().to_string()
        } else {
            target_override.clone()
        };
        command.arg("--target").arg(&resolved_triple);
        command.env("SOLIX_TARGET_TRIPLE", resolved_triple);
    }

    if let Some(ref package_store_directory) = args.pkg_dir {
        command.env("SOLIX_PKG_DIR", package_store_directory);
    }

    let output = command.output().with_context(|| {
        format!(
            "failed to execute python3 build script at '{}'",
            build_script_path.display()
        )
    })?;

    let stdout_text = String::from_utf8_lossy(&output.stdout);
    let stderr_text = String::from_utf8_lossy(&output.stderr);
    if !stdout_text.is_empty() {
        print!("{stdout_text}");
    }
    if !stderr_text.is_empty() {
        eprint!("{stderr_text}");
    }

    if !output.status.success() {
        let exit_code = output.status.code().unwrap_or(1);
        bail!(
            "Build script terminated with non-zero exit code: {exit_code}\n[stdout]:\n{stdout_text}\n[stderr]:\n{stderr_text}"
        );
    }

    if args.check_env {
        return Ok(());
    }

    if args.install {
        let profile_dir = project_root.join("build").join(effective_profile);
        let root_build_dir = project_root.join("build");
        let pkg_name = &manifest_data.configuration.name;
        let candidates = [
            profile_dir.join(format!("{pkg_name}.slxp")),
            root_build_dir.join(format!("{pkg_name}.slxp")),
            profile_dir.join(format!("{pkg_name}.slxarc")),
            root_build_dir.join(format!("{pkg_name}.slxarc")),
        ];

        let archive_path = candidates
            .iter()
            .find(|candidate| candidate.exists())
            .cloned()
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "Cannot install build output: package artifact not found at '{}'",
                    candidates[0].display()
                )
            })?;

        crate::commands::pkg::install_package_artifact(
            &archive_path,
            Some(project_root.to_path_buf()),
            args.force,
            Some(effective_profile),
            args.pkg_dir.as_deref(),
        )?;
    }

    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct FileStatStamp {
    rel_path: String,
    size: u64,
    mtime_ns: u128,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct BuildFingerprint {
    solix_version: String,
    profile_name: String,
    profile_hash: String,
    manifest_sha256: String,
    lockfile_sha256: Option<String>,
    source_files: Vec<FileStatStamp>,
    bin_files: Vec<FileStatStamp>,
    native_files: Vec<FileStatStamp>,
    output_slxp_stamp: Option<FileStatStamp>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct NativeFingerprint {
    solix_version: String,
    name: String,
    backend: String,
    native_profile: String,
    target_triples: Vec<String>,
    flags: Vec<String>,
    docker_image: Option<String>,
    input_files: Vec<FileStatStamp>,
}

fn stat_single_file(path: &Path, rel_path: String) -> Option<FileStatStamp> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|ts| ts.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |dur| dur.as_nanos());
    Some(FileStatStamp {
        rel_path,
        size: meta.len(),
        mtime_ns,
    })
}

fn collect_tree_stamps(
    base_root: &Path,
    dir: &Path,
    skip_dirs: &[&str],
    out: &mut Vec<FileStatStamp>,
) -> Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    if dir.is_file() {
        let rel = dir
            .strip_prefix(base_root)
            .unwrap_or(dir)
            .to_string_lossy()
            .replace('\\', "/");
        if let Some(stamp) = stat_single_file(dir, rel) {
            out.push(stamp);
        }
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let file_name = entry.file_name();
        let name_str = file_name.to_string_lossy();
        if meta.is_dir() {
            if skip_dirs.iter().any(|skip| *skip == name_str) {
                continue;
            }
            collect_tree_stamps(base_root, &path, skip_dirs, out)?;
        } else if meta.is_file() && name_str != ".native_fingerprint.json" {
            let rel = path
                .strip_prefix(base_root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if let Some(stamp) = stat_single_file(&path, rel) {
                out.push(stamp);
            }
        }
    }
    Ok(())
}

fn compute_build_fingerprint(
    args: &BuildArgs,
    project_root: &Path,
    manifest_path: &Path,
    resolved_profile: &ResolvedProfile,
    output_slxp: &Path,
) -> Result<BuildFingerprint> {
    let manifest_sha256 = sha256_file(manifest_path)?;
    let lock_path = project_root.join(solix_common::project::SOLIX_LOCK_FILENAME);
    let lockfile_sha256 = if lock_path.is_file() {
        Some(sha256_file(&lock_path)?)
    } else {
        None
    };

    let profile_payload = serde_json::json!({
        "profile": resolved_profile,
        "target": args.target,
        "platform": args.platform,
        "kind": args.kind,
        "jit": args.jit,
        "thread_mode": args.thread_mode,
        "heap_size": args.heap_size,
        "rate_limit": args.rate_limit,
        "embed_ast": args.embed_ast,
        "no_embed_ast": args.no_embed_ast,
        "strip_dead_code": args.strip_dead_code,
        "no_strip_dead_code": args.no_strip_dead_code,
        "disasm": args.disasm,
        "docs": args.docs,
        "no_docs": args.no_docs,
        "flags": args.flags,
    });
    let profile_hash = sha256_hex(profile_payload.to_string().as_bytes());

    let mut source_files = Vec::new();
    for rel_src in &resolved_profile.sources {
        let candidate = if Path::new(rel_src).is_absolute() {
            PathBuf::from(rel_src)
        } else {
            project_root.join(rel_src)
        };
        collect_tree_stamps(
            project_root,
            &candidate,
            &["target", "build", ".git"],
            &mut source_files,
        )?;
    }
    source_files.sort_by(|left, right| left.rel_path.cmp(&right.rel_path));
    source_files.dedup();

    let mut bin_files = Vec::new();
    collect_tree_stamps(
        project_root,
        &project_root.join("bin"),
        &[".git"],
        &mut bin_files,
    )?;
    bin_files.sort_by(|left, right| left.rel_path.cmp(&right.rel_path));

    let mut native_files = Vec::new();
    collect_tree_stamps(
        project_root,
        &project_root.join("natives"),
        &["target", "build", ".git"],
        &mut native_files,
    )?;
    native_files.sort_by(|left, right| left.rel_path.cmp(&right.rel_path));

    let output_slxp_stamp = stat_single_file(
        output_slxp,
        output_slxp
            .file_name()
            .and_then(|val| val.to_str())
            .unwrap_or("output.slxp")
            .to_string(),
    );

    Ok(BuildFingerprint {
        solix_version: env!("CARGO_PKG_VERSION").to_string(),
        profile_name: resolved_profile.name.clone(),
        profile_hash,
        manifest_sha256,
        lockfile_sha256,
        source_files,
        bin_files,
        native_files,
        output_slxp_stamp,
    })
}

fn compute_native_fingerprint(entry: &ResolvedNativeEntry) -> Result<NativeFingerprint> {
    let mut input_files = Vec::new();
    collect_tree_stamps(
        &entry.directory,
        &entry.directory,
        &["target", "build", ".git"],
        &mut input_files,
    )?;
    input_files.sort_by(|left, right| left.rel_path.cmp(&right.rel_path));
    Ok(NativeFingerprint {
        solix_version: env!("CARGO_PKG_VERSION").to_string(),
        name: entry.name.clone(),
        backend: entry.backend.label().to_string(),
        native_profile: entry.native_profile.clone(),
        target_triples: entry.target_triples.clone(),
        flags: entry.flags.clone(),
        docker_image: entry.docker_image.clone(),
        input_files,
    })
}

fn load_json_fingerprint<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

fn save_json_fingerprint<T: serde::Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(value)?;
    fs::write(path, json)?;
    Ok(())
}

fn copy_cached_native_outputs(cache_dir: &Path, stage_bin_dir: &Path) -> Result<bool> {
    let mut copied_any = false;
    let mut stack = vec![cache_dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.is_file() {
                let rel = path.strip_prefix(cache_dir).unwrap_or(&path);
                let dst = stage_bin_dir.join(rel);
                if let Some(parent) = dst.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::copy(&path, &dst)?;
                copied_any = true;
            }
        }
    }
    Ok(copied_any)
}

fn snapshot_native_stage_outputs(stage_bin_dir: &Path, cache_dir: &Path) -> Result<()> {
    if cache_dir.exists() {
        fs::remove_dir_all(cache_dir)?;
    }
    fs::create_dir_all(cache_dir)?;
    let _ = copy_cached_native_outputs(stage_bin_dir, cache_dir)?;
    Ok(())
}
