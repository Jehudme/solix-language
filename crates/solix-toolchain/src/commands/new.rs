//! The `solix new` project and native bridge scaffolding command driver.
//!
//! Generates declarative `manifest.yaml` Solix projects and dual-mode C, C++, or Rust
//! native subprojects (`solix new native`) directly in Rust with zero Python boilerplate.

#![forbid(unsafe_code)]

use crate::DEFAULT_FFI_GIT_TAG;
use crate::cli::{NewArgs, NewNativeArgs, NewPackageArgs, NewSubcommand};
use anyhow::{Context, Result, bail};
use solix_common::project::{NativeTargetConfig, ProjectManifest, find_manifest_path};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Supported native subproject implementation languages/backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeLanguage {
    Rust,
    CLang,
    Cpp,
}

impl NativeLanguage {
    /// Parses a backend/language flag value case-insensitively.
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "rust" | "rs" | "cargo" => Ok(Self::Rust),
            "c" | "cmake" => Ok(Self::CLang),
            "cpp" | "c++" | "cxx" => Ok(Self::Cpp),
            other => bail!(
                "Unsupported native backend language '{other}'. Expected 'rust', 'c', or 'cpp'."
            ),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::CLang => "c",
            Self::Cpp => "cpp",
        }
    }
}

/// Converts a raw name into PascalCase for Solix class identifiers.
#[must_use]
fn to_pascal_case(raw_name: &str) -> String {
    let mut output = String::new();
    for segment in raw_name.split(|ch: char| !ch.is_ascii_alphanumeric()) {
        if segment.is_empty() {
            continue;
        }
        let mut chars = segment.chars();
        if let Some(first_char) = chars.next() {
            output.push(first_char.to_ascii_uppercase());
            for ch in chars {
                output.push(ch.to_ascii_lowercase());
            }
        }
    }
    if output.is_empty() {
        "App".to_string()
    } else {
        output
    }
}

/// Converts a raw name into lowercase snake_case suitable for package/crate/target names.
#[must_use]
fn to_snake_case(raw_name: &str) -> String {
    let parts: Vec<String> = raw_name
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|segment| !segment.is_empty())
        .map(|segment| segment.to_ascii_lowercase())
        .collect();
    if parts.is_empty() {
        "app".to_string()
    } else {
        parts.join("_")
    }
}

fn validate_project_name(raw_name: &str) -> Result<()> {
    let trimmed = raw_name.trim();
    if trimmed.is_empty() {
        bail!("Project name cannot be empty.");
    }
    if trimmed
        .chars()
        .any(|ch: char| ch.is_control() || ch == '/' || ch == '\\')
    {
        bail!(
            "Invalid project name '{trimmed}': project names cannot contain control characters or path separators."
        );
    }
    if trimmed.starts_with(|ch: char| ch.is_ascii_digit()) {
        bail!(
            "Invalid project name '{trimmed}': project names cannot start with a digit (use --name <valid_name> to override)."
        );
    }
    if !trimmed.chars().any(|ch: char| ch.is_ascii_alphabetic()) {
        bail!(
            "Invalid project name '{trimmed}': project names must contain at least one ASCII letter."
        );
    }
    let snake_name = to_snake_case(trimmed);
    if snake_name.starts_with(|ch: char| ch.is_ascii_digit()) {
        bail!(
            "Invalid project name '{trimmed}': sanitized package identifier '{snake_name}' cannot start with a digit."
        );
    }
    Ok(())
}

fn derive_directory_name(canonical_path: &Path, raw_path: &Path) -> Option<String> {
    if let Some(name) = canonical_path
        .file_name()
        .and_then(|segment| segment.to_str())
        .filter(|segment| !segment.is_empty())
    {
        return Some(name.to_string());
    }
    raw_path
        .components()
        .rev()
        .find_map(|component| match component {
            std::path::Component::Normal(segment) => segment
                .to_str()
                .filter(|val| !val.is_empty())
                .map(ToString::to_string),
            _ => None,
        })
}

fn is_valid_solix_identifier(ident: &str) -> bool {
    let mut chars = ident.chars();
    let Some(first_ch) = chars.next() else {
        return false;
    };
    (first_ch.is_ascii_alphabetic() || first_ch == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn parse_entrypoint_symbol(raw_entry: &str, role_label: &str) -> Result<(String, String)> {
    let trimmed = raw_entry.trim();
    let Some((raw_class, raw_method)) = trimmed.split_once("::") else {
        bail!("Invalid {role_label} entrypoint '{raw_entry}': expected 'ClassName::method_name'.");
    };
    let class_name = raw_class.rsplit('.').next().unwrap_or(raw_class).trim();
    let method_name = raw_method.trim();
    if !is_valid_solix_identifier(class_name) || !is_valid_solix_identifier(method_name) {
        bail!(
            "Invalid {role_label} entrypoint '{raw_entry}': class and method must be valid Solix identifiers."
        );
    }
    Ok((class_name.to_string(), method_name.to_string()))
}

/// Executes `solix new` or delegates `solix new native`.
///
/// # Errors
/// Returns an error if required arguments are missing, existing files conflict without
/// `--force`, or filesystem scaffolding fails.
pub fn execute_new(args: NewArgs) -> Result<()> {
    if let Some(subcmd) = args.subcommand {
        return match subcmd {
            NewSubcommand::Package(package_args) => execute_new_package(package_args),
            NewSubcommand::Native(native_args) => execute_new_native(native_args),
        };
    }

    let Some(raw_target_path) = args.path else {
        bail!(
            "Missing required project path. Usage: `solix new package <PATH>` or `solix new native <NAME>`"
        );
    };

    execute_new_package(NewPackageArgs {
        path: raw_target_path,
        name: args.name,
        version: args.version,
        description: args.description,
        license: args.license,
        authors: args.authors,
        main: args.main,
        test: args.test,
        lib: args.lib,
        native: args.native,
        no_native: args.no_native,
        no_std: args.no_std,
        deps: args.deps,
        ci: args.ci,
        force: args.force,
    })
}

/// Executes `solix new package <path>`.
///
/// # Errors
/// Returns an error if existing files conflict without `--force`, or filesystem scaffolding fails.
pub fn execute_new_package(args: NewPackageArgs) -> Result<()> {
    let raw_target_path = args.path;

    let target_path = solix_common::canonicalize_host_path(&raw_target_path)
        .unwrap_or_else(|_| raw_target_path.clone());
    let fallback_name = derive_directory_name(&target_path, &raw_target_path)
        .unwrap_or_else(|| "untitled".to_string());
    let project_name = args
        .name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(&fallback_name)
        .to_string();
    validate_project_name(&project_name)?;

    let (main_class_ident, main_method_ident) = if args.lib {
        ("Main".to_string(), "main".to_string())
    } else {
        parse_entrypoint_symbol(&args.main, "main")?
    };
    let (test_class_ident, test_method_ident) = parse_entrypoint_symbol(&args.test, "test")?;

    if let Some(existing_manifest) = find_manifest_path(&target_path)
        && !args.force
    {
        bail!(
            "Target directory '{}' already contains a Solix project ({}). Use --force to overwrite.",
            target_path.display(),
            existing_manifest
                .file_name()
                .and_then(|val| val.to_str())
                .unwrap_or("manifest.yaml")
        );
    }

    let include_native = args.native.is_some() && !args.no_native;
    let native_lang = if include_native {
        Some(NativeLanguage::parse(
            args.native.as_deref().unwrap_or("rust"),
        )?)
    } else {
        None
    };

    let mut parsed_deps = parse_dependency_flags(&args.deps);
    if !args.no_std && !parsed_deps.contains_key("solix") {
        parsed_deps.insert(
            "solix".to_string(),
            crate::assets::default_bundled_solix_version(),
        );
    }
    let safe_snake_name = to_snake_case(&project_name);
    let bridge_folder_name = format!("{safe_snake_name}_bridge");

    fs::create_dir_all(target_path.join("src"))?;
    fs::create_dir_all(target_path.join("tests"))?;
    fs::create_dir_all(target_path.join("resources"))?;
    if include_native {
        let bin_dir = target_path.join("bin");
        for triple in &[
            "x86_64-unknown-linux-gnu",
            "aarch64-unknown-linux-gnu",
            "x86_64-pc-windows-msvc",
            "x86_64-apple-darwin",
            "aarch64-apple-darwin",
        ] {
            let triple_dir = bin_dir.join(triple);
            fs::create_dir_all(&triple_dir)?;
            fs::write(triple_dir.join(".gitkeep"), "")?;
        }
    }
    let safe_comment_name = sanitize_single_line_comment(&project_name);
    fs::write(
        target_path.join("resources").join("config.txt"),
        format!("# Solix resources directory for {safe_comment_name}\n"),
    )?;
    fs::write(
        target_path.join(".gitignore"),
        "/build/\n*.slxb\n*.slxarc\n*.slxp\n",
    )?;

    let manifest_yaml = render_project_manifest_yaml(&ProjectManifestRenderSpec {
        project_name: &project_name,
        version: &args.version,
        description: &args.description,
        license: &args.license,
        authors: &args.authors,
        main_entry: args.main.trim(),
        test_entry: args.test.trim(),
        is_library: args.lib,
        native_key: native_lang.map(|_| bridge_folder_name.as_str()),
        dependencies: &parsed_deps,
    });
    fs::write(target_path.join("manifest.yaml"), manifest_yaml)?;

    write_project_solix_sources(&SolixSourceScaffoldSpec {
        target_path: &target_path,
        project_name: &project_name,
        safe_snake_name: &safe_snake_name,
        main_class: &main_class_ident,
        main_method: &main_method_ident,
        test_class: &test_class_ident,
        test_method: &test_method_ident,
        is_library: args.lib,
        include_native,
        has_solix_std: parsed_deps.contains_key("solix"),
    })?;

    if let Some(lang) = native_lang {
        let native_dir = target_path.join("natives").join(&bridge_folder_name);
        scaffold_native_directory(&NativeScaffoldSpec {
            target_dir: &native_dir,
            package_name: &bridge_folder_name,
            fn_name: "fast_add",
            solix_symbol: "MathBridge::fast_add",
            c_symbol_prefix: &bridge_folder_name,
            version: &args.version,
            description: &format!("Dual-mode native bridge for {project_name}"),
            license: &args.license,
            authors: &args.authors,
            lang,
            force: args.force,
        })?;
    } else {
        fs::create_dir_all(target_path.join("natives"))?;
        fs::write(target_path.join("natives").join(".gitkeep"), "")?;
    }

    if args.ci {
        let workflows_dir = target_path.join(".github").join("workflows");
        fs::create_dir_all(&workflows_dir)?;
        let workflow_yaml = format!(
            "name: Release\n\non:\n  push:\n    tags:\n      - \"v*\"\n\npermissions:\n  contents: write\n\njobs:\n  release:\n    uses: Jehudme/solix-language/.github/workflows/reusable-package-release.yml@{}\n",
            crate::DEFAULT_FFI_GIT_TAG
        );
        fs::write(workflows_dir.join("release.yml"), workflow_yaml)?;
    }

    println!(
        "Initialized Solix project '{project_name}' at '{}'",
        target_path.display()
    );
    Ok(())
}

/// Executes `solix new native <name>`, scaffolding a standalone/dual-mode C, C++, or Rust library
/// and optionally registering it into `<project>/manifest.yaml`.
///
/// # Errors
/// Returns an error if the language is invalid, `--project` lacks a YAML manifest, target files
/// already exist without `--force`, or writing/updating files fails.
pub fn execute_new_native(args: NewNativeArgs) -> Result<()> {
    let lang = NativeLanguage::parse(&args.lang)?;
    validate_project_name(&args.name)?;
    if let Some(explicit_pkg_name) = args
        .package_name
        .as_deref()
        .map(str::trim)
        .filter(|val| !val.is_empty())
    {
        validate_project_name(explicit_pkg_name)?;
    }
    let package_name = args
        .package_name
        .as_deref()
        .map(str::trim)
        .filter(|val| !val.is_empty())
        .map(to_snake_case)
        .unwrap_or_else(|| to_snake_case(&args.name));
    let class_prefix = format!("{}Native", to_pascal_case(&args.name));
    let solix_symbol = format!("{class_prefix}::add");

    let cwd = std::env::current_dir().context("failed to read current working directory")?;
    let explicit_project_root = args
        .project
        .as_ref()
        .map(|path_arg| resolve_abs_path(&cwd, path_arg));

    let detected_project_root = match explicit_project_root {
        Some(ref root) => {
            if find_manifest_path(root).is_none() {
                bail!(
                    "Specified --project directory '{}' does not contain manifest.yaml (or manifest.toml)",
                    root.display()
                );
            }
            Some(root.clone())
        }
        None if args.output.is_none() && find_manifest_path(&cwd).is_some() => Some(cwd.clone()),
        None => None,
    };

    let native_dir = match &args.output {
        Some(out_path) => resolve_abs_path(&cwd, out_path),
        None => match &detected_project_root {
            Some(project_root) => project_root.join("natives").join(&package_name),
            None => cwd.join(&package_name),
        },
    };

    scaffold_native_directory(&NativeScaffoldSpec {
        target_dir: &native_dir,
        package_name: &package_name,
        fn_name: "add",
        solix_symbol: &solix_symbol,
        c_symbol_prefix: &package_name,
        version: &args.version,
        description: &args.description,
        license: &args.license,
        authors: &args.authors,
        lang,
        force: args.force,
    })?;

    if !args.no_register
        && let Some(ref project_root) = detected_project_root
    {
        register_native_in_manifest(
            project_root,
            &package_name,
            &native_dir,
            &args.profiles,
            &args.platforms,
        )?;
    }

    println!(
        "Initialized {} native project '{}' at '{}'",
        lang.label(),
        package_name,
        native_dir.display()
    );
    Ok(())
}

fn resolve_abs_path(base: &Path, input: &Path) -> PathBuf {
    if input.is_absolute() {
        input.to_path_buf()
    } else {
        base.join(input)
    }
}

fn parse_dependency_flags(deps: &[String]) -> BTreeMap<String, String> {
    let mut parsed = BTreeMap::new();
    for raw_item in deps {
        let (dep_name, dep_ver) = if let Some((left, right)) = raw_item.split_once('@') {
            (left, right)
        } else if let Some((left, right)) = raw_item.split_once(':') {
            (left, right)
        } else if let Some((left, right)) = raw_item.split_once('=') {
            (left, right)
        } else {
            (raw_item.as_str(), "*")
        };
        let cleaned_name = dep_name.trim();
        let cleaned_ver = dep_ver.trim();
        if !cleaned_name.is_empty() {
            parsed.insert(
                cleaned_name.to_string(),
                if cleaned_ver.is_empty() {
                    "*".to_string()
                } else {
                    cleaned_ver.to_string()
                },
            );
        }
    }
    parsed
}

struct ProjectManifestRenderSpec<'a> {
    project_name: &'a str,
    version: &'a str,
    description: &'a str,
    license: &'a str,
    authors: &'a [String],
    main_entry: &'a str,
    test_entry: &'a str,
    is_library: bool,
    native_key: Option<&'a str>,
    dependencies: &'a BTreeMap<String, String>,
}

fn render_project_manifest_yaml(spec: &ProjectManifestRenderSpec<'_>) -> String {
    let mut lines = Vec::new();

    lines.push("vars:".to_string());
    lines.push("  sources: &sources".to_string());
    lines.push("    - src".to_string());
    if !spec.dependencies.is_empty() {
        lines.push("  dependencies: &dependencies".to_string());
        for (dep_name, dep_ver) in spec.dependencies {
            lines.push(format!("    {}:", yaml_key_scalar(dep_name)));
            lines.push(format!("      version: {}", yaml_quoted_scalar(dep_ver)));
            lines.push("      profile: release".to_string());
            if dep_name == "solix" {
                lines.push("      github: \"Jehudme/solix-standart\"".to_string());
            }
        }
    }
    lines.push(String::new());

    lines.push("configuration:".to_string());
    lines.push(format!("  name: {}", yaml_quoted_scalar(spec.project_name)));
    lines.push(format!("  version: {}", yaml_quoted_scalar(spec.version)));
    lines.push(format!(
        "  description: {}",
        yaml_quoted_scalar(spec.description)
    ));
    lines.push(format!("  license: {}", yaml_quoted_scalar(spec.license)));
    if spec.authors.is_empty() {
        lines.push("  authors: []".to_string());
    } else {
        lines.push("  authors:".to_string());
        for author in spec.authors {
            lines.push(format!("    - {}", yaml_quoted_scalar(author)));
        }
    }
    lines.push(String::new());

    lines.push("profiles:".to_string());
    lines.push("  release:".to_string());
    if spec.is_library {
        lines.push("    kind: library".to_string());
    } else {
        lines.push(format!(
            "    entrypoint: {}",
            yaml_quoted_scalar(spec.main_entry)
        ));
    }
    lines.extend([
        "    optimization_level: 3".to_string(),
        "    docs: true".to_string(),
        "    sources: *sources".to_string(),
        "    platforms:".to_string(),
        if spec.native_key.is_some() {
            "      - host".to_string()
        } else {
            "      - universal".to_string()
        },
    ]);
    if let Some(key) = spec.native_key {
        lines.extend([
            "    natives:".to_string(),
            format!("      {key}:"),
            "        profile: release".to_string(),
        ]);
    }
    if !spec.dependencies.is_empty() {
        lines.push("    dependencies: *dependencies".to_string());
    }
    lines.push(String::new());

    lines.push("  debug:".to_string());
    if spec.is_library {
        lines.push("    kind: library".to_string());
    } else {
        lines.push(format!(
            "    entrypoint: {}",
            yaml_quoted_scalar(spec.main_entry)
        ));
    }
    lines.extend([
        "    optimization_level: 0".to_string(),
        "    docs: false".to_string(),
        "    sources: *sources".to_string(),
        "    platforms:".to_string(),
        "      - host".to_string(),
    ]);
    if let Some(key) = spec.native_key {
        lines.extend([
            "    natives:".to_string(),
            format!("      {key}:"),
            "        profile: debug".to_string(),
        ]);
    }
    if !spec.dependencies.is_empty() {
        lines.push("    dependencies: *dependencies".to_string());
    }
    lines.push(String::new());

    lines.push("  test:".to_string());
    lines.extend([
        format!("    entrypoint: {}", yaml_quoted_scalar(spec.test_entry)),
        "    optimization_level: 0".to_string(),
        "    docs: false".to_string(),
        "    sources:".to_string(),
        "      - src".to_string(),
        "      - tests".to_string(),
        "    platforms:".to_string(),
        "      - host".to_string(),
    ]);
    if let Some(key) = spec.native_key {
        lines.extend([
            "    natives:".to_string(),
            format!("      {key}:"),
            "        profile: debug".to_string(),
        ]);
    }
    if !spec.dependencies.is_empty() {
        lines.push("    dependencies: *dependencies".to_string());
    }
    lines.push(String::new());
    lines.join("\n")
}

fn yaml_key_scalar(key: &str) -> String {
    if !key.is_empty()
        && key
            .chars()
            .all(|ch: char| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
    {
        key.to_string()
    } else {
        yaml_quoted_scalar(key)
    }
}

fn yaml_quoted_scalar(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            other if other.is_control() => {
                use std::fmt::Write;
                let _ = write!(escaped, "\\u{:04x}", other as u32);
            }
            other => escaped.push(other),
        }
    }
    format!("\"{escaped}\"")
}

fn escape_string_literal(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            other if other.is_control() => {
                use std::fmt::Write;
                let _ = write!(escaped, "\\u{:04x}", other as u32);
            }
            other => escaped.push(other),
        }
    }
    escaped
}

fn sanitize_single_line_comment(value: &str) -> String {
    value.replace(['\r', '\n'], " ")
}

fn sanitize_cmake_version(raw_version: &str) -> String {
    let trimmed = raw_version.trim().trim_start_matches(['v', 'V']);
    let core_part = trimmed
        .split('+')
        .next()
        .unwrap_or(trimmed)
        .split('-')
        .next()
        .unwrap_or(trimmed);
    let numeric_parts: Vec<&str> = core_part
        .split('.')
        .take(4)
        .take_while(|segment| {
            !segment.is_empty() && segment.chars().all(|ch: char| ch.is_ascii_digit())
        })
        .collect();
    if numeric_parts.is_empty() {
        "0.1.0".to_string()
    } else {
        numeric_parts.join(".")
    }
}

struct SolixSourceScaffoldSpec<'a> {
    target_path: &'a Path,
    project_name: &'a str,
    safe_snake_name: &'a str,
    main_class: &'a str,
    main_method: &'a str,
    test_class: &'a str,
    test_method: &'a str,
    is_library: bool,
    include_native: bool,
    has_solix_std: bool,
}

fn write_project_solix_sources(spec: &SolixSourceScaffoldSpec<'_>) -> Result<()> {
    let main_class_name = to_pascal_case(spec.project_name);
    let safe_snake_name = spec.safe_snake_name;
    let main_class = spec.main_class;
    let main_method = spec.main_method;
    let test_class = spec.test_class;
    let test_method = spec.test_method;
    let escaped_project_name = escape_string_literal(spec.project_name);
    let comment_project_name = sanitize_single_line_comment(spec.project_name);

    let main_source = if spec.include_native {
        if spec.is_library {
            format!(
                r#"package {safe_snake_name};

public class MathBridge {{
    native public static int32 fast_add(int32 left_value, int32 right_value);
}}

public class {main_class_name}Api {{
    public static int32 add_numbers(int32 value_a, int32 value_b) {{
        return MathBridge::fast_add(value_a, value_b);
    }}
}}
"#
            )
        } else {
            format!(
                r#"package {safe_snake_name};

public class MathBridge {{
    native public static int32 fast_add(int32 left_value, int32 right_value);
}}

public class {main_class} {{
    public static int32 {main_method}() {{
        int32 computed_sum = MathBridge::fast_add(15, 27);
        return computed_sum;
    }}
}}
"#
            )
        }
    } else if spec.is_library {
        format!(
            r#"package {safe_snake_name};

public class {main_class_name}Api {{
    public static int32 add_numbers(int32 value_a, int32 value_b) {{
        return value_a + value_b;
    }}
}}
"#
        )
    } else if spec.has_solix_std {
        format!(
            r#"package {safe_snake_name};

import solix.io.Console;

public class {main_class} {{
    public static int32 {main_method}() {{
        // Entry point for the '{comment_project_name}' Solix application.
        Console::println("Hello from {escaped_project_name}!");
        return 0;
    }}
}}
"#
        )
    } else {
        format!(
            r#"package {safe_snake_name};

public class {main_class} {{
    public static int32 {main_method}() {{
        // Freestanding entry point for '{comment_project_name}' (--no-std).
        return 0;
    }}
}}
"#
        )
    };

    let main_filename = if spec.is_library {
        "lib.slx".to_string()
    } else {
        "main.slx".to_string()
    };
    fs::write(
        spec.target_path.join("src").join(main_filename),
        main_source,
    )?;

    let test_source = if spec.is_library {
        format!(
            r#"package {safe_snake_name}.tests;

import {safe_snake_name}.{main_class_name}Api;

public class {test_class} {{
    public static int32 {test_method}() {{
        int32 sum_result = {main_class_name}Api::add_numbers(10, 32);
        if (sum_result != 42) {{
            return 1;
        }}
        return 0;
    }}
}}
"#
        )
    } else {
        let expected_exit_code = if spec.include_native { 42 } else { 0 };
        format!(
            r#"package {safe_snake_name}.tests;

import {safe_snake_name}.{main_class};

public class {test_class} {{
    public static int32 {test_method}() {{
        int32 exit_code = {main_class}::{main_method}();
        if (exit_code != {expected_exit_code}) {{
            return 1;
        }}
        return 0;
    }}
}}
"#
        )
    };

    fs::write(
        spec.target_path.join("tests").join("test_main.slx"),
        test_source,
    )?;
    Ok(())
}

struct NativeScaffoldSpec<'a> {
    target_dir: &'a Path,
    package_name: &'a str,
    fn_name: &'a str,
    solix_symbol: &'a str,
    c_symbol_prefix: &'a str,
    version: &'a str,
    description: &'a str,
    license: &'a str,
    authors: &'a [String],
    lang: NativeLanguage,
    force: bool,
}

fn scaffold_native_directory(spec: &NativeScaffoldSpec<'_>) -> Result<()> {
    let target = spec.target_dir;
    let sentinel = match spec.lang {
        NativeLanguage::Rust => target.join("Cargo.toml"),
        NativeLanguage::CLang | NativeLanguage::Cpp => target.join("CMakeLists.txt"),
    };
    if !spec.force && sentinel.exists() {
        bail!(
            "Native directory '{}' already exists (found '{}'). Use --force to overwrite.",
            target.display(),
            sentinel.display()
        );
    }

    match spec.lang {
        NativeLanguage::Rust => write_rust_native_template(spec),
        NativeLanguage::CLang => write_c_native_template(spec),
        NativeLanguage::Cpp => write_cpp_native_template(spec),
    }
}

fn rust_ffi_dependency_spec() -> String {
    let tag = DEFAULT_FFI_GIT_TAG.trim();
    if tag.starts_with('v') {
        format!(
            "solix-ffi = {{ git = \"https://github.com/Jehudme/solix-language.git\", tag = \"{tag}\", optional = true }}"
        )
    } else {
        format!(
            "solix-ffi = {{ git = \"https://github.com/Jehudme/solix-language.git\", branch = \"{tag}\", optional = true }}"
        )
    }
}

fn write_rust_native_template(spec: &NativeScaffoldSpec<'_>) -> Result<()> {
    let src_dir = spec.target_dir.join("src");
    fs::create_dir_all(&src_dir)?;
    fs::write(spec.target_dir.join(".gitignore"), "/target/\n")?;

    let mut author_entries = String::new();
    if !spec.authors.is_empty() {
        let joined: Vec<String> = spec
            .authors
            .iter()
            .map(|item| format!("\"{}\"", escape_string_literal(item)))
            .collect();
        author_entries = format!("authors = [{}]\n", joined.join(", "));
    }

    let cargo_toml = format!(
        r#"[package]
name = "{pkg}"
version = "{ver}"
edition = "2024"
description = "{desc}"
license = "{lic}"
{authors}
[workspace]

[lib]
name = "__native_{pkg}"
crate-type = ["cdylib", "rlib"]

[features]
solix-native = ["dep:solix-ffi"]

[dependencies]
{ffi_dep}
"#,
        pkg = spec.package_name,
        ver = escape_string_literal(spec.version),
        desc = escape_string_literal(spec.description),
        lic = escape_string_literal(spec.license),
        authors = author_entries,
        ffi_dep = rust_ffi_dependency_spec(),
    );
    fs::write(spec.target_dir.join("Cargo.toml"), cargo_toml)?;

    let lib_rs = format!(
        r#"//! Dual-mode Rust library and Solix native extension (`{pkg}`).
//!
//! - Standard Cargo build (`cargo build` / `cargo test`): compiles as a regular Rust library.
//! - Solix native plugin build (`--features solix-native`, passed automatically by `solix build`):
//!   exports `solix_register_natives` using `solix_ffi`.

/// Core library function usable directly from Rust without Solix runtime dependencies.
#[must_use]
pub fn {fn_name}(left_value: i32, right_value: i32) -> i32 {{
    left_value + right_value
}}

#[cfg(feature = "solix-native")]
mod solix_bridge {{
    use solix_ffi::{{SolixCValue, solix_export}};
    use std::ffi::c_void;

    #[unsafe(no_mangle)]
    pub unsafe extern "C-unwind" fn solix_native_entry(
        _vm_context: *mut c_void,
        arguments: *const SolixCValue,
        argument_count: u32,
        _out_error: *mut SolixCValue,
    ) -> SolixCValue {{
        if argument_count < 2 || arguments.is_null() {{
            return SolixCValue::from_i32(0);
        }}
        let left_value = unsafe {{ (*arguments.add(0)).as_i32() }};
        let right_value = unsafe {{ (*arguments.add(1)).as_i32() }};
        SolixCValue::from_i32(super::{fn_name}(left_value, right_value))
    }}

    solix_export! {{
        "{symbol}" => solix_native_entry,
    }}
}}

#[cfg(test)]
mod tests {{
    use super::*;

    #[test]
    fn test_{fn_name}_standalone() {{
        assert_eq!({fn_name}(15, 27), 42);
    }}
}}
"#,
        pkg = spec.package_name,
        fn_name = spec.fn_name,
        symbol = spec.solix_symbol,
    );
    fs::write(src_dir.join("lib.rs"), lib_rs)?;
    Ok(())
}

fn cmake_fetchcontent_ffi_block() -> String {
    let git_tag = DEFAULT_FFI_GIT_TAG.trim();
    format!(
        r#"    include(FetchContent)
    if(DEFINED ENV{{SOLIX_FFI_SOURCE_DIR}} AND EXISTS "$ENV{{SOLIX_FFI_SOURCE_DIR}}/CMakeLists.txt")
        file(TO_CMAKE_PATH "$ENV{{SOLIX_FFI_SOURCE_DIR}}" SOLIX_FFI_LOCAL_DIR)
        FetchContent_Declare(
            solix_ffi
            SOURCE_DIR "${{SOLIX_FFI_LOCAL_DIR}}"
        )
    else()
        FetchContent_Declare(
            solix_ffi
            GIT_REPOSITORY https://github.com/Jehudme/solix-language.git
            GIT_TAG        {git_tag}
            SOURCE_SUBDIR  ffi/c
            GIT_SHALLOW    TRUE
        )
    endif()
    FetchContent_MakeAvailable(solix_ffi)"#
    )
}

fn write_c_native_template(spec: &NativeScaffoldSpec<'_>) -> Result<()> {
    let include_dir = spec.target_dir.join("include");
    let src_dir = spec.target_dir.join("src");
    let tests_dir = spec.target_dir.join("tests");
    fs::create_dir_all(&include_dir)?;
    fs::create_dir_all(&src_dir)?;
    fs::create_dir_all(&tests_dir)?;
    fs::write(spec.target_dir.join(".gitignore"), "/build/\n")?;

    let pkg = spec.package_name;
    let c_fn = format!("{}_{}", spec.c_symbol_prefix, spec.fn_name);
    let header_guard = format!("{}_H", pkg.to_ascii_uppercase());

    let cmakelists = format!(
        r#"cmake_minimum_required(VERSION 3.20)
project({pkg} VERSION {ver} DESCRIPTION "{desc}" LANGUAGES C)

set(CMAKE_C_STANDARD 11)
set(CMAKE_C_STANDARD_REQUIRED ON)
set(CMAKE_C_EXTENSIONS OFF)

option(SOLIX_NATIVE_BUILD "Build as a Solix VM native shared library plugin" OFF)
option(BUILD_TESTING "Build standalone unit tests" ON)

if(SOLIX_NATIVE_BUILD)
{fetch_block}

    add_library(__native_{pkg} SHARED
        src/{pkg}.c
        src/solix_bridge.c
    )
    set_target_properties(__native_{pkg} PROPERTIES OUTPUT_NAME "__native_{pkg}")
    target_link_libraries(__native_{pkg} PRIVATE solix::ffi)
    target_compile_definitions(__native_{pkg} PRIVATE SOLIX_NATIVE_BUILD=1)
    target_include_directories(__native_{pkg} PUBLIC
        "${{CMAKE_CURRENT_SOURCE_DIR}}/include"
    )
else()
    add_library({pkg}
        src/{pkg}.c
    )
    if(BUILD_TESTING)
        enable_testing()
        add_executable({pkg}_tests tests/test_{pkg}.c)
        target_link_libraries({pkg}_tests PRIVATE {pkg})
        add_test(NAME {pkg}_unit_tests COMMAND {pkg}_tests)
    endif()
    target_include_directories({pkg} PUBLIC
        "${{CMAKE_CURRENT_SOURCE_DIR}}/include"
    )
endif()
"#,
        pkg = pkg,
        ver = sanitize_cmake_version(spec.version),
        desc = escape_string_literal(spec.description),
        fetch_block = cmake_fetchcontent_ffi_block(),
    );
    fs::write(spec.target_dir.join("CMakeLists.txt"), cmakelists)?;

    let header_h = format!(
        r#"#ifndef {header_guard}
#define {header_guard}

#include <stdint.h>

#ifdef __cplusplus
extern "C" {{
#endif

int32_t {c_fn}(int32_t left_value, int32_t right_value);

#ifdef __cplusplus
}}
#endif

#endif /* {header_guard} */
"#
    );
    fs::write(include_dir.join(format!("{pkg}.h")), header_h)?;

    let impl_c = format!(
        r#"#include "{pkg}.h"

int32_t {c_fn}(int32_t left_value, int32_t right_value) {{
    return left_value + right_value;
}}
"#
    );
    fs::write(src_dir.join(format!("{pkg}.c")), impl_c)?;

    let bridge_c = format!(
        r#"#include "solix_ffi.h"
#include "{pkg}.h"

static SolixCValue bridge_native_entry(
    void* raw_vm_context,
    const SolixCValue* arguments,
    uint32_t argument_count,
    SolixCValue* out_error
) {{
    (void)raw_vm_context;
    (void)out_error;
    if (argument_count < 2 || arguments == NULL) {{
        return solix_cvalue_i32(0);
    }}
    int32_t left_value = solix_cvalue_as_i32(arguments[0]);
    int32_t right_value = solix_cvalue_as_i32(arguments[1]);
    return solix_cvalue_i32({c_fn}(left_value, right_value));
}}

static const SolixNativeEntry {upper_pkg}_NATIVE_ENTRIES[] = {{
    {{"{symbol}", bridge_native_entry}},
}};

SOLIX_REGISTER_MODULE({upper_pkg}_NATIVE_ENTRIES)
"#,
        pkg = pkg,
        c_fn = c_fn,
        upper_pkg = pkg.to_ascii_uppercase(),
        symbol = spec.solix_symbol,
    );
    fs::write(src_dir.join("solix_bridge.c"), bridge_c)?;

    let test_c = format!(
        r#"#include "{pkg}.h"
#include <stdio.h>

int main(void) {{
    int32_t computed = {c_fn}(15, 27);
    if (computed != 42) {{
        fprintf(stderr, "Expected 42, got %d\n", computed);
        return 1;
    }}
    return 0;
}}
"#
    );
    fs::write(tests_dir.join(format!("test_{pkg}.c")), test_c)?;
    Ok(())
}

fn write_cpp_native_template(spec: &NativeScaffoldSpec<'_>) -> Result<()> {
    let include_dir = spec.target_dir.join("include");
    let src_dir = spec.target_dir.join("src");
    let tests_dir = spec.target_dir.join("tests");
    fs::create_dir_all(&include_dir)?;
    fs::create_dir_all(&src_dir)?;
    fs::create_dir_all(&tests_dir)?;
    fs::write(spec.target_dir.join(".gitignore"), "/build/\n")?;

    let pkg = spec.package_name;
    let ns_name = pkg;
    let fn_name = spec.fn_name;
    let header_guard = format!("{}_HPP", pkg.to_ascii_uppercase());

    let cmakelists = format!(
        r#"cmake_minimum_required(VERSION 3.20)
project({pkg} VERSION {ver} DESCRIPTION "{desc}" LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

option(SOLIX_NATIVE_BUILD "Build as a Solix VM native shared library plugin" OFF)
option(BUILD_TESTING "Build standalone unit tests" ON)

if(SOLIX_NATIVE_BUILD)
{fetch_block}

    add_library(__native_{pkg} SHARED
        src/{pkg}.cpp
        src/solix_bridge.cpp
    )
    set_target_properties(__native_{pkg} PROPERTIES OUTPUT_NAME "__native_{pkg}")
    target_link_libraries(__native_{pkg} PRIVATE solix::ffi)
    target_compile_definitions(__native_{pkg} PRIVATE SOLIX_NATIVE_BUILD=1)
    target_include_directories(__native_{pkg} PUBLIC
        "${{CMAKE_CURRENT_SOURCE_DIR}}/include"
    )
else()
    add_library({pkg}
        src/{pkg}.cpp
    )
    if(BUILD_TESTING)
        enable_testing()
        add_executable({pkg}_tests tests/test_{pkg}.cpp)
        target_link_libraries({pkg}_tests PRIVATE {pkg})
        add_test(NAME {pkg}_unit_tests COMMAND {pkg}_tests)
    endif()
    target_include_directories({pkg} PUBLIC
        "${{CMAKE_CURRENT_SOURCE_DIR}}/include"
    )
endif()
"#,
        pkg = pkg,
        ver = sanitize_cmake_version(spec.version),
        desc = escape_string_literal(spec.description),
        fetch_block = cmake_fetchcontent_ffi_block(),
    );
    fs::write(spec.target_dir.join("CMakeLists.txt"), cmakelists)?;

    let header_hpp = format!(
        r#"#ifndef {header_guard}
#define {header_guard}

#include <cstdint>

namespace {ns_name} {{

std::int32_t {fn_name}(std::int32_t left_value, std::int32_t right_value);

}} // namespace {ns_name}

#endif // {header_guard}
"#
    );
    fs::write(include_dir.join(format!("{pkg}.hpp")), header_hpp)?;

    let impl_cpp = format!(
        r#"#include "{pkg}.hpp"

namespace {ns_name} {{

std::int32_t {fn_name}(std::int32_t left_value, std::int32_t right_value) {{
    return left_value + right_value;
}}

}} // namespace {ns_name}
"#
    );
    fs::write(src_dir.join(format!("{pkg}.cpp")), impl_cpp)?;

    let bridge_cpp = format!(
        r#"#include "solix_ffi.h"
#include "{pkg}.hpp"

static SolixCValue bridge_native_entry(
    void* raw_vm_context,
    const SolixCValue* arguments,
    uint32_t argument_count,
    SolixCValue* out_error
) {{
    (void)raw_vm_context;
    (void)out_error;
    if (argument_count < 2 || arguments == nullptr) {{
        return solix_cvalue_i32(0);
    }}
    std::int32_t left_value = solix_cvalue_as_i32(arguments[0]);
    std::int32_t right_value = solix_cvalue_as_i32(arguments[1]);
    return solix_cvalue_i32({ns_name}::{fn_name}(left_value, right_value));
}}

static const SolixNativeEntry {upper_pkg}_NATIVE_ENTRIES[] = {{
    {{"{symbol}", bridge_native_entry}},
}};

SOLIX_REGISTER_MODULE({upper_pkg}_NATIVE_ENTRIES)
"#,
        pkg = pkg,
        ns_name = ns_name,
        fn_name = fn_name,
        upper_pkg = pkg.to_ascii_uppercase(),
        symbol = spec.solix_symbol,
    );
    fs::write(src_dir.join("solix_bridge.cpp"), bridge_cpp)?;

    let test_cpp = format!(
        r#"#include "{pkg}.hpp"
#include <iostream>

int main() {{
    const std::int32_t computed = {ns_name}::{fn_name}(15, 27);
    if (computed != 42) {{
        std::cerr << "Expected 42, got " << computed << "\n";
        return 1;
    }}
    return 0;
}}
"#
    );
    fs::write(tests_dir.join(format!("test_{pkg}.cpp")), test_cpp)?;
    Ok(())
}

fn register_native_in_manifest(
    project_root: &Path,
    package_name: &str,
    native_dir: &Path,
    requested_profiles: &[String],
    requested_platforms: &[String],
) -> Result<()> {
    let manifest_path = find_manifest_path(project_root).ok_or_else(|| {
        anyhow::anyhow!(
            "Cannot register native project in '{}': manifest.yaml not found",
            project_root.display()
        )
    })?;

    if manifest_path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("toml"))
    {
        bail!(
            "Project '{}' uses legacy manifest.toml; migrate it to manifest.yaml to register new natives via `solix new native`.",
            project_root.display()
        );
    }

    let mut manifest =
        ProjectManifest::from_file(&manifest_path).map_err(|error| anyhow::anyhow!("{error}"))?;

    let default_expected_dir = project_root.join("natives").join(package_name);
    let custom_rel_path = if native_dir == default_expected_dir {
        None
    } else {
        Some(compute_relative_forward_path(project_root, native_dir))
    };

    let target_profiles: Vec<String> = if requested_profiles.is_empty() {
        ["release", "debug", "test"]
            .into_iter()
            .filter(|prof| manifest.profiles.contains_key(*prof))
            .map(ToString::to_string)
            .collect()
    } else if requested_profiles
        .iter()
        .any(|prof| prof.trim().eq_ignore_ascii_case("all"))
    {
        manifest.profiles.keys().cloned().collect()
    } else {
        requested_profiles
            .iter()
            .map(|prof| prof.trim().to_string())
            .filter(|prof| !prof.is_empty())
            .collect()
    };

    if target_profiles.is_empty() {
        bail!(
            "No target profile found in '{}' to register native module.",
            manifest_path.display()
        );
    }

    for target_profile_name in &target_profiles {
        let Some(profile_configuration) = manifest.profiles.get_mut(target_profile_name) else {
            bail!(
                "Profile '{}' does not exist in '{}'",
                target_profile_name,
                manifest_path.display()
            );
        };
        if !requested_platforms.is_empty() {
            profile_configuration.platforms = Some(requested_platforms.to_vec());
        }
        let native_profile_name = if target_profile_name == "debug" || target_profile_name == "test"
        {
            "debug"
        } else {
            "release"
        };
        profile_configuration.natives.insert(
            package_name.to_string(),
            NativeTargetConfig {
                path: custom_rel_path.clone(),
                profile: Some(native_profile_name.to_string()),
                platforms: None,
                flags: Vec::new(),
                strategy: None,
                docker: None,
                docker_image: None,
            },
        );
    }

    let serialized = manifest
        .to_yaml_string()
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    fs::write(&manifest_path, serialized)?;
    Ok(())
}

fn compute_relative_forward_path(base_dir: &Path, target_dir: &Path) -> String {
    if let Ok(rel) = target_dir.strip_prefix(base_dir) {
        return rel.display().to_string().replace('\\', "/");
    }
    target_dir.display().to_string().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn default_package_args(path: PathBuf) -> NewPackageArgs {
        NewPackageArgs {
            path,
            name: None,
            version: "0.1.0".to_string(),
            description: "A Solix package".to_string(),
            license: "Apache-2.0".to_string(),
            authors: Vec::new(),
            main: "Main::main".to_string(),
            test: "TestRunner::test".to_string(),
            lib: false,
            native: None,
            no_native: false,
            no_std: true,
            deps: Vec::new(),
            ci: false,
            force: false,
        }
    }

    #[test]
    fn test_new_dot_derives_name_from_canonical_directory() {
        let temp = tempdir().expect("create tempdir");
        let project_dir = temp.path().join("my_dot_project");
        fs::create_dir_all(&project_dir).expect("create project dir");

        let dot_path = project_dir.join(".");
        execute_new_package(default_package_args(dot_path)).expect("solix new . should succeed");

        let manifest = ProjectManifest::from_file(project_dir.join("manifest.yaml"))
            .expect("manifest.yaml should parse");
        assert_eq!(manifest.name(), "my_dot_project");
        assert_ne!(manifest.name(), "untitled");
    }

    #[test]
    fn test_digit_leading_project_name_is_rejected() {
        let temp = tempdir().expect("create tempdir");

        let dir_err = execute_new_package(default_package_args(temp.path().join("123app")))
            .expect_err("digit-leading directory name must be rejected");
        assert!(
            dir_err.to_string().contains("digit"),
            "unexpected error: {dir_err}"
        );

        let mut override_args = default_package_args(temp.path().join("valid_dir"));
        override_args.name = Some("9lives".to_string());
        let name_err =
            execute_new_package(override_args).expect_err("digit-leading --name must be rejected");
        assert!(
            name_err.to_string().contains("digit"),
            "unexpected error: {name_err}"
        );

        let native_err = execute_new_native(NewNativeArgs {
            name: "42native".to_string(),
            project: None,
            package_name: None,
            version: "0.1.0".to_string(),
            lang: "rust".to_string(),
            output: Some(temp.path().join("native_out")),
            platforms: Vec::new(),
            profiles: Vec::new(),
            description: "Test".to_string(),
            license: "Apache-2.0".to_string(),
            authors: Vec::new(),
            no_register: true,
            force: false,
        })
        .expect_err("digit-leading native name must be rejected");
        assert!(
            native_err.to_string().contains("digit"),
            "unexpected error: {native_err}"
        );
    }

    #[test]
    fn test_default_generated_test_passes_out_of_the_box() {
        let temp = tempdir().expect("create tempdir");
        let project_dir = temp.path().join("passing_app");

        execute_new_package(default_package_args(project_dir.clone()))
            .expect("scaffold default app");

        let main_slx = fs::read_to_string(project_dir.join("src").join("main.slx"))
            .expect("read src/main.slx");
        assert!(
            main_slx.contains("return 0;"),
            "default non-native Main::main() must return 0:\n{main_slx}"
        );

        let test_slx = fs::read_to_string(project_dir.join("tests").join("test_main.slx"))
            .expect("read test_main.slx");
        assert!(
            test_slx.contains("int32 exit_code = Main::main();"),
            "default test must invoke Main::main():\n{test_slx}"
        );
        assert!(
            test_slx.contains("if (exit_code != 0)"),
            "default non-native test must check for exit_code != 0:\n{test_slx}"
        );
        assert!(
            !test_slx.contains("exit_code != 42"),
            "default non-native test must not assert exit_code == 42:\n{test_slx}"
        );

        let native_dir = temp.path().join("passing_native_app");
        let mut native_args = default_package_args(native_dir.clone());
        native_args.native = Some("rust".to_string());
        execute_new_package(native_args).expect("scaffold native app");

        let native_test_slx = fs::read_to_string(native_dir.join("tests").join("test_main.slx"))
            .expect("read native test_main.slx");
        assert!(
            native_test_slx.contains("if (exit_code != 42)"),
            "native app test must match fast_add(15, 27) == 42:\n{native_test_slx}"
        );
    }

    #[test]
    fn test_custom_main_and_test_entrypoints_are_respected() {
        let temp = tempdir().expect("create tempdir");
        let project_dir = temp.path().join("custom_entry_app");

        let mut args = default_package_args(project_dir.clone());
        args.main = "AppEntry::start".to_string();
        args.test = "SuiteRunner::verify".to_string();
        execute_new_package(args).expect("scaffold custom entrypoint app");

        let manifest =
            ProjectManifest::from_file(project_dir.join("manifest.yaml")).expect("parse manifest");
        assert_eq!(
            manifest.main_entrypoint().as_deref(),
            Some("AppEntry::start")
        );
        assert_eq!(
            manifest.test_entrypoint().as_deref(),
            Some("SuiteRunner::verify")
        );

        let main_slx = fs::read_to_string(project_dir.join("src").join("main.slx"))
            .expect("read src/main.slx");
        assert!(main_slx.contains("public class AppEntry"));
        assert!(main_slx.contains("public static int32 start()"));

        let test_slx = fs::read_to_string(project_dir.join("tests").join("test_main.slx"))
            .expect("read tests/test_main.slx");
        assert!(test_slx.contains("import custom_entry_app.AppEntry;"));
        assert!(test_slx.contains("AppEntry::start()"));
        assert!(test_slx.contains("if (exit_code != 0)"));
        assert!(test_slx.contains("public class SuiteRunner"));
        assert!(test_slx.contains("public static int32 verify()"));
    }

    #[test]
    fn test_yaml_and_solix_string_escaping() {
        let temp = tempdir().expect("create tempdir");
        let project_dir = temp.path().join("escaped_app");

        let mut args = default_package_args(project_dir.clone());
        args.no_std = false;
        args.name = Some("escaped: \"app\"".to_string());
        args.description = "Line 1\nLine \"2\": \\slash".to_string();
        args.authors = vec!["Jane \"Dev\" Doe".to_string()];
        execute_new_package(args).expect("scaffold project with special characters");

        let manifest = ProjectManifest::from_file(project_dir.join("manifest.yaml"))
            .expect("manifest.yaml with escaped strings must parse");
        assert_eq!(manifest.name(), "escaped: \"app\"");
        assert_eq!(manifest.authors(), &["Jane \"Dev\" Doe"]);

        let main_slx =
            fs::read_to_string(project_dir.join("src").join("main.slx")).expect("read main.slx");
        assert!(
            main_slx.contains(r#"Console::println("Hello from escaped: \"app\"!");"#),
            "Solix string literal must be properly escaped:\n{main_slx}"
        );
    }

    #[test]
    fn test_semver_prerelease_cmake_sanitization() {
        assert_eq!(sanitize_cmake_version("1.0.0-alpha.1+build"), "1.0.0");
        assert_eq!(sanitize_cmake_version("v2.3.4-rc.2"), "2.3.4");
        assert_eq!(sanitize_cmake_version("1.2.3.4+meta"), "1.2.3.4");
        assert_eq!(sanitize_cmake_version("invalid"), "0.1.0");

        let temp = tempdir().expect("create tempdir");
        let c_dir = temp.path().join("c_native");
        execute_new_native(NewNativeArgs {
            name: "fast_c".to_string(),
            project: None,
            package_name: None,
            version: "1.0.0-alpha.1+build".to_string(),
            lang: "c".to_string(),
            output: Some(c_dir.clone()),
            platforms: Vec::new(),
            profiles: Vec::new(),
            description: "C \"native\"\nlib".to_string(),
            license: "Apache-2.0".to_string(),
            authors: Vec::new(),
            no_register: true,
            force: false,
        })
        .expect("scaffold C native with prerelease version");

        let cmakelists =
            fs::read_to_string(c_dir.join("CMakeLists.txt")).expect("read CMakeLists.txt");
        assert!(
            cmakelists.contains("project(fast_c VERSION 1.0.0 "),
            "CMakeLists.txt must strip prerelease/build metadata:\n{cmakelists}"
        );
        assert!(
            !cmakelists.contains("1.0.0-alpha.1+build"),
            "CMakeLists.txt must not contain raw prerelease version"
        );
    }

    #[test]
    fn test_native_wiring_in_manifest_yaml() {
        let temp = tempdir().expect("create tempdir");
        let project_dir = temp.path().join("wired_app");
        execute_new_package(default_package_args(project_dir.clone()))
            .expect("scaffold base project");

        execute_new_native(NewNativeArgs {
            name: "FastMath".to_string(),
            project: Some(project_dir.clone()),
            package_name: None,
            version: "0.1.0".to_string(),
            lang: "rust".to_string(),
            output: None,
            platforms: vec!["host".to_string()],
            profiles: Vec::new(),
            description: "Native math".to_string(),
            license: "Apache-2.0".to_string(),
            authors: Vec::new(),
            no_register: false,
            force: false,
        })
        .expect("register native module");

        let manifest =
            ProjectManifest::from_file(project_dir.join("manifest.yaml")).expect("reload manifest");
        for profile_name in ["release", "debug", "test"] {
            let resolved = manifest
                .resolve_profile(profile_name)
                .expect("profile should exist");
            assert!(
                resolved.natives.contains_key("fastmath"),
                "profile '{profile_name}' must wire native module 'fastmath'"
            );
        }
    }
}
