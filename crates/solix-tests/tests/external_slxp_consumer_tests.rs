//! End-to-end integration tests for consuming external `.slxp` packages
//! from a real multi-file Solix consumer project via `solix` CLI workflows (`build`, `install`, `new`, `add`, `run`).
//! Covers Deliverable 4 of GitHub issue #456 with strict `GL-0011` identifier hygiene.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

use clap::Parser;
use solix_toolchain::Cli;

fn run_solix_cli(args: &[&str]) -> i32 {
    let parsed_cli = Cli::try_parse_from(args)
        .unwrap_or_else(|parse_error| panic!("Failed to parse CLI args {args:?}: {parse_error}"));
    solix_toolchain::run(parsed_cli)
        .unwrap_or_else(|exec_error| panic!("Failed to execute CLI args {args:?}: {exec_error:?}"))
}

fn build_synthetic_library(
    workspace_dir: &Path,
    package_name: &str,
    profile_name: &str,
    source_files: &[(&str, &str)],
) -> PathBuf {
    let project_dir = workspace_dir.join(format!("{package_name}_{profile_name}"));
    let project_str = project_dir.to_str().expect("valid UTF-8 library path");

    assert_eq!(
        run_solix_cli(&[
            "solix",
            "new",
            "package",
            project_str,
            "--name",
            package_name,
            "--no-std",
            "--no-native",
        ]),
        0
    );

    let manifest_path = project_dir.join("manifest.yaml");
    let manifest_text = std::fs::read_to_string(&manifest_path).expect("read manifest.yaml");
    std::fs::write(
        &manifest_path,
        manifest_text.replace("entrypoint: \"Main::main\"", "kind: library"),
    )
    .expect("set kind: library in manifest.yaml");

    let main_slx = project_dir.join("src").join("main.slx");
    if main_slx.exists() {
        std::fs::remove_file(&main_slx).expect("remove default template main.slx");
    }

    for (rel_path, content) in source_files {
        let target_path = project_dir.join("src").join(rel_path);
        if let Some(parent_dir) = target_path.parent() {
            std::fs::create_dir_all(parent_dir).expect("create library source parent dir");
        }
        std::fs::write(&target_path, content).expect("write library source file");
    }

    assert_eq!(
        run_solix_cli(&[
            "solix",
            "build",
            project_str,
            "--profile",
            profile_name,
            "--target",
            "host",
        ]),
        0
    );

    let slxp_path = project_dir
        .join("build")
        .join(profile_name)
        .join(format!("{package_name}.slxp"));
    assert!(
        slxp_path.exists(),
        "Expected .slxp artifact at '{}'",
        slxp_path.display()
    );
    slxp_path
}

fn install_into_store(slxp_path: &Path, profile_name: &str, pkg_store_dir: &Path) {
    let slxp_str = slxp_path.to_str().expect("valid UTF-8 .slxp path");
    let pkg_dir_str = pkg_store_dir.to_str().expect("valid UTF-8 pkg_dir path");
    let exit_code = run_solix_cli(&[
        "solix",
        "install",
        "package",
        slxp_str,
        "--profile",
        profile_name,
        "--pkg-dir",
        pkg_dir_str,
        "--force",
    ]);
    assert_eq!(exit_code, 0, "solix install failed for {slxp_str}");
}

fn build_and_install_synthetic_libs(
    workspace_dir: &Path,
    pkg_store_dir: &Path,
    profile_name: &str,
) {
    let core_math_slxp = build_synthetic_library(
        workspace_dir,
        "core_math",
        profile_name,
        &[(
            "vector3.slx",
            r#"
package core_math;

public class Vector3 {
    public int32 x;
    public int32 y;
    public int32 z;

    public Vector3(int32 initial_x, int32 initial_y, int32 initial_z) {
        this.x = initial_x;
        this.y = initial_y;
        this.z = initial_z;
    }

    public int32 manhattan_sum() {
        return this.x + this.y + this.z;
    }
}
"#,
        )],
    );

    let scene_kit_slxp = build_synthetic_library(
        workspace_dir,
        "scene_kit",
        profile_name,
        &[(
            "box_list.slx",
            r#"
package scene_kit;

public class IntPair<FirstType, SecondType> {
    public FirstType first;
    public SecondType second;

    public IntPair(FirstType first_val, SecondType second_val) {
        this.first = first_val;
        this.second = second_val;
    }
}

public class SceneNode {
    public int32 id;

    public SceneNode(int32 node_id) {
        this.id = node_id;
    }

    public virtual int32 score() {
        return this.id;
    }
}
"#,
        )],
    );

    install_into_store(&core_math_slxp, profile_name, pkg_store_dir);
    install_into_store(&scene_kit_slxp, profile_name, pkg_store_dir);
}

fn write_consumer_sources(consumer_dir: &Path) {
    let models_dir = consumer_dir.join("src").join("models");
    let services_dir = consumer_dir.join("src").join("services");
    std::fs::create_dir_all(&models_dir).expect("create src/models");
    std::fs::create_dir_all(&services_dir).expect("create src/services");

    std::fs::write(
        models_dir.join("scene_entity.slx"),
        r#"
package consumer_app.models;

import core_math.Vector3;

public class SceneEntity {
    public int32 entity_id;
    public Vector3 world_position;

    public SceneEntity(int32 initial_id, Vector3 initial_pos) {
        this.entity_id = initial_id;
        this.world_position = initial_pos;
    }

    public int32 weighted_score() {
        return this.entity_id * 10 + this.world_position.manhattan_sum();
    }
}
"#,
    )
    .expect("write scene_entity.slx");

    std::fs::write(
        services_dir.join("pipeline_service.slx"),
        r#"
package consumer_app.services;

import core_math.Vector3;
import scene_kit.IntPair;
import scene_kit.SceneNode;
import consumer_app.models.SceneEntity;

public class CustomNode extends SceneNode {
    public CustomNode(int32 node_id) : super(node_id) {}

    public override int32 score() {
        return this.id * 3;
    }
}

public class PipelineService {
    public static int32 run_all() {
        SceneEntity entity = new SceneEntity(3, new Vector3(2, 4, 6));
        if (entity.weighted_score() != 42) {
            return 10;
        }

        IntPair<int32, string> pair = new IntPair<int32, string>(99, "ok");
        if (pair.first != 99 || pair.second != "ok") {
            return 11;
        }

        SceneNode node = new CustomNode(7);
        if (node.score() != 21) {
            return 12;
        }

        return 0;
    }
}
"#,
    )
    .expect("write pipeline_service.slx");

    std::fs::write(
        consumer_dir.join("src").join("main.slx"),
        r#"
package consumer_app;

import consumer_app.services.PipelineService;

public class Main {
    public static int32 main() {
        return PipelineService::run_all();
    }
}
"#,
    )
    .expect("write main.slx");
}

fn run_consumer_profile_e2e(profile_name: &str) {
    let temp_workspace = tempfile::tempdir().expect("create temp workspace");
    let libs_dir = temp_workspace.path().join("libs");
    let pkg_store_dir = temp_workspace.path().join("pkg_store");
    let consumer_dir = temp_workspace
        .path()
        .join(format!("consumer_{profile_name}"));
    let pkg_dir_str = pkg_store_dir.to_str().expect("valid UTF-8 pkg_dir");
    let consumer_dir_str = consumer_dir.to_str().expect("valid UTF-8 consumer_dir");

    build_and_install_synthetic_libs(&libs_dir, &pkg_store_dir, profile_name);

    assert_eq!(
        run_solix_cli(&[
            "solix",
            "new",
            "package",
            consumer_dir_str,
            "--name",
            "consumer_app",
            "--no-std",
            "--no-native",
        ]),
        0
    );

    assert_eq!(
        run_solix_cli(&[
            "solix",
            "add",
            "core_math",
            "--path",
            consumer_dir_str,
            "--dep-profile",
            profile_name,
            "--pkg-dir",
            pkg_dir_str,
        ]),
        0
    );
    assert_eq!(
        run_solix_cli(&[
            "solix",
            "add",
            "scene_kit",
            "--path",
            consumer_dir_str,
            "--dep-profile",
            profile_name,
            "--pkg-dir",
            pkg_dir_str,
        ]),
        0
    );

    write_consumer_sources(&consumer_dir);

    assert_eq!(
        run_solix_cli(&[
            "solix",
            "build",
            consumer_dir_str,
            "--profile",
            profile_name,
            "--pkg-dir",
            pkg_dir_str,
        ]),
        0
    );

    let built_slxp = consumer_dir
        .join("build")
        .join(profile_name)
        .join("consumer_app.slxp");
    assert!(
        built_slxp.exists(),
        "Built {profile_name} consumer .slxp missing at '{}'",
        built_slxp.display()
    );

    let run_exit_code = run_solix_cli(&[
        "solix",
        "run",
        built_slxp.to_str().expect("valid UTF-8 built .slxp"),
        "--pkg-dir",
        pkg_dir_str,
    ]);
    assert_eq!(run_exit_code, 0);
}

#[test]
fn test_external_slxp_consumer_release() {
    run_consumer_profile_e2e("release");
}

#[test]
fn test_external_slxp_consumer_debug() {
    run_consumer_profile_e2e("debug");
}
