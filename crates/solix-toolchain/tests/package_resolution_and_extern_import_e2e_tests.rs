//! End-to-end integration tests for the Solix package manager, module solver,
//! dependency resolution phase, `extern import` dynamic loading, and cross-PC runtime verification.

#![forbid(unsafe_code)]

mod common;

use clap::Parser;
use common::HermeticCliWorkspace;
use solix_common::bytecode::BinaryProgram;
use solix_common::project::SlxarcArchive;
use solix_toolchain::cli::Cli;
use solix_toolchain::run;
use std::fs;

#[test]
fn test_compile_with_deps_and_transitive_auto_upgrade() {
    let workspace = HermeticCliWorkspace::create().expect("Failed to create workspace");
    let package_store_directory = workspace.root_path().join("store");
    fs::create_dir_all(&package_store_directory).expect("Failed to create store dir");
    let store_string = package_store_directory.to_str().expect("valid path");

    // 1. Compile and install math 1.1.0
    let math_v110_source = workspace
        .write_file(
            "math_110.slx",
            r#"
public class Math {
    public static int32 compute(int32 value) {
        return value * 2;
    }
}
"#,
        )
        .expect("Failed to write math 1.1.0 source");
    let math_v110_bin = workspace.file_path("math_110.slxb");
    let compile_math_v110 = Cli::try_parse_from([
        "solix",
        "compile",
        math_v110_source.to_str().expect("valid path"),
        "--name",
        "math",
        "--version",
        "1.1.0",
        "--kind",
        "library",
        "-o",
        math_v110_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("Failed to parse compile");
    assert_eq!(run(compile_math_v110).expect("Compile math 1.1.0"), 0);

    let install_math_v110 = Cli::try_parse_from([
        "solix",
        "install",
        math_v110_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("Failed to parse install");
    assert_eq!(run(install_math_v110).expect("Install math 1.1.0"), 0);

    // 2. Compile and install math 1.3.0 (compatible upgrade)
    let math_v130_source = workspace
        .write_file(
            "math_130.slx",
            r#"
public class Math {
    public static int32 compute(int32 value) {
        return value * 3;
    }
}
"#,
        )
        .expect("Failed to write math 1.3.0 source");
    let math_v130_bin = workspace.file_path("math_130.slxb");
    let compile_math_v130 = Cli::try_parse_from([
        "solix",
        "compile",
        math_v130_source.to_str().expect("valid path"),
        "--name",
        "math",
        "--version",
        "1.3.0",
        "--kind",
        "library",
        "-o",
        math_v130_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("Failed to parse compile");
    assert_eq!(run(compile_math_v130).expect("Compile math 1.3.0"), 0);

    let install_math_v130 = Cli::try_parse_from([
        "solix",
        "install",
        math_v130_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("Failed to parse install");
    assert_eq!(run(install_math_v130).expect("Install math 1.3.0"), 0);

    // 3. Compile and install engine 1.0.0 which depends on math@1.1.0
    let engine_source = workspace
        .write_file(
            "engine.slx",
            r#"
import math.*;

public class Engine {
    public static int32 run_engine(int32 seed) {
        return Math.compute(seed) + 5;
    }
}
"#,
        )
        .expect("Failed to write engine source");
    let engine_bin = workspace.file_path("engine.slxb");
    let compile_engine = Cli::try_parse_from([
        "solix",
        "compile",
        engine_source.to_str().expect("valid path"),
        "--name",
        "engine",
        "--version",
        "1.0.0",
        "--kind",
        "library",
        "--deps",
        "math@1.1.0",
        "-o",
        engine_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("Failed to parse compile engine");
    assert_eq!(run(compile_engine).expect("Compile engine"), 0);

    let install_engine = Cli::try_parse_from([
        "solix",
        "install",
        engine_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("Failed to parse install engine");
    assert_eq!(run(install_engine).expect("Install engine"), 0);

    // 4. Compile app depending on engine@1.0.0
    let app_source = workspace
        .write_file(
            "app.slx",
            r#"
import engine.*;

public class MainApp {
    public static int32 main() {
        return Engine.run_engine(10);
    }
}
"#,
        )
        .expect("Failed to write app source");
    let app_bin = workspace.file_path("app.slxb");
    let compile_app = Cli::try_parse_from([
        "solix",
        "compile",
        app_source.to_str().expect("valid path"),
        "--name",
        "app",
        "--deps",
        "engine@1.0.0",
        "-o",
        app_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("Failed to parse compile app");
    assert_eq!(run(compile_app).expect("Compile app"), 0);

    // Verify dependencies embedded in app.slxb
    let app_bytes = fs::read(&app_bin).expect("Read app.slxb");
    let app_program = BinaryProgram::from_bytes(&app_bytes).expect("Deserialize app.slxb");
    let dependency_names: Vec<String> = app_program
        .export_manifest
        .dependencies
        .iter()
        .map(|req| format!("{}@{}", req.name, req.version))
        .collect();

    assert!(
        dependency_names.contains(&"engine@1.0.0".to_string()),
        "App must embed direct engine@1.0.0 dependency requirement: {dependency_names:?}"
    );
    assert!(
        !dependency_names.contains(&"math@1.3.0".to_string()),
        "App must not re-embed engine's private transitive math dependency: {dependency_names:?}"
    );

    let engine_bytes = fs::read(&engine_bin).expect("Read engine.slxb");
    let engine_program = BinaryProgram::from_bytes(&engine_bytes).expect("Deserialize engine.slxb");
    let engine_dependencies: Vec<String> = engine_program
        .export_manifest
        .dependencies
        .iter()
        .map(|req| format!("{}@{}", req.name, req.version))
        .collect();
    assert!(
        engine_dependencies.contains(&"math@1.3.0".to_string()),
        "Engine must embed upgraded math@1.3.0 dependency requirement: {engine_dependencies:?}"
    );

    // Run app.slxb: Engine.run_engine(10) -> Math.compute(10) [30] + 5 = 35
    let run_app = Cli::try_parse_from([
        "solix",
        "run",
        app_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("Failed to parse run app");
    assert_eq!(run(run_app).expect("Run app"), 35);
}

#[test]
fn test_diamond_dependency_conflict_fails_with_incompatible_version() {
    let workspace = HermeticCliWorkspace::create().expect("Failed to create workspace");
    let package_store_directory = workspace.root_path().join("store");
    fs::create_dir_all(&package_store_directory).expect("Failed to create store dir");
    let store_string = package_store_directory.to_str().expect("valid path");

    // Core 1.2.0
    let core_v120_source = workspace
        .write_file(
            "core_v120.slx",
            "public class Core { public static int32 val() { return 120; } }",
        )
        .expect("write core v120");
    let core_v120_bin = workspace.file_path("core_v120.slxb");
    let compile_core_v120 = Cli::try_parse_from([
        "solix",
        "compile",
        core_v120_source.to_str().expect("valid path"),
        "--name",
        "core",
        "--version",
        "1.2.0",
        "--kind",
        "library",
        "-o",
        core_v120_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("compile core v120");
    assert_eq!(run(compile_core_v120).expect("compile"), 0);

    let install_core_v120 = Cli::try_parse_from([
        "solix",
        "install",
        core_v120_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("install core v120");
    assert_eq!(run(install_core_v120).expect("install"), 0);

    // Core 2.0.0 (conflicting major)
    let core_v200_source = workspace
        .write_file(
            "core_v200.slx",
            "public class Core { public static int32 val() { return 200; } }",
        )
        .expect("write core v200");
    let core_v200_bin = workspace.file_path("core_v200.slxb");
    let compile_core_v200 = Cli::try_parse_from([
        "solix",
        "compile",
        core_v200_source.to_str().expect("valid path"),
        "--name",
        "core",
        "--version",
        "2.0.0",
        "--kind",
        "library",
        "-o",
        core_v200_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("compile core v200");
    assert_eq!(run(compile_core_v200).expect("compile"), 0);

    let install_core_v200 = Cli::try_parse_from([
        "solix",
        "install",
        core_v200_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("install core v200");
    assert_eq!(run(install_core_v200).expect("install"), 0);

    // LibA depends on core@1.2.0
    let lib_a_source = workspace
        .write_file(
            "lib_a.slx",
            "import core.*; public class LibA { public static int32 a() { return Core.val(); } }",
        )
        .expect("write lib a");
    let lib_a_bin = workspace.file_path("lib_a.slxb");
    let compile_lib_a = Cli::try_parse_from([
        "solix",
        "compile",
        lib_a_source.to_str().expect("valid path"),
        "--name",
        "lib_a",
        "--version",
        "1.0.0",
        "--kind",
        "library",
        "--deps",
        "core@1.2.0:public",
        "-o",
        lib_a_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("compile lib a");
    assert_eq!(run(compile_lib_a).expect("compile lib a"), 0);

    let install_lib_a = Cli::try_parse_from([
        "solix",
        "install",
        lib_a_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("install lib a");
    assert_eq!(run(install_lib_a).expect("install lib a"), 0);

    // LibB depends on core@2.0.0
    let lib_b_source = workspace
        .write_file(
            "lib_b.slx",
            "import core.*; public class LibB { public static int32 b() { return Core.val(); } }",
        )
        .expect("write lib b");
    let lib_b_bin = workspace.file_path("lib_b.slxb");
    let compile_lib_b = Cli::try_parse_from([
        "solix",
        "compile",
        lib_b_source.to_str().expect("valid path"),
        "--name",
        "lib_b",
        "--version",
        "1.0.0",
        "--kind",
        "library",
        "--deps",
        "core@2.0.0:public",
        "-o",
        lib_b_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("compile lib b");
    assert_eq!(run(compile_lib_b).expect("compile lib b"), 0);

    let install_lib_b = Cli::try_parse_from([
        "solix",
        "install",
        lib_b_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("install lib b");
    assert_eq!(run(install_lib_b).expect("install lib b"), 0);

    // App attempts to depend on both lib_a@1.0.0 and lib_b@1.0.0
    let app_conflict_source = workspace
        .write_file(
            "app_conflict.slx",
            "import lib_a.*; import lib_b.*; public class App { public static int32 main() { return LibA.a() + LibB.b(); } }",
        )
        .expect("write app conflict");
    let app_conflict_bin = workspace.file_path("app_conflict.slxb");
    let compile_conflict = Cli::try_parse_from([
        "solix",
        "compile",
        app_conflict_source.to_str().expect("valid path"),
        "--name",
        "app_conflict",
        "--deps",
        "lib_a@1.0.0",
        "--deps",
        "lib_b@1.0.0",
        "-o",
        app_conflict_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("parse compile conflict");

    let compile_result = run(compile_conflict);
    assert!(
        compile_result.is_err(),
        "Compilation must fail due to conflicting major version requirements in dependency tree"
    );
}

#[test]
fn test_diamond_compatible_deduplication_cleanly_resolves() {
    let workspace = HermeticCliWorkspace::create().expect("Failed to create workspace");
    let package_store_directory = workspace.root_path().join("store");
    fs::create_dir_all(&package_store_directory).expect("Failed to create store dir");
    let store_string = package_store_directory.to_str().expect("valid path");

    // Core 1.1.0 and Core 1.3.0
    let core_v110_source = workspace
        .write_file(
            "core_v110.slx",
            "public class Core { public static int32 val() { return 10; } }",
        )
        .expect("write core v110");
    let core_v110_bin = workspace.file_path("core_v110.slxb");
    let compile_core_v110 = Cli::try_parse_from([
        "solix",
        "compile",
        core_v110_source.to_str().expect("valid path"),
        "--name",
        "core",
        "--version",
        "1.1.0",
        "--kind",
        "library",
        "-o",
        core_v110_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("compile core v110");
    assert_eq!(run(compile_core_v110).expect("compile"), 0);

    let install_core_v110 = Cli::try_parse_from([
        "solix",
        "install",
        core_v110_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("install core v110");
    assert_eq!(run(install_core_v110).expect("install"), 0);

    let core_v130_source = workspace
        .write_file(
            "core_v130.slx",
            "public class Core { public static int32 val() { return 20; } }",
        )
        .expect("write core v130");
    let core_v130_bin = workspace.file_path("core_v130.slxb");
    let compile_core_v130 = Cli::try_parse_from([
        "solix",
        "compile",
        core_v130_source.to_str().expect("valid path"),
        "--name",
        "core",
        "--version",
        "1.3.0",
        "--kind",
        "library",
        "-o",
        core_v130_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("compile core v130");
    assert_eq!(run(compile_core_v130).expect("compile"), 0);

    let install_core_v130 = Cli::try_parse_from([
        "solix",
        "install",
        core_v130_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("install core v130");
    assert_eq!(run(install_core_v130).expect("install"), 0);

    // LibA requires core@1.1.0
    let lib_a_source = workspace
        .write_file(
            "lib_a.slx",
            "import core.*; public class LibA { public static int32 a() { return Core.val(); } }",
        )
        .expect("write lib a");
    let lib_a_bin = workspace.file_path("lib_a.slxb");
    let compile_lib_a = Cli::try_parse_from([
        "solix",
        "compile",
        lib_a_source.to_str().expect("valid path"),
        "--name",
        "lib_a",
        "--version",
        "1.0.0",
        "--kind",
        "library",
        "--deps",
        "core@1.1.0",
        "-o",
        lib_a_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("compile lib a");
    assert_eq!(run(compile_lib_a).expect("compile lib a"), 0);

    let install_lib_a = Cli::try_parse_from([
        "solix",
        "install",
        lib_a_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("install lib a");
    assert_eq!(run(install_lib_a).expect("install lib a"), 0);

    // LibB requires core@1.3.0
    let lib_b_source = workspace
        .write_file(
            "lib_b.slx",
            "import core.*; public class LibB { public static int32 b() { return Core.val() + 1; } }",
        )
        .expect("write lib b");
    let lib_b_bin = workspace.file_path("lib_b.slxb");
    let compile_lib_b = Cli::try_parse_from([
        "solix",
        "compile",
        lib_b_source.to_str().expect("valid path"),
        "--name",
        "lib_b",
        "--version",
        "1.0.0",
        "--kind",
        "library",
        "--deps",
        "core@1.3.0",
        "-o",
        lib_b_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("compile lib b");
    assert_eq!(run(compile_lib_b).expect("compile lib b"), 0);

    let install_lib_b = Cli::try_parse_from([
        "solix",
        "install",
        lib_b_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("install lib b");
    assert_eq!(run(install_lib_b).expect("install lib b"), 0);

    // App depends on both LibA and LibB -> deduplicates to core@1.3.0 with zero duplicate symbols
    let app_diamond_source = workspace
        .write_file(
            "app_diamond.slx",
            r#"
import lib_a.*;
import lib_b.*;

public class AppDiamond {
    public static int32 main() {
        return LibA.a() + LibB.b();
    }
}
"#,
        )
        .expect("write app diamond");
    let app_diamond_bin = workspace.file_path("app_diamond.slxb");
    let compile_diamond = Cli::try_parse_from([
        "solix",
        "compile",
        app_diamond_source.to_str().expect("valid path"),
        "--name",
        "app_diamond",
        "--deps",
        "lib_a@1.0.0",
        "--deps",
        "lib_b@1.0.0",
        "-o",
        app_diamond_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("parse compile diamond");
    assert_eq!(
        run(compile_diamond).expect("compile diamond must succeed"),
        0
    );

    // Run diamond app: Core.val() is 20, LibA.a() is 20, LibB.b() is 21 -> 20 + 21 = 41
    let run_diamond = Cli::try_parse_from([
        "solix",
        "run",
        app_diamond_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("parse run diamond");
    assert_eq!(run(run_diamond).expect("run diamond"), 41);
}

#[test]
fn test_extern_import_on_the_fly_solver_fetching_and_root_facade() {
    let workspace = HermeticCliWorkspace::create().expect("Failed to create workspace");
    let package_store_directory = workspace.root_path().join("store");
    fs::create_dir_all(&package_store_directory).expect("Failed to create store dir");
    let store_string = package_store_directory.to_str().expect("valid path");

    // Install raylib package into the store with top-level package function initWindow
    let raylib_source = workspace
        .write_file(
            "raylib.slx",
            r#"
package raylib;

public int32 initWindow(int32 width, int32 height) {
    return width + height;
}
"#,
        )
        .expect("write raylib source");
    let raylib_bin = workspace.file_path("raylib.slxb");
    let compile_raylib = Cli::try_parse_from([
        "solix",
        "compile",
        raylib_source.to_str().expect("valid path"),
        "--name",
        "raylib",
        "--version",
        "1.2.0",
        "--kind",
        "library",
        "-o",
        raylib_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("compile raylib");
    assert_eq!(run(compile_raylib).expect("compile raylib"), 0);

    let install_raylib = Cli::try_parse_from([
        "solix",
        "install",
        raylib_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("install raylib");
    assert_eq!(run(install_raylib).expect("install raylib"), 0);

    // User source with standard import and NO --deps flag (On-the-Fly mode)
    let game_source = workspace
        .write_file(
            "game.slx",
            r#"
import raylib.initWindow;
import raylib.*;

public class GameApp {
    public static int32 main() {
        int32 size_one = raylib.initWindow(800, 600);
        int32 size_two = initWindow(100, 50);
        return size_one + size_two;
    }
}
"#,
        )
        .expect("write game source");
    let game_bin = workspace.file_path("game.slxb");

    // Notice: NO --deps flag passed! Parser phase dynamically queries solver for raylib
    let compile_game = Cli::try_parse_from([
        "solix",
        "compile",
        game_source.to_str().expect("valid path"),
        "--name",
        "game",
        "-o",
        game_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("compile game");
    assert_eq!(run(compile_game).expect("compile game"), 0);

    // Verify dependencies recorded in game.slxb
    let game_bytes = fs::read(&game_bin).expect("Read game.slxb");
    let game_program = BinaryProgram::from_bytes(&game_bytes).expect("Deserialize game.slxb");
    assert!(
        game_program
            .export_manifest
            .dependencies
            .iter()
            .any(|req| req.name == "raylib" && req.version.to_string() == "1.2.0"),
        "game.slxb must record raylib@1.2.0 dependency"
    );

    // Execute game.slxb: (800 + 600) + (100 + 50) = 1400 + 150 = 1550
    let run_game = Cli::try_parse_from([
        "solix",
        "run",
        game_bin.to_str().expect("valid path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("run game");
    assert_eq!(run(run_game).expect("run game"), 1550);
}

#[test]
fn test_cross_pc_runtime_dependency_validation_all_scenarios() {
    let workspace = HermeticCliWorkspace::create().expect("Failed to create workspace");

    // Environment A: Compile machine (PC A)
    let pc_a_store = workspace.root_path().join("store_pc_a");
    fs::create_dir_all(&pc_a_store).expect("create pc_a store");
    let pc_a_store_str = pc_a_store.to_str().expect("valid path");

    // Create raylib 1.2.0 archive on PC A
    let raylib_source = workspace
        .write_file(
            "raylib.slx",
            r#"
package raylib;

public int32 run_graphics() {
    return 77;
}
"#,
        )
        .expect("write raylib");
    let raylib_stage = workspace.root_path().join("raylib_stage");
    let raylib_bin_dir = raylib_stage.join("bin");
    fs::create_dir_all(&raylib_bin_dir).expect("create raylib bin");
    fs::write(
        raylib_stage.join("manifest.toml"),
        r#"
[configuration]
name = "raylib"
version = "1.2.0"
description = "Raylib cross-pc"

[profiles.release]
entrypoint = "Window::init"
"#,
    )
    .expect("write raylib manifest");

    let raylib_v120_bin = raylib_bin_dir.join("raylib.slxb");
    let compile_raylib = Cli::try_parse_from([
        "solix",
        "compile",
        raylib_source.to_str().expect("valid path"),
        "--name",
        "raylib",
        "--version",
        "1.2.0",
        "--kind",
        "library",
        "-o",
        raylib_v120_bin.to_str().expect("valid path"),
        "--pkg-dir",
        pc_a_store_str,
    ])
    .expect("compile raylib");
    assert_eq!(run(compile_raylib).expect("compile raylib"), 0);

    let raylib_v120_archive = workspace.file_path("raylib_120.slxarc");
    SlxarcArchive::pack_directory(&raylib_stage, &raylib_v120_archive).expect("pack archive");

    let install_raylib_pc_a = Cli::try_parse_from([
        "solix",
        "install",
        raylib_v120_archive.to_str().expect("valid path"),
        "--pkg-dir",
        pc_a_store_str,
    ])
    .expect("install on pc a");
    assert_eq!(run(install_raylib_pc_a).expect("install raylib pc a"), 0);

    // Compile app.slxb on PC A
    let app_source = workspace
        .write_file(
            "app_target.slx",
            r#"
import raylib.*;

public class App {
    public static int32 main() {
        return raylib.run_graphics();
    }
}
"#,
        )
        .expect("write app");
    let app_bin = workspace.file_path("app_target.slxb");
    let compile_app = Cli::try_parse_from([
        "solix",
        "compile",
        app_source.to_str().expect("valid path"),
        "--name",
        "app_target",
        "--deps",
        "raylib@1.2.0",
        "-o",
        app_bin.to_str().expect("valid path"),
        "--pkg-dir",
        pc_a_store_str,
    ])
    .expect("compile app on pc a");
    assert_eq!(run(compile_app).expect("compile app"), 0);

    // Environment B: Target machine (PC B)
    let pc_b_store = workspace.root_path().join("store_pc_b");
    fs::create_dir_all(&pc_b_store).expect("create pc_b store");
    let pc_b_store_str = pc_b_store.to_str().expect("valid path");

    // SCENARIO 1: raylib missing on PC B -> fails immediately
    let run_scenario_1 = Cli::try_parse_from([
        "solix",
        "run",
        app_bin.to_str().expect("valid path"),
        "--pkg-dir",
        pc_b_store_str,
    ])
    .expect("parse run scenario 1");
    let result_scenario_1 = run(run_scenario_1);
    assert!(
        result_scenario_1.is_err(),
        "Scenario 1: Running on PC B with missing dependency must fail"
    );
    let error_message_1 = format!("{:?}", result_scenario_1.err());
    assert!(
        error_message_1.contains("raylib") && error_message_1.contains("1.2.0"),
        "Scenario 1 error must mention missing raylib@1.2.0: {error_message_1}"
    );

    // SCENARIO 2: Older incompatible version raylib 1.1.0 on PC B -> fails
    let raylib_v110_stage = workspace.root_path().join("raylib_v110_stage");
    let raylib_v110_bin_dir = raylib_v110_stage.join("bin");
    fs::create_dir_all(&raylib_v110_bin_dir).expect("create v110 bin dir");
    fs::write(
        raylib_v110_stage.join("manifest.toml"),
        r#"
[configuration]
name = "raylib"
version = "1.1.0"

[profiles.release]
entrypoint = "Window::init"
"#,
    )
    .expect("write v110 manifest");
    let raylib_v110_bin = raylib_v110_bin_dir.join("raylib.slxb");
    let compile_v110 = Cli::try_parse_from([
        "solix",
        "compile",
        raylib_source.to_str().expect("valid path"),
        "--name",
        "raylib",
        "--version",
        "1.1.0",
        "--kind",
        "library",
        "-o",
        raylib_v110_bin.to_str().expect("valid path"),
        "--pkg-dir",
        pc_b_store_str,
    ])
    .expect("compile v110");
    assert_eq!(run(compile_v110).expect("compile"), 0);

    let raylib_v110_archive = workspace.file_path("raylib_110.slxarc");
    SlxarcArchive::pack_directory(&raylib_v110_stage, &raylib_v110_archive).expect("pack v110");
    let install_v110 = Cli::try_parse_from([
        "solix",
        "install",
        raylib_v110_archive.to_str().expect("valid path"),
        "--pkg-dir",
        pc_b_store_str,
    ])
    .expect("install v110");
    assert_eq!(run(install_v110).expect("install"), 0);

    let run_scenario_2 = Cli::try_parse_from([
        "solix",
        "run",
        app_bin.to_str().expect("valid path"),
        "--pkg-dir",
        pc_b_store_str,
    ])
    .expect("parse run scenario 2");
    let result_scenario_2 = run(run_scenario_2);
    assert!(
        result_scenario_2.is_err(),
        "Scenario 2: Older installed version 1.1.0 must fail against required 1.2.0"
    );

    // Clean up v110 from PC B
    let uninstall_v110 =
        Cli::try_parse_from(["solix", "uninstall", "raylib", "--pkg-dir", pc_b_store_str])
            .expect("uninstall v110");
    assert_eq!(run(uninstall_v110).expect("uninstall"), 0);

    // SCENARIO 3: Major version mismatch raylib 2.0.0 on PC B -> fails
    let raylib_v200_stage = workspace.root_path().join("raylib_v200_stage");
    let raylib_v200_bin_dir = raylib_v200_stage.join("bin");
    fs::create_dir_all(&raylib_v200_bin_dir).expect("create v200 bin dir");
    fs::write(
        raylib_v200_stage.join("manifest.toml"),
        r#"
[configuration]
name = "raylib"
version = "2.0.0"

[profiles.release]
entrypoint = "Window::init"
"#,
    )
    .expect("write v200 manifest");
    let raylib_v200_bin = raylib_v200_bin_dir.join("raylib.slxb");
    let compile_v200 = Cli::try_parse_from([
        "solix",
        "compile",
        raylib_source.to_str().expect("valid path"),
        "--name",
        "raylib",
        "--version",
        "2.0.0",
        "--kind",
        "library",
        "-o",
        raylib_v200_bin.to_str().expect("valid path"),
        "--pkg-dir",
        pc_b_store_str,
    ])
    .expect("compile v200");
    assert_eq!(run(compile_v200).expect("compile"), 0);

    let raylib_v200_archive = workspace.file_path("raylib_200.slxarc");
    SlxarcArchive::pack_directory(&raylib_v200_stage, &raylib_v200_archive).expect("pack v200");
    let install_v200 = Cli::try_parse_from([
        "solix",
        "install",
        raylib_v200_archive.to_str().expect("valid path"),
        "--pkg-dir",
        pc_b_store_str,
    ])
    .expect("install v200");
    assert_eq!(run(install_v200).expect("install"), 0);

    let run_scenario_3 = Cli::try_parse_from([
        "solix",
        "run",
        app_bin.to_str().expect("valid path"),
        "--pkg-dir",
        pc_b_store_str,
    ])
    .expect("parse run scenario 3");
    let result_scenario_3 = run(run_scenario_3);
    assert!(
        result_scenario_3.is_err(),
        "Scenario 3: Major version 2.0.0 must fail against required 1.2.0"
    );

    // Clean up v200 from PC B
    let uninstall_v200 =
        Cli::try_parse_from(["solix", "uninstall", "raylib", "--pkg-dir", pc_b_store_str])
            .expect("uninstall v200");
    assert_eq!(run(uninstall_v200).expect("uninstall"), 0);

    // SCENARIO 4: Newer compatible version raylib 1.4.2 on PC B -> succeeds
    let raylib_v142_stage = workspace.root_path().join("raylib_v142_stage");
    let raylib_v142_bin_dir = raylib_v142_stage.join("bin");
    fs::create_dir_all(&raylib_v142_bin_dir).expect("create v142 bin dir");
    fs::write(
        raylib_v142_stage.join("manifest.toml"),
        r#"
[configuration]
name = "raylib"
version = "1.4.2"

[profiles.release]
entrypoint = "Window::init"
"#,
    )
    .expect("write v142 manifest");
    let raylib_v142_bin = raylib_v142_bin_dir.join("raylib.slxb");
    let compile_v142 = Cli::try_parse_from([
        "solix",
        "compile",
        raylib_source.to_str().expect("valid path"),
        "--name",
        "raylib",
        "--version",
        "1.4.2",
        "--kind",
        "library",
        "-o",
        raylib_v142_bin.to_str().expect("valid path"),
        "--pkg-dir",
        pc_b_store_str,
    ])
    .expect("compile v142");
    assert_eq!(run(compile_v142).expect("compile"), 0);

    let raylib_v142_archive = workspace.file_path("raylib_142.slxarc");
    SlxarcArchive::pack_directory(&raylib_v142_stage, &raylib_v142_archive).expect("pack v142");
    let install_v142 = Cli::try_parse_from([
        "solix",
        "install",
        raylib_v142_archive.to_str().expect("valid path"),
        "--pkg-dir",
        pc_b_store_str,
    ])
    .expect("install v142");
    assert_eq!(run(install_v142).expect("install"), 0);

    // Scenario 4a: Without --yolo, running app pinned to raylib@1.2.0 against raylib@1.4.2
    // must fail cryptographic checksum verification (Milestone 026 security invariant).
    let run_scenario_4_strict = Cli::try_parse_from([
        "solix",
        "run",
        app_bin.to_str().expect("valid path"),
        "--pkg-dir",
        pc_b_store_str,
    ])
    .expect("parse run scenario 4 strict");
    assert!(
        run(run_scenario_4_strict).is_err(),
        "Scenario 4 strict: Running without --yolo must fail checksum verification on upgraded package"
    );

    // Scenario 4b: With --yolo, checksum verification is bypassed, allowing SemVer compatible raylib@1.4.2 to run.
    let run_scenario_4_yolo = Cli::try_parse_from([
        "solix",
        "run",
        app_bin.to_str().expect("valid path"),
        "--pkg-dir",
        pc_b_store_str,
        "--yolo",
    ])
    .expect("parse run scenario 4 yolo");
    assert_eq!(
        run(run_scenario_4_yolo).expect("Scenario 4 with --yolo must succeed"),
        77,
        "Scenario 4: Executing app against installed raylib@1.4.2 with --yolo must return 77"
    );
}

#[test]
fn test_issue_395_cli_multi_version_private_diamond_succeeds_end_to_end() {
    let workspace = HermeticCliWorkspace::create().expect("Failed to create workspace");
    let store_dir = workspace.root_path().join("store");
    fs::create_dir_all(&store_dir).expect("Failed to create store");
    let store_string = store_dir.to_str().expect("valid path");

    // Publish core@1.2.0 returning 120 and core@2.0.0 returning 200
    for (ver_str, ret_literal, file_name) in
        [("1.2.0", "120", "core_120"), ("2.0.0", "200", "core_200")]
    {
        let src_path = workspace
            .write_file(
                &format!("{file_name}.slx"),
                &format!(
                    "public class Core {{ public static int32 val() {{ return {ret_literal}; }} }}"
                ),
            )
            .expect("write core");
        let bin_path = workspace.file_path(&format!("{file_name}.slxb"));
        let compile_cli = Cli::try_parse_from([
            "solix",
            "compile",
            src_path.to_str().expect("path"),
            "--name",
            "core",
            "--version",
            ver_str,
            "--kind",
            "library",
            "-o",
            bin_path.to_str().expect("path"),
            "--pkg-dir",
            store_string,
        ])
        .expect("parse compile core");
        assert_eq!(run(compile_cli).expect("compile core"), 0);

        let install_cli = Cli::try_parse_from([
            "solix",
            "install",
            bin_path.to_str().expect("path"),
            "--pkg-dir",
            store_string,
        ])
        .expect("parse install core");
        assert_eq!(run(install_cli).expect("install core"), 0);
    }

    // lib_alpha privately depends on core@1.2.0; lib_beta privately depends on core@2.0.0
    for (lib_name, cls_name, method_name, core_dep) in [
        ("lib_alpha", "LibAlpha", "alpha_val", "core@1.2.0"),
        ("lib_beta", "LibBeta", "beta_val", "core@2.0.0"),
    ] {
        let src_path = workspace
            .write_file(
                &format!("{lib_name}.slx"),
                &format!(
                    "import core.*; public class {cls_name} {{ public static int32 {method_name}() {{ return Core.val(); }} }}"
                ),
            )
            .expect("write lib");
        let bin_path = workspace.file_path(&format!("{lib_name}.slxb"));
        let compile_cli = Cli::try_parse_from([
            "solix",
            "compile",
            src_path.to_str().expect("path"),
            "--name",
            lib_name,
            "--version",
            "1.0.0",
            "--kind",
            "library",
            "--deps",
            core_dep,
            "-o",
            bin_path.to_str().expect("path"),
            "--pkg-dir",
            store_string,
        ])
        .expect("parse compile lib");
        assert_eq!(run(compile_cli).expect("compile lib"), 0);

        let install_cli = Cli::try_parse_from([
            "solix",
            "install",
            bin_path.to_str().expect("path"),
            "--pkg-dir",
            store_string,
        ])
        .expect("parse install lib");
        assert_eq!(run(install_cli).expect("install lib"), 0);
    }

    // Consumer combines both lib_alpha and lib_beta in dynamic debug mode -> returns 120 + 200 = 320!
    let app_src = workspace
        .write_file(
            "app_cohabit.slx",
            "import lib_alpha.*; import lib_beta.*; public class App { public static int32 main() { return LibAlpha.alpha_val() + LibBeta.beta_val(); } }",
        )
        .expect("write app");
    let app_bin = workspace.file_path("app_cohabit.slxb");
    let compile_app = Cli::try_parse_from([
        "solix",
        "compile",
        app_src.to_str().expect("path"),
        "--name",
        "app_cohabit",
        "--deps",
        "lib_alpha@1.0.0",
        "--deps",
        "lib_beta@1.0.0",
        "-o",
        app_bin.to_str().expect("path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("parse compile app");
    assert_eq!(run(compile_app).expect("compile app"), 0);

    let run_app = Cli::try_parse_from([
        "solix",
        "run",
        app_bin.to_str().expect("path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("parse run app");
    assert_eq!(
        run(run_app).expect("execute cohabiting diamond app"),
        320,
        "Private transitive diamond with core@1.2.0 and core@2.0.0 must cohabit and return 320"
    );
}

#[test]
fn test_manifest_mode_rejects_undeclared_external_import() {
    let workspace = HermeticCliWorkspace::create().expect("create workspace");
    let store_dir = workspace.root_path().join("store");
    fs::create_dir_all(&store_dir).expect("create store");
    let store_string = store_dir.to_str().expect("store path");

    // Install a valid library 'greeter' in the store, but DO NOT declare it in manifest.yaml
    let greeter_src = workspace
        .write_file(
            "greeter/src/lib.slx",
            r#"
package greeter;

public class Greeter {
    public static int32 ping() {
        return 7;
    }
}
"#,
        )
        .expect("write greeter");
    let greeter_bin = workspace.file_path("greeter.slxb");
    let compile_greeter = Cli::try_parse_from([
        "solix",
        "compile",
        "source",
        greeter_src.to_str().expect("path"),
        "--kind",
        "library",
        "--embed-ast",
        "--name",
        "greeter",
        "--version",
        "1.0.0",
        "-o",
        greeter_bin.to_str().expect("path"),
    ])
    .expect("parse compile greeter");
    assert_eq!(run(compile_greeter).expect("compile greeter"), 0);

    let install_greeter = Cli::try_parse_from([
        "solix",
        "install",
        greeter_bin.to_str().expect("path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("parse install greeter");
    assert_eq!(run(install_greeter).expect("install greeter"), 0);

    // Create a manifest-backed project that imports 'greeter' WITHOUT declaring it in dependencies
    workspace
        .write_file(
            "app/manifest.yaml",
            r#"
configuration:
  name: strict_app
  version: 0.1.0
profiles:
  release:
    kind: executable
    entrypoint: Main::main
"#,
        )
        .expect("write manifest");
    let app_main = workspace
        .write_file(
            "app/src/main.slx",
            r#"
import greeter.Greeter;

public class Main {
    public static int32 main() {
        return Greeter::ping();
    }
}
"#,
        )
        .expect("write main");
    let app_out = workspace.file_path("strict_app.slxb");
    let compile_app = Cli::try_parse_from([
        "solix",
        "compile",
        "source",
        app_main.to_str().expect("path"),
        "--profile",
        "release",
        "--pkg-dir",
        store_string,
        "-o",
        app_out.to_str().expect("path"),
    ])
    .expect("parse compile strict_app");
    let compile_res = run(compile_app);
    assert!(
        compile_res.is_err(),
        "Manifest mode must reject importing undeclared external package 'greeter': {compile_res:?}"
    );
}

#[test]
fn test_on_the_fly_mode_with_dep_override_and_installed_lookup() {
    let workspace = HermeticCliWorkspace::create().expect("create workspace");
    let store_dir = workspace.root_path().join("store");
    fs::create_dir_all(&store_dir).expect("create store");
    let store_string = store_dir.to_str().expect("store path");

    for (ver, ret_val) in [("1.0.0", 10), ("2.0.0", 20)] {
        let dir_name = format!("verlib_{}", ver.replace('.', "_"));
        let lib_src = workspace
            .write_file(
                &format!("{dir_name}/lib.slx"),
                &format!(
                    r#"
package verlib;

public class VerApi {{
    public static int32 value() {{
        return {ret_val};
    }}
}}
"#
                ),
            )
            .expect("write verlib");
        let lib_bin = workspace.file_path(&format!("{dir_name}.slxb"));
        let compile_lib = Cli::try_parse_from([
            "solix",
            "compile",
            "source",
            lib_src.to_str().expect("path"),
            "--kind",
            "library",
            "--embed-ast",
            "--name",
            "verlib",
            "--version",
            ver,
            "-o",
            lib_bin.to_str().expect("path"),
        ])
        .expect("parse compile verlib");
        assert_eq!(run(compile_lib).expect("compile verlib"), 0);

        let install_lib = Cli::try_parse_from([
            "solix",
            "install",
            lib_bin.to_str().expect("path"),
            "--pkg-dir",
            store_string,
            "--force",
        ])
        .expect("parse install verlib");
        assert_eq!(run(install_lib).expect("install verlib"), 0);
    }

    // Standalone script (NO manifest.yaml) using standard import
    let script_src = workspace
        .write_file(
            "standalone.slx",
            r#"
import verlib.VerApi;

public class Main {
    public static int32 main() {
        return VerApi::value();
    }
}
"#,
        )
        .expect("write standalone");

    // 1. Default On-the-Fly lookup resolves latest installed version (2.0.0 -> 20)
    let run_latest = Cli::try_parse_from([
        "solix",
        "run",
        script_src.to_str().expect("path"),
        "--pkg-dir",
        store_string,
    ])
    .expect("parse run latest");
    assert_eq!(run(run_latest).expect("run latest"), 20);

    // 2. Explicit --dep override pins 1.0.0 (-> 10)
    let run_pinned = Cli::try_parse_from([
        "solix",
        "run",
        script_src.to_str().expect("path"),
        "--dep",
        "verlib@=1.0.0",
        "--pkg-dir",
        store_string,
    ])
    .expect("parse run pinned");
    assert_eq!(run(run_pinned).expect("run pinned"), 10);
}
