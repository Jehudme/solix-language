//! End-to-end integration tests for consuming external `.slxp` packages (`solixlib` and `raylib`)
//! from a real multi-file Solix consumer project via `solix` CLI workflows (`build`, `install`, `new`, `add`, `run`).
//! Covers Deliverable 4 of GitHub issue #456 with strict `GL-0011` identifier hygiene.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use clap::Parser;
use solix_toolchain::Cli;

struct PackagedLibraryPaths {
    solixlib_release: PathBuf,
    solixlib_debug: PathBuf,
    raylib_release: PathBuf,
}

fn workspace_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(|parent_dir| parent_dir.parent())
        .expect("solix-tests must live under crates/solix-tests")
        .to_path_buf()
}

fn run_solix_cli(args: &[&str]) -> i32 {
    let parsed_cli = Cli::try_parse_from(args)
        .unwrap_or_else(|parse_error| panic!("Failed to parse CLI args {args:?}: {parse_error}"));
    solix_toolchain::run(parsed_cli)
        .unwrap_or_else(|exec_error| panic!("Failed to execute CLI args {args:?}: {exec_error:?}"))
}

fn ensure_library_slxp(
    project_dir: &Path,
    profile_name: &str,
    artifact_name: &str,
) -> Option<PathBuf> {
    let slxp_path = project_dir
        .join("build")
        .join(profile_name)
        .join(format!("{artifact_name}.slxp"));
    if !slxp_path.exists() {
        if !cfg!(target_os = "linux") {
            return None;
        }
        let project_str = project_dir.to_str().expect("valid UTF-8 library path");
        let exit_code = run_solix_cli(&[
            "solix",
            "build",
            project_str,
            "--profile",
            profile_name,
            "--target",
            "host",
        ]);
        assert_eq!(
            exit_code,
            0,
            "solix build failed for {} ({profile_name})",
            project_dir.display()
        );
    }
    assert!(
        slxp_path.exists(),
        "Expected .slxp artifact at '{}'",
        slxp_path.display()
    );
    Some(slxp_path)
}

fn packaged_libraries() -> Option<&'static PackagedLibraryPaths> {
    static PACKAGED_OPT: OnceLock<Option<PackagedLibraryPaths>> = OnceLock::new();
    PACKAGED_OPT
        .get_or_init(|| {
            let root_dir = workspace_root();
            let solixlib_dir = root_dir.join("libraries").join("solixlib");
            let raylib_dir = root_dir.join("libraries").join("raylib");

            let solixlib_release = ensure_library_slxp(&solixlib_dir, "release", "solix")?;
            let solixlib_debug = ensure_library_slxp(&solixlib_dir, "debug", "solix")?;
            let raylib_release = ensure_library_slxp(&raylib_dir, "release", "raylib")?;

            Some(PackagedLibraryPaths {
                solixlib_release,
                solixlib_debug,
                raylib_release,
            })
        })
        .as_ref()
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

fn write_consumer_sources(consumer_dir: &Path, scratch_file_path: &Path) {
    let models_dir = consumer_dir.join("src").join("models");
    let services_dir = consumer_dir.join("src").join("services");
    std::fs::create_dir_all(&models_dir).expect("create src/models");
    std::fs::create_dir_all(&services_dir).expect("create src/services");

    let scratch_path_escaped = scratch_file_path
        .to_str()
        .expect("valid UTF-8 scratch path")
        .replace('\\', "\\\\")
        .replace('"', "\\\"");

    std::fs::write(
        models_dir.join("scene_entity.slx"),
        r#"
package consumer_app.models;

import solix.core.String;
import raylib.Vector3;
import raylib.Color;
import raylib.Rectangle;

public class SceneEntity {
    public int32 entity_id;
    public String entity_name;
    public Vector3 world_position;
    public Color tint_color;
    public Rectangle screen_bounds;

    public SceneEntity(
        int32 initial_id,
        String initial_name,
        Vector3 initial_pos,
        Color initial_tint,
        Rectangle initial_bounds
    ) {
        this.entity_id = initial_id;
        this.entity_name = initial_name;
        this.world_position = initial_pos;
        this.tint_color = initial_tint;
        this.screen_bounds = initial_bounds;
    }

    public int32 weighted_score() {
        return this.entity_id * 10 + (int32)this.world_position.x;
    }
}
"#,
    )
    .expect("write scene_entity.slx");

    let service_source = format!(
        r#"
package consumer_app.services;

import solix.core.String;
import solix.core.Optional;
import solix.core.Result;
import solix.core.InvalidOperationException;
import solix.collections.List;
import solix.collections.HashMap;
import solix.json.JsonValue;
import solix.io.File;
import solix.compress.Gzip;
import raylib.Vector2;
import raylib.Vector3;
import raylib.Color;
import raylib.Rectangle;
import raylib.Camera3D;
import consumer_app.models.SceneEntity;

public class PipelineService {{
    public static int32 accumulated_sum = 0;

    public static int32 run_all() {{
        PipelineService::accumulated_sum = 0;
        Vector2 origin_2d = new Vector2((float32)12.0, (float32)34.0);
        if ((int32)origin_2d.x != 12 || (int32)origin_2d.y != 34) {{
            return 10;
        }}

        Vector3 cam_pos = new Vector3((float32)5.0, (float32)10.0, (float32)15.0);
        Vector3 cam_target = new Vector3((float32)0.0, (float32)0.0, (float32)0.0);
        Vector3 cam_up = new Vector3((float32)0.0, (float32)1.0, (float32)0.0);
        Camera3D main_cam = new Camera3D(cam_pos, cam_target, cam_up, (float32)45.0, 0);
        if ((int32)main_cam.position.x != 5 || (int32)main_cam.fovy != 45) {{
            return 11;
        }}

        Color primary_tint = new Color((uint8)255, (uint8)128, (uint8)64, (uint8)255);
        Rectangle hud_rect = new Rectangle((float32)10.0, (float32)20.0, (float32)100.0, (float32)50.0);

        List<SceneEntity> entity_list = new List<SceneEntity>();
        entity_list.add(new SceneEntity(1, new String("Alpha"), new Vector3((float32)2.0, (float32)0.0, (float32)0.0), primary_tint, hud_rect));
        entity_list.add(new SceneEntity(2, new String("Beta"), new Vector3((float32)4.0, (float32)0.0, (float32)0.0), Color::GOLD, hud_rect));
        entity_list.add(new SceneEntity(3, new String("Gamma"), new Vector3((float32)6.0, (float32)0.0, (float32)0.0), Color::ORANGE, hud_rect));

        if (entity_list.size() != 3) {{
            return 12;
        }}

        SceneEntity second_entity = entity_list.get(1);
        if (second_entity.entity_id != 2) {{
            return 13;
        }}

        SceneEntity replacement_entity = new SceneEntity(
            4,
            new String("Delta"),
            new Vector3((float32)8.0, (float32)0.0, (float32)0.0),
            Color::PINK,
            hud_rect
        );
        entity_list.set(1, replacement_entity);
        if (entity_list.get(1).entity_id != 4) {{
            return 14;
        }}

        SceneEntity[] entity_array = entity_list.to_array();
        if (entity_array[1].entity_id != 4) {{
            return 15;
        }}

        entity_list.for_each((SceneEntity item) => {{
            PipelineService::accumulated_sum = PipelineService::accumulated_sum + item.entity_id;
        }});
        if (PipelineService::accumulated_sum != 8) {{
            return 16;
        }}

        List<SceneEntity> filtered_entities = entity_list.filter((SceneEntity item) => {{
            return item.entity_id >= 3;
        }});
        if (filtered_entities.size() != 2) {{
            return 17;
        }}

        List<int32> mapped_ids = entity_list.map<int32>((SceneEntity item) => {{
            return item.entity_id * 10;
        }});
        if (mapped_ids.size() != 3 || mapped_ids.get(0) != 10) {{
            return 18;
        }}

        HashMap<string, int32> score_map = new HashMap<string, int32>();
        score_map.put("Alpha", 10);
        score_map.put("Beta", 25);
        if (!score_map.contains_key("Alpha") || score_map.get("Beta") != 25) {{
            return 19;
        }}

        String greeting = new String("solix-external-slxp");
        String upper_greeting = greeting.to_upper();
        if (upper_greeting.length() != 19 || !upper_greeting.contains("EXTERNAL")) {{
            return 21;
        }}

        JsonValue parsed_json = JsonValue::parse("{{\"status\":\"ok\",\"count\":3}}");
        JsonValue count_node = parsed_json.query("/count");
        if (!parsed_json.stringify().contains("ok") || count_node == null) {{
            return 22;
        }}

        string target_file = "{scratch_path_escaped}";
        File::write_all_text(target_file, "persisted-slxp-payload");
        if (!File::exists(target_file)) {{
            return 23;
        }}
        String loaded_text = File::read_all_text(target_file);
        if (!loaded_text.contains("persisted-slxp-payload")) {{
            return 24;
        }}
        File::delete(target_file);

        int8[] compressed_bytes = Gzip::compress_string("roundtrip-gzip-data");
        String decompressed_text = Gzip::decompress_to_string(compressed_bytes);
        if (!decompressed_text.contains("roundtrip-gzip-data")) {{
            return 25;
        }}

        Optional<SceneEntity> present_opt = Optional::of<SceneEntity>(entity_list.get(0));
        Optional<SceneEntity> empty_opt = new Optional<SceneEntity>();
        if (!present_opt.is_present() || empty_opt.is_present()) {{
            return 26;
        }}
        SceneEntity fallback_entity = empty_opt.or_else(entity_list.get(1));
        if (fallback_entity.entity_id != 4) {{
            return 27;
        }}

        Result<int32, string> ok_res = Result::ok<int32, string>(99);
        Result<int32, string> err_res = Result::err<int32, string>("bad-input");
        if (!ok_res.is_ok() || ok_res.unwrap() != 99 || !err_res.is_err()) {{
            return 28;
        }}
        String err_str = new String(err_res.unwrap_err());
        if (!err_str.contains("bad-input")) {{
            return 29;
        }}

        bool caught_expected = false;
        try {{
            throw new InvalidOperationException("intentional-test-trap");
        }} catch (InvalidOperationException caught_error) {{
            caught_expected = true;
        }}
        if (!caught_expected) {{
            return 30;
        }}

        return 0;
    }}
}}
"#
    );

    std::fs::write(services_dir.join("pipeline_service.slx"), service_source)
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

#[test]
fn test_external_slxp_consumer_release_solixlib_and_raylib() {
    let Some(libs) = packaged_libraries() else {
        return;
    };
    let temp_workspace = tempfile::tempdir().expect("create temp workspace");
    let pkg_store_dir = temp_workspace.path().join("pkg_store");
    let consumer_dir = temp_workspace.path().join("consumer_release");
    let scratch_file = temp_workspace.path().join("io_roundtrip.txt");
    let pkg_dir_str = pkg_store_dir.to_str().expect("valid UTF-8 pkg_dir");
    let consumer_dir_str = consumer_dir.to_str().expect("valid UTF-8 consumer_dir");

    install_into_store(&libs.solixlib_release, "release", &pkg_store_dir);
    install_into_store(&libs.raylib_release, "release", &pkg_store_dir);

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
            "solix",
            "--path",
            consumer_dir_str,
            "--dep-profile",
            "release",
            "--pkg-dir",
            pkg_dir_str,
        ]),
        0
    );
    assert_eq!(
        run_solix_cli(&[
            "solix",
            "add",
            "raylib",
            "--path",
            consumer_dir_str,
            "--dep-profile",
            "release",
            "--pkg-dir",
            pkg_dir_str,
        ]),
        0
    );

    write_consumer_sources(&consumer_dir, &scratch_file);

    assert_eq!(
        run_solix_cli(&[
            "solix",
            "build",
            consumer_dir_str,
            "--profile",
            "release",
            "--pkg-dir",
            pkg_dir_str,
        ]),
        0
    );

    let built_slxp = consumer_dir
        .join("build")
        .join("release")
        .join("consumer_app.slxp");
    assert!(
        built_slxp.exists(),
        "Built consumer .slxp missing at '{}'",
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
fn test_external_slxp_consumer_debug_solixlib_and_raylib() {
    let Some(libs) = packaged_libraries() else {
        return;
    };
    let temp_workspace = tempfile::tempdir().expect("create temp workspace");
    let pkg_store_dir = temp_workspace.path().join("pkg_store_debug");
    let consumer_dir = temp_workspace.path().join("consumer_debug");
    let scratch_file = temp_workspace.path().join("io_roundtrip_debug.txt");
    let pkg_dir_str = pkg_store_dir.to_str().expect("valid UTF-8 pkg_dir");
    let consumer_dir_str = consumer_dir.to_str().expect("valid UTF-8 consumer_dir");

    install_into_store(&libs.solixlib_debug, "debug", &pkg_store_dir);
    install_into_store(&libs.raylib_release, "release", &pkg_store_dir);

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
            "solix",
            "--path",
            consumer_dir_str,
            "--dep-profile",
            "debug",
            "--pkg-dir",
            pkg_dir_str,
        ]),
        0
    );
    assert_eq!(
        run_solix_cli(&[
            "solix",
            "add",
            "raylib",
            "--path",
            consumer_dir_str,
            "--dep-profile",
            "release",
            "--pkg-dir",
            pkg_dir_str,
        ]),
        0
    );

    write_consumer_sources(&consumer_dir, &scratch_file);

    assert_eq!(
        run_solix_cli(&[
            "solix",
            "build",
            consumer_dir_str,
            "--profile",
            "debug",
            "--pkg-dir",
            pkg_dir_str,
        ]),
        0
    );

    let built_slxp = consumer_dir
        .join("build")
        .join("debug")
        .join("consumer_app.slxp");
    assert!(
        built_slxp.exists(),
        "Built debug consumer .slxp missing at '{}'",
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
