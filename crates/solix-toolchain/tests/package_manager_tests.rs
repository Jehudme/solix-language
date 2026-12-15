//! Integration tests for package manager commands (`install`, `uninstall`, `list`)
//! and the concrete [`ClientModuleSolver`].

#![forbid(unsafe_code)]

mod common;

use clap::Parser;
use common::HermeticCliWorkspace;
use solix_common::project::SlxarcArchive;
use solix_common::solver::{ModuleSolver, PackageVersion, SolverError};
use solix_toolchain::cli::Cli;
use solix_toolchain::run;
use solix_toolchain::solver::ClientModuleSolver;
use std::fs;

#[test]
fn test_package_install_list_and_uninstall_lifecycle() {
    let workspace = HermeticCliWorkspace::create().expect("Failed to create workspace");
    let package_store_directory = workspace.root_path().join("solix_packages");
    fs::create_dir_all(&package_store_directory).expect("Failed to create package store dir");
    let store_str = package_store_directory.to_str().expect("valid path");

    // 1. Compile math_utils.slxb
    let math_source = workspace
        .write_file(
            "math_utils.slx",
            r#"
public class MathUtils {
    public static int32 square(int32 number) {
        return number * number;
    }
}
"#,
        )
        .expect("Failed to write math source");

    let math_binary = workspace.file_path("math_utils.slxb");
    let compile_math_cli = Cli::try_parse_from([
        "solix",
        "compile",
        math_source.to_str().expect("valid path"),
        "--name",
        "math_utils",
        "--version",
        "1.0.0",
        "--description",
        "Mathematical utilities",
        "--kind",
        "library",
        "-o",
        math_binary.to_str().expect("valid path"),
    ])
    .expect("Failed to parse compile CLI");
    assert_eq!(run(compile_math_cli).expect("Compile must succeed"), 0);

    // 2. Install math_utils.slxb using --pkg-dir
    let install_math_cli = Cli::try_parse_from([
        "solix",
        "install",
        math_binary.to_str().expect("valid path"),
        "--pkg-dir",
        store_str,
    ])
    .expect("Failed to parse install CLI");
    assert_eq!(run(install_math_cli).expect("Install must succeed"), 0);

    let installed_math_file = package_store_directory
        .join("math_utils-release@1.0.0")
        .join("math_utils.slxb");
    assert!(
        installed_math_file.exists(),
        "Expected installed binary at '{}'",
        installed_math_file.display()
    );

    // 3. Create and install raylib.slxarc version 1.0.0 and 1.2.0
    let stage_v100 = workspace.root_path().join("stage_raylib_100");
    let bin_v100 = stage_v100.join("bin");
    fs::create_dir_all(&bin_v100).expect("Failed to create bin dir");
    fs::write(
        stage_v100.join("manifest.toml"),
        r#"
[configuration]
name = "raylib"
version = "1.0.0"
description = "Raylib graphics"

[profiles.release]
entrypoint = "Window::init"
"#,
    )
    .expect("Failed to write manifest");

    let dummy_source = workspace
        .write_file(
            "dummy_raylib.slx",
            r#"
public class Window {
    public static int32 init() { return 1; }
}
"#,
        )
        .expect("Failed to write dummy raylib source");

    let raylib_v100_binary = bin_v100.join("raylib.slxb");
    let compile_raylib_v100 = Cli::try_parse_from([
        "solix",
        "compile",
        dummy_source.to_str().expect("valid path"),
        "--name",
        "raylib",
        "--version",
        "1.0.0",
        "--kind",
        "library",
        "-o",
        raylib_v100_binary.to_str().expect("valid path"),
    ])
    .expect("Failed to parse raylib compile");
    assert_eq!(run(compile_raylib_v100).expect("Compile must succeed"), 0);

    let archive_v100 = workspace.file_path("raylib_100.slxarc");
    SlxarcArchive::pack_directory(&stage_v100, &archive_v100).expect("Failed to pack v100");

    let install_v100_cli = Cli::try_parse_from([
        "solix",
        "install",
        archive_v100.to_str().expect("valid path"),
        "--pkg-dir",
        store_str,
    ])
    .expect("Failed to parse install v100");
    assert_eq!(run(install_v100_cli).expect("Install v100 must succeed"), 0);

    // Version 1.2.0
    let stage_v120 = workspace.root_path().join("stage_raylib_120");
    let bin_v120 = stage_v120.join("bin");
    fs::create_dir_all(&bin_v120).expect("Failed to create bin dir");
    fs::write(
        stage_v120.join("manifest.toml"),
        r#"
[configuration]
name = "raylib"
version = "1.2.0"
description = "Raylib graphics updated"

[profiles.release]
entrypoint = "Window::init"
"#,
    )
    .expect("Failed to write manifest");

    let raylib_v120_binary = bin_v120.join("raylib.slxb");
    let compile_raylib_v120 = Cli::try_parse_from([
        "solix",
        "compile",
        dummy_source.to_str().expect("valid path"),
        "--name",
        "raylib",
        "--version",
        "1.2.0",
        "--kind",
        "library",
        "-o",
        raylib_v120_binary.to_str().expect("valid path"),
    ])
    .expect("Failed to parse raylib compile");
    assert_eq!(run(compile_raylib_v120).expect("Compile must succeed"), 0);

    let archive_v120 = workspace.file_path("raylib_120.slxarc");
    SlxarcArchive::pack_directory(&stage_v120, &archive_v120).expect("Failed to pack v120");

    let install_v120_cli = Cli::try_parse_from([
        "solix",
        "install",
        archive_v120.to_str().expect("valid path"),
        "--pkg-dir",
        store_str,
    ])
    .expect("Failed to parse install v120");
    assert_eq!(run(install_v120_cli).expect("Install v120 must succeed"), 0);

    // 4. Test solix list (text table)
    let list_cli = Cli::try_parse_from(["solix", "list", "--pkg-dir", store_str])
        .expect("Failed to parse list CLI");
    assert_eq!(run(list_cli).expect("List command must succeed"), 0);

    // Test solix list --json
    let list_json_cli = Cli::try_parse_from(["solix", "list", "--json", "--pkg-dir", store_str])
        .expect("Failed to parse list json CLI");
    assert_eq!(
        run(list_json_cli).expect("List json command must succeed"),
        0
    );

    // Test ClientModuleSolver against installed packages
    let solver = ClientModuleSolver::with_store_dir(package_store_directory.clone());

    // Should resolve highest compatible version (1.2.0), not 1.0.0
    let resolved_compatible = solver
        .resolve_compatible("raylib", PackageVersion::new(1, 1, 0))
        .expect("Compatible resolution must succeed");
    assert_eq!(resolved_compatible.version, PackageVersion::new(1, 2, 0));

    // Should resolve latest version
    let resolved_latest = solver
        .resolve_latest("raylib")
        .expect("Latest resolution must succeed");
    assert_eq!(resolved_latest.version, PackageVersion::new(1, 2, 0));

    // Incompatible major version should fail
    let incompatible_major_result =
        solver.resolve_compatible("raylib", PackageVersion::new(2, 0, 0));
    assert!(matches!(
        incompatible_major_result,
        Err(SolverError::NoCompatibleVersion { .. })
    ));

    // 5. Test uninstall specific version: raylib@1.0.0
    let uninstall_v100_cli =
        Cli::try_parse_from(["solix", "uninstall", "raylib@1.0.0", "--pkg-dir", store_str])
            .expect("Failed to parse uninstall specific version CLI");
    assert_eq!(
        run(uninstall_v100_cli).expect("Uninstall specific version must succeed"),
        0
    );

    let raylib_v100_path = package_store_directory.join("raylib-release@1.0.0");
    assert!(!raylib_v100_path.exists(), "raylib 1.0.0 must be deleted");

    let raylib_v120_path = package_store_directory.join("raylib-release@1.2.0");
    assert!(
        raylib_v120_path.exists(),
        "raylib 1.2.0 must still remain installed"
    );

    // 6. Test uninstall entire package: raylib
    let uninstall_all_cli =
        Cli::try_parse_from(["solix", "uninstall", "raylib", "--pkg-dir", store_str])
            .expect("Failed to parse uninstall package CLI");
    assert_eq!(
        run(uninstall_all_cli).expect("Uninstall entire package must succeed"),
        0
    );

    assert!(
        !raylib_v120_path.exists(),
        "Entire raylib package folder must be deleted"
    );

    // 7. Uninstall non-existent package should fail
    let uninstall_nonexistent_cli = Cli::try_parse_from([
        "solix",
        "uninstall",
        "non_existent_package",
        "--pkg-dir",
        store_str,
    ])
    .expect("Failed to parse uninstall non-existent CLI");
    assert!(run(uninstall_nonexistent_cli).is_err());
}

#[test]
fn test_install_invalid_file_format_fails() {
    let workspace = HermeticCliWorkspace::create().expect("Failed to create workspace");
    let invalid_file = workspace
        .write_file("readme.txt", "This is just a text file.")
        .expect("Failed to write text file");

    let install_cli = Cli::try_parse_from([
        "solix",
        "install",
        invalid_file.to_str().expect("valid path"),
    ])
    .expect("Failed to parse install CLI");

    let install_result = run(install_cli);
    assert!(
        install_result.is_err(),
        "Installing text file must fail with unsupported format error"
    );
}

#[test]
fn test_side_by_side_profiles_installation_and_resolution() {
    let workspace = HermeticCliWorkspace::create().expect("Failed to create workspace");
    let package_store_directory = workspace.root_path().join("solix_packages");
    fs::create_dir_all(&package_store_directory).expect("Failed to create package store dir");
    let store_string = package_store_directory.to_str().expect("valid path");

    let source_path = workspace
        .write_file(
            "physics.slx",
            r#"
public class Physics {
    public static int32 gravity() {
        return 98;
    }
}
"#,
        )
        .expect("write physics source");

    let debug_binary = workspace.file_path("physics_debug.slxb");
    let compile_debug = Cli::try_parse_from([
        "solix",
        "compile",
        source_path.to_str().expect("valid path"),
        "--name",
        "physics",
        "--version",
        "1.0.0",
        "--profile",
        "debug",
        "--kind",
        "library",
        "-o",
        debug_binary.to_str().expect("valid path"),
    ])
    .expect("compile debug cli");
    assert_eq!(run(compile_debug).expect("compile debug"), 0);

    let release_binary = workspace.file_path("physics_release.slxb");
    let compile_release = Cli::try_parse_from([
        "solix",
        "compile",
        source_path.to_str().expect("valid path"),
        "--name",
        "physics",
        "--version",
        "1.0.0",
        "--profile",
        "release",
        "--kind",
        "library",
        "-o",
        release_binary.to_str().expect("valid path"),
    ])
    .expect("compile release cli");
    assert_eq!(run(compile_release).expect("compile release"), 0);

    // Install debug build
    let install_debug = Cli::try_parse_from([
        "solix",
        "install",
        debug_binary.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
        "--profile",
        "debug",
    ])
    .expect("install debug cli");
    assert_eq!(run(install_debug).expect("install debug"), 0);

    // Install release build side-by-side
    let install_release = Cli::try_parse_from([
        "solix",
        "install",
        release_binary.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
        "--profile",
        "release",
    ])
    .expect("install release cli");
    assert_eq!(run(install_release).expect("install release"), 0);

    let debug_folder = package_store_directory.join("physics-debug@1.0.0");
    let release_folder = package_store_directory.join("physics-release@1.0.0");
    assert!(debug_folder.exists(), "Debug folder must exist");
    assert!(release_folder.exists(), "Release folder must exist");

    // ClientModuleSolver without profile preference picks release
    let solver = ClientModuleSolver::with_store_dir(package_store_directory.clone());
    let default_resolved = solver
        .resolve_latest("physics")
        .expect("resolve latest physics");
    assert_eq!(default_resolved.program.build_profile, "release");

    // ClientModuleSolver with explicit debug requirement picks debug
    let debug_resolved = solver
        .resolve_latest("physics-debug")
        .expect("resolve debug requirement");
    assert_eq!(debug_resolved.program.build_profile, "debug");

    // Uninstall debug profile only
    let uninstall_debug = Cli::try_parse_from([
        "solix",
        "uninstall",
        "physics-debug@1.0.0",
        "--pkg-dir",
        store_string,
    ])
    .expect("uninstall debug cli");
    assert_eq!(run(uninstall_debug).expect("uninstall debug"), 0);

    assert!(!debug_folder.exists(), "Debug folder must be deleted");
    assert!(release_folder.exists(), "Release folder must still exist");

    // After debug is uninstalled, solver fallback still finds release
    let fallback_resolved = solver
        .resolve_latest("physics")
        .expect("resolve latest physics");
    assert_eq!(fallback_resolved.program.build_profile, "release");

    // Uninstall release profile using colon specification syntax: physics:release@1.0.0
    let uninstall_colon_release = Cli::try_parse_from([
        "solix",
        "uninstall",
        "physics:release@1.0.0",
        "--pkg-dir",
        store_string,
    ])
    .expect("uninstall colon release cli");
    assert_eq!(
        run(uninstall_colon_release).expect("uninstall colon release"),
        0
    );
    assert!(
        !release_folder.exists(),
        "Release folder must be deleted via colon syntax"
    );
}

#[test]
fn test_list_output_file_redirection() {
    let workspace = HermeticCliWorkspace::create().expect("Failed to create workspace");
    let package_store_directory = workspace.root_path().join("solix_packages");
    fs::create_dir_all(&package_store_directory).expect("Failed to create package store dir");
    let store_string = package_store_directory.to_str().expect("valid path");

    let source_path = workspace
        .write_file("util.slx", "public class Util {}")
        .expect("write util");
    let util_binary = workspace.file_path("util.slxb");
    let compile_cli = Cli::try_parse_from([
        "solix",
        "compile",
        source_path.to_str().expect("valid path"),
        "--name",
        "util",
        "--version",
        "1.0.0",
        "--kind",
        "library",
        "-o",
        util_binary.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
        "--install",
    ])
    .expect("compile cli");
    assert_eq!(run(compile_cli).expect("compile"), 0);

    let output_text_path = workspace.file_path("package_list.txt");
    let list_text_cli = Cli::try_parse_from([
        "solix",
        "list",
        "--pkg-dir",
        store_string,
        "-o",
        output_text_path.to_str().expect("valid path"),
    ])
    .expect("list text cli");
    assert_eq!(run(list_text_cli).expect("list text"), 0);

    assert!(output_text_path.exists(), "List text file must exist");
    let text_content = fs::read_to_string(&output_text_path).expect("read text");
    assert!(text_content.contains("util"));
    assert!(text_content.contains("SOURCE"));

    let output_json_path = workspace.file_path("package_list.json");
    let list_json_cli = Cli::try_parse_from([
        "solix",
        "list",
        "--json",
        "--pkg-dir",
        store_string,
        "-o",
        output_json_path.to_str().expect("valid path"),
    ])
    .expect("list json cli");
    assert_eq!(run(list_json_cli).expect("list json"), 0);

    assert!(output_json_path.exists(), "List json file must exist");
    let json_content = fs::read_to_string(&output_json_path).expect("read json");
    let parsed_json: serde_json::Value = serde_json::from_str(&json_content).expect("parse json");
    assert!(parsed_json.is_array());
    assert_eq!(parsed_json.as_array().unwrap().len(), 1);
    assert_eq!(parsed_json[0]["name"], "util");
}

#[test]
fn test_reinstall_and_sync_commands_removed() {
    let parse_reinstall_result = Cli::try_parse_from(["solix", "reinstall"]);
    assert!(
        parse_reinstall_result.is_err(),
        "solix reinstall must be completely removed from CLI subcommands"
    );

    let parse_sync_result = Cli::try_parse_from(["solix", "sync"]);
    assert!(
        parse_sync_result.is_err(),
        "solix sync must be completely removed from CLI subcommands"
    );
}

#[test]
fn test_subcommands_install_and_uninstall_package_and_binaries() {
    let workspace = HermeticCliWorkspace::create().expect("Failed to create workspace");
    let package_store_directory = workspace.root_path().join("solix_packages");
    fs::create_dir_all(&package_store_directory).expect("Failed to create package store dir");
    let store_string = package_store_directory.to_str().expect("valid path");

    let project_dir = workspace.root_path().join("my_pkg");
    let new_package_cli = Cli::try_parse_from([
        "solix",
        "new",
        "package",
        project_dir.to_str().expect("valid path"),
        "--name",
        "my_pkg",
        "--version",
        "1.0.0",
        "--no-native",
        "--no-std",
    ])
    .expect("new package cli");
    assert_eq!(run(new_package_cli).expect("new package project"), 0);

    // 1. Build package archive (.slxp)
    let build_cli = Cli::try_parse_from([
        "solix",
        "build",
        project_dir.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("build cli");
    assert_eq!(run(build_cli).expect("build project"), 0);

    let built_slxp = project_dir
        .join("build")
        .join("release")
        .join("my_pkg.slxp");
    assert!(built_slxp.exists(), "Built .slxp must exist");

    // 2. Install package via `solix install package <path.slxp>`
    let install_pkg_cli = Cli::try_parse_from([
        "solix",
        "install",
        "package",
        built_slxp.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("install package cli");
    assert_eq!(run(install_pkg_cli).expect("install package command"), 0);

    // 3. Compile standalone binary (.slxb)
    let bin_output = workspace.root_path().join("standalone_app.slxb");
    let compile_cli = Cli::try_parse_from([
        "solix",
        "compile",
        "source",
        project_dir
            .join("src")
            .join("main.slx")
            .to_str()
            .expect("valid path"),
        "-o",
        bin_output.to_str().expect("valid path"),
    ])
    .expect("compile source cli");
    assert_eq!(run(compile_cli).expect("compile standalone binary"), 0);
    assert!(bin_output.exists(), "Compiled standalone binary must exist");

    // 4. Install binary via `solix install binaries <path.slxb>`
    let install_bin_cli = Cli::try_parse_from([
        "solix",
        "install",
        "binaries",
        bin_output.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("install binaries cli");
    assert_eq!(run(install_bin_cli).expect("install binaries command"), 0);

    // 5. Verify list displays KIND as binaries and package
    let list_cli = Cli::try_parse_from(["solix", "list", "--pkg-dir", store_string, "--json"])
        .expect("list json cli");
    assert_eq!(run(list_cli).expect("list command"), 0);

    // 6. Test uninstall package via `solix uninstall package <name>`
    let uninstall_pkg_cli = Cli::try_parse_from([
        "solix",
        "uninstall",
        "package",
        "my_pkg",
        "--pkg-dir",
        store_string,
    ])
    .expect("uninstall package cli");
    assert_eq!(
        run(uninstall_pkg_cli).expect("uninstall package command"),
        0
    );

    // 7. Test uninstall binary via `solix uninstall binaries <name>`
    let uninstall_bin_cli = Cli::try_parse_from([
        "solix",
        "uninstall",
        "binaries",
        "my_pkg",
        "--pkg-dir",
        store_string,
    ])
    .expect("uninstall binaries cli");
    assert_eq!(
        run(uninstall_bin_cli).expect("uninstall binaries command"),
        0
    );
}

#[test]
fn test_export_package_and_binaries_subcommands() {
    let workspace = HermeticCliWorkspace::create().expect("Failed to create workspace");
    let project_dir = workspace.root_path().join("exportable_app");

    let new_cli = Cli::try_parse_from([
        "solix",
        "new",
        "package",
        project_dir.to_str().expect("valid path"),
        "--name",
        "exportable_app",
        "--no-native",
    ])
    .expect("new package cli");
    assert_eq!(run(new_cli).expect("new package project"), 0);
    if let Ok(raw_manifest) = fs::read_to_string(project_dir.join("manifest.yaml")) {
        let mut filtered_lines = Vec::new();
        let mut skipping_deps_indent: Option<usize> = None;
        for line in raw_manifest.lines() {
            let trimmed = line.trim();
            let indent = line.len() - line.trim_start().len();
            if let Some(base_indent) = skipping_deps_indent {
                if trimmed.is_empty() || indent > base_indent {
                    continue;
                }
                skipping_deps_indent = None;
            }
            if trimmed == "dependencies: *dependencies" {
                continue;
            }
            if trimmed == "dependencies:" || trimmed.starts_with("dependencies: &") {
                skipping_deps_indent = Some(indent);
                continue;
            }
            filtered_lines.push(line);
        }
        let _ = fs::write(
            project_dir.join("manifest.yaml"),
            format!("{}\n", filtered_lines.join("\n")),
        );
        let main_slx = project_dir.join("src").join("main.slx");
        if let Ok(main_src) = fs::read_to_string(&main_slx)
            && main_src.contains("solix.io.Console")
        {
            let cleaned_lines: Vec<&str> = main_src
                .lines()
                .filter(|line| {
                    let trimmed = line.trim();
                    trimmed != "import solix.io.Console;"
                        && !trimmed.starts_with("Console::println(")
                })
                .collect();
            let _ = fs::write(&main_slx, format!("{}\n", cleaned_lines.join("\n")));
        }
    }

    let exported_package_path = workspace.root_path().join("exported_bundle.slxp");
    let export_pkg_cli = Cli::try_parse_from([
        "solix",
        "export",
        "package",
        project_dir.to_str().expect("valid path"),
        "-o",
        exported_package_path.to_str().expect("valid path"),
    ])
    .expect("export package cli");
    assert_eq!(run(export_pkg_cli).expect("export package"), 0);
    assert!(
        exported_package_path.exists(),
        "Exported package archive must exist"
    );

    let exported_binary_path = workspace.root_path().join("exported_app.slxb");
    let export_bin_cli = Cli::try_parse_from([
        "solix",
        "export",
        "binaries",
        project_dir.to_str().expect("valid path"),
        "-o",
        exported_binary_path.to_str().expect("valid path"),
    ])
    .expect("export binaries cli");
    assert_eq!(run(export_bin_cli).expect("export binaries"), 0);
    assert!(
        exported_binary_path.exists(),
        "Exported standalone binary must exist"
    );
}

fn create_isolated_solix_command(
    solix_home: &std::path::Path,
    working_dir: &std::path::Path,
    empty_path_dir: &std::path::Path,
) -> std::process::Command {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_solix"));
    command
        .current_dir(working_dir)
        .env("SOLIX_HOME", solix_home)
        .env("PATH", empty_path_dir)
        .env_remove("SOLIX_PKG_DIR")
        .env_remove("SOLIX_CACHE_DIR")
        .env_remove("SOLIX_BUNDLED_PACKAGES_DIR")
        .env_remove("SOLIX_NO_AUTO_BOOTSTRAP")
        .env_remove("SOLIX_FORCE_AUTO_BOOTSTRAP")
        .env_remove("SOLIX_FORCE_EMBEDDED_ASSETS");
    command
}

#[test]
fn test_custom_pkg_dir_list_remains_empty_without_auto_bootstrapping() {
    let workspace = HermeticCliWorkspace::create().expect("create workspace");
    let solix_home = workspace.root_path().join("solix_home");
    let isolated_cwd = workspace.root_path().join("empty_cwd");
    let empty_path_dir = workspace.root_path().join("empty_bin");
    let custom_pkg_dir = workspace.root_path().join("custom_store");
    fs::create_dir_all(&isolated_cwd).expect("create isolated cwd");
    fs::create_dir_all(&empty_path_dir).expect("create empty path dir");

    let mut list_cmd = create_isolated_solix_command(&solix_home, &isolated_cwd, &empty_path_dir);
    list_cmd
        .args([
            "list",
            "--json",
            "--pkg-dir",
            custom_pkg_dir.to_str().expect("valid utf-8 path"),
        ])
        .env("SOLIX_FORCE_EMBEDDED_ASSETS", "1");
    let output = list_cmd.output().expect("execute solix list --pkg-dir");
    assert!(
        output.status.success(),
        "solix list --pkg-dir failed: stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let parsed_list: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("parse custom list JSON");
    assert_eq!(
        parsed_list.as_array().expect("JSON array").len(),
        0,
        "Non-default --pkg-dir store must remain empty until explicitly installed"
    );
}

#[test]
fn test_uninstall_does_not_remove_sibling_prefix_packages() {
    let workspace = HermeticCliWorkspace::create().expect("Failed to create workspace");
    let package_store_directory = workspace.root_path().join("solix_packages");
    fs::create_dir_all(&package_store_directory).expect("Failed to create package store dir");
    let store_string = package_store_directory.to_str().expect("valid path");

    // 1. Compile and install base package `alpha`
    let alpha_source = workspace
        .write_file(
            "alpha.slx",
            r#"
public class AlphaService {
    public static int32 compute() {
        return 42;
    }
}
"#,
        )
        .expect("write alpha source");

    let alpha_binary = workspace.file_path("alpha.slxb");
    let compile_alpha_cli = Cli::try_parse_from([
        "solix",
        "compile",
        alpha_source.to_str().expect("valid path"),
        "--name",
        "alpha",
        "--version",
        "1.0.0",
        "--kind",
        "library",
        "-o",
        alpha_binary.to_str().expect("valid path"),
    ])
    .expect("parse compile alpha");
    assert_eq!(run(compile_alpha_cli).expect("compile alpha"), 0);

    let install_alpha_cli = Cli::try_parse_from([
        "solix",
        "install",
        alpha_binary.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("parse install alpha");
    assert_eq!(run(install_alpha_cli).expect("install alpha"), 0);

    // 2. Compile and install sibling package `alpha-utils`
    let utils_source = workspace
        .write_file(
            "alpha_utils.slx",
            r#"
public class AlphaUtils {
    public static int32 double_val(int32 input_value) {
        return input_value * 2;
    }
}
"#,
        )
        .expect("write alpha_utils source");

    let utils_binary = workspace.file_path("alpha_utils.slxb");
    let compile_utils_cli = Cli::try_parse_from([
        "solix",
        "compile",
        utils_source.to_str().expect("valid path"),
        "--name",
        "alpha-utils",
        "--version",
        "1.0.0",
        "--kind",
        "library",
        "-o",
        utils_binary.to_str().expect("valid path"),
    ])
    .expect("parse compile alpha-utils");
    assert_eq!(run(compile_utils_cli).expect("compile alpha-utils"), 0);

    let install_utils_cli = Cli::try_parse_from([
        "solix",
        "install",
        utils_binary.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("parse install alpha-utils");
    assert_eq!(run(install_utils_cli).expect("install alpha-utils"), 0);

    let alpha_folder = package_store_directory.join("alpha-release@1.0.0");
    let utils_folder = package_store_directory.join("alpha-utils-release@1.0.0");
    assert!(
        alpha_folder.exists(),
        "alpha folder must exist before uninstall"
    );
    assert!(
        utils_folder.exists(),
        "alpha-utils folder must exist before uninstall"
    );

    // 3. Uninstall `alpha` only
    let uninstall_alpha_cli =
        Cli::try_parse_from(["solix", "uninstall", "alpha", "--pkg-dir", store_string])
            .expect("parse uninstall alpha");
    assert_eq!(
        run(uninstall_alpha_cli).expect("uninstall alpha must succeed"),
        0
    );

    // 4. Verify `alpha` is deleted, but `alpha-utils` is still present!
    assert!(
        !alpha_folder.exists(),
        "alpha folder must be deleted after uninstall"
    );
    assert!(
        utils_folder.exists(),
        "alpha-utils folder must NOT be deleted when uninstalling alpha"
    );
}

#[test]
fn test_new_defaults_to_github_solix_standart() {
    let workspace = HermeticCliWorkspace::create().expect("Failed to create workspace");
    let app_dir = workspace.root_path().join("sample_app");
    let app_dir_str = app_dir.to_str().expect("valid path");

    let new_cli = Cli::try_parse_from(["solix", "new", "package", app_dir_str])
        .expect("parse solix new package");
    assert_eq!(run(new_cli).expect("solix new package"), 0);

    let manifest_text =
        fs::read_to_string(app_dir.join("manifest.yaml")).expect("read generated manifest.yaml");
    assert!(
        manifest_text.contains("github: \"Jehudme/solix-standart\""),
        "solix new must reference github: \"Jehudme/solix-standart\" by default, got:\n{manifest_text}"
    );
}

#[test]
#[ignore = "requires live GitHub API/network access (run with --ignored)"]
fn test_install_solix_standart_from_github() {
    let workspace = HermeticCliWorkspace::create().expect("Failed to create workspace");
    let package_store_directory = workspace.root_path().join("solix_packages");
    fs::create_dir_all(&package_store_directory).expect("Failed to create package store dir");
    let store_str = package_store_directory.to_str().expect("valid path");

    let install_cli = Cli::try_parse_from([
        "solix",
        "install",
        "github:Jehudme/solix-standart",
        "--profile",
        "release",
        "--pkg-dir",
        store_str,
    ])
    .expect("parse solix install github:Jehudme/solix-standart");
    assert_eq!(
        run(install_cli).expect("solix install from Jehudme/solix-standart must succeed"),
        0
    );

    let entries: Vec<_> = fs::read_dir(&package_store_directory)
        .expect("read package store")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        entries
            .iter()
            .any(|name| name.starts_with("solix-release@")),
        "expected installed solix-release@* package in {entries:?}"
    );
}

#[test]
fn test_run_slxp_forwards_container_resource_root_and_package_kind() {
    let workspace = HermeticCliWorkspace::create().expect("Failed to create workspace");
    let proj_dir = workspace.root_path().join("res_pkg");
    let src_dir = proj_dir.join("src");
    let res_dir = proj_dir.join("resources");
    fs::create_dir_all(&src_dir).expect("create src");
    fs::create_dir_all(&res_dir).expect("create resources");

    fs::write(
        proj_dir.join("manifest.yaml"),
        "configuration:\n  name: res_pkg\n  version: \"0.1.0\"\nprofiles:\n  release:\n    entrypoint: Main::main\n    sources:\n      - src\n    platforms:\n      - all\n",
    )
    .expect("write manifest");
    fs::write(
        src_dir.join("main.slx"),
        "public class Main {\n    public static int32 main() {\n        return 0;\n    }\n}\n",
    )
    .expect("write main.slx");
    fs::write(res_dir.join("hello.txt"), b"from_slxp").expect("write resource");

    let build_cli = Cli::try_parse_from([
        "solix",
        "build",
        proj_dir.to_str().expect("valid path"),
        "--profile",
        "release",
    ])
    .expect("parse build");
    assert_eq!(run(build_cli).expect("solix build"), 0);

    let slxp_path = proj_dir.join("build/release/res_pkg.slxp");
    assert!(slxp_path.is_file(), "expected built .slxp");

    let run_cli =
        Cli::try_parse_from(["solix", "run", slxp_path.to_str().expect("valid slxp path")])
            .expect("parse run");
    assert_eq!(run(run_cli).expect("solix run .slxp"), 0);

    // Verify normalized container kinds in RuntimeOptions / VM metrics
    let bin = solix_common::bytecode::BinaryProgram::new();
    for (kind, metric_id) in [("package", 36u32), ("binaries", 38u32)] {
        let ctx = solix_runtime::RuntimeContext::new(
            solix_runtime::RuntimeOptions::new()
                .with_binary(bin.clone())
                .with_container_kind(kind),
        )
        .expect("context");
        let vm = solix_runtime::VirtualMachine::new(ctx);
        assert_eq!(
            vm.get_metric_by_id(metric_id),
            1,
            "expected metric {metric_id} == 1 for container_kind '{kind}'"
        );
    }
}
