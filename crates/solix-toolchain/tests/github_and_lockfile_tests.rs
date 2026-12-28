//! Integration tests for GitHub-native packages, `path:` dependencies, `solix.lock`,
//! `solix update`, and `solix new --ci` (#510).

use solix_common::project::{ProjectManifest, SolixLockfile};
use solix_toolchain::{
    BuildArgs, Cli, Commands, InstallArgs, NewArgs, UpdateArgs, execute_build, execute_update, run,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use tempfile::tempdir;

static GITHUB_ENV_LOCK: Mutex<()> = Mutex::new(());

struct EnvVarGuard {
    key: &'static str,
    prev: Option<String>,
}

impl EnvVarGuard {
    fn set(key: &'static str, val: &str) -> Self {
        let prev = std::env::var(key).ok();
        // SAFETY: serialized by GITHUB_ENV_LOCK across tests in this integration binary.
        unsafe {
            std::env::set_var(key, val);
        }
        Self { key, prev }
    }
}

impl Drop for EnvVarGuard {
    fn drop(&mut self) {
        // SAFETY: serialized by GITHUB_ENV_LOCK across tests in this integration binary.
        unsafe {
            match &self.prev {
                Some(old) => std::env::set_var(self.key, old),
                None => std::env::remove_var(self.key),
            }
        }
    }
}

fn write_library_project(dir: &Path, name: &str, version: &str, class_name: &str, method: &str) {
    fs::create_dir_all(dir.join("src")).expect("create src dir");
    let manifest_yaml = format!(
        r#"configuration:
  name: {name}
  version: "{version}"
  description: "Test library {name}"
profiles:
  release:
    kind: library
    opt_level: 2
"#
    );
    fs::write(dir.join("manifest.yaml"), manifest_yaml).expect("write manifest.yaml");
    let source = format!(
        r#"public class {class_name} {{
    public static int {method}(int val) {{
        return val + 1;
    }}
}}
"#
    );
    fs::write(dir.join("src/lib.slx"), source).expect("write lib.slx");
}

fn write_app_project(dir: &Path, name: &str, deps_yaml: &str, import_pkg: &str, call_expr: &str) {
    fs::create_dir_all(dir.join("src")).expect("create app src dir");
    let manifest_yaml = format!(
        r#"configuration:
  name: {name}
  version: "0.1.0"
profiles:
  release:
    entrypoint: Main::main
    dependencies:
{deps_yaml}
"#
    );
    fs::write(dir.join("manifest.yaml"), manifest_yaml).expect("write app manifest.yaml");
    let source = format!(
        r#"import {import_pkg}.*;

public class Main {{
    public static int main() {{
        return {call_expr};
    }}
}}
"#
    );
    fs::write(dir.join("src/main.slx"), source).expect("write main.slx");
}

#[test]
fn test_path_dependency_builds_and_writes_solix_lock() {
    let temp = tempdir().expect("tempdir");
    let lib_dir = temp.path().join("local_math");
    let app_dir = temp.path().join("app_using_path");
    let pkg_dir = temp.path().join("pkg_store");
    fs::create_dir_all(&pkg_dir).expect("create pkg_dir");

    write_library_project(&lib_dir, "local_math", "0.2.0", "MathOps", "inc");
    write_app_project(
        &app_dir,
        "app_using_path",
        "      local_math:\n        path: \"../local_math\"",
        "local_math",
        "MathOps::inc(41)",
    );

    execute_build(BuildArgs {
        path: app_dir.clone(),
        platform: None,
        profile: Some("release".to_string()),
        debug: false,
        release: false,
        test: false,
        pkg_dir: Some(pkg_dir),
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
    })
    .expect("app with path dependency should build cleanly");

    assert!(
        app_dir.join("build/release/app_using_path.slxp").is_file(),
        "expected built app .slxp"
    );
    let lock = SolixLockfile::load_from_project_root(&app_dir)
        .expect("load solix.lock")
        .expect("solix.lock should be created");
    let entry = lock
        .packages
        .get("local_math")
        .expect("local_math entry in solix.lock");
    assert_eq!(entry.version, "0.2.0");
    assert_eq!(entry.path.as_deref(), Some("../local_math"));
    assert_eq!(entry.sha256.len(), 64);
}

#[test]
fn test_negative_dependency_name_mismatch_rejected() {
    let temp = tempdir().expect("tempdir");
    let lib_dir = temp.path().join("actual_lib");
    let app_dir = temp.path().join("bad_app");
    let pkg_dir = temp.path().join("pkg_store");
    fs::create_dir_all(&pkg_dir).expect("create pkg_dir");

    write_library_project(&lib_dir, "actual_lib", "0.1.0", "Ops", "inc");
    write_app_project(
        &app_dir,
        "bad_app",
        "      wrong_alias:\n        path: \"../actual_lib\"",
        "wrong_alias",
        "Ops::inc(1)",
    );

    let err = execute_build(BuildArgs {
        path: app_dir,
        platform: None,
        profile: Some("release".to_string()),
        debug: false,
        release: false,
        test: false,
        pkg_dir: Some(pkg_dir),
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
    })
    .expect_err("mismatched configuration.name must be rejected");
    assert!(
        err.to_string().contains("configuration.name"),
        "unexpected error: {err}"
    );
}

#[test]
fn test_github_prebuilt_install_lock_verification_and_update() {
    let _guard = GITHUB_ENV_LOCK.lock().expect("lock github env");
    let temp = tempdir().expect("tempdir");
    let mock_gh = temp.path().join("mock_github");
    let lib_src = temp.path().join("gh_lib_src");
    let pkg_dir_1 = temp.path().join("pkg_store_1");
    let pkg_dir_2 = temp.path().join("pkg_store_2");
    let app_dir = temp.path().join("app_gh");
    fs::create_dir_all(&pkg_dir_1).expect("pkg_dir_1");
    fs::create_dir_all(&pkg_dir_2).expect("pkg_dir_2");

    write_library_project(&lib_src, "gh_lib", "1.0.0", "GhOps", "inc");
    execute_build(BuildArgs {
        path: lib_src.clone(),
        platform: None,
        profile: Some("release".to_string()),
        debug: false,
        release: false,
        test: false,
        pkg_dir: Some(pkg_dir_1.clone()),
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
    })
    .expect("build prebuilt gh_lib");

    let release_dl_dir = mock_gh.join("acme/gh_lib/releases/download/v1.0.0");
    fs::create_dir_all(&release_dl_dir).expect("create release download dir");
    fs::copy(
        lib_src.join("build/release/gh_lib.slxp"),
        release_dl_dir.join("gh_lib-1.0.0-release.slxp"),
    )
    .expect("stage mock release asset");

    let mock_url = format!("file://{}", mock_gh.display());
    let _env = EnvVarGuard::set("SOLIX_GITHUB_BASE_URL", &mock_url);

    // 1. Unified `solix install github:acme/gh_lib@1.0.0`
    let install_code = run(Cli {
        command: Commands::Install(InstallArgs {
            subcommand: None,
            path: Some(PathBuf::from("github:acme/gh_lib@1.0.0")),
            force: false,
            profile: Some("release".to_string()),
            pkg_dir: Some(pkg_dir_1.clone()),
        }),
    })
    .expect("solix install github: should succeed");
    assert_eq!(install_code, 0);
    assert!(
        pkg_dir_1.join("gh_lib-release@1.0.0/gh_lib.slxp").is_file(),
        "expected installed gh_lib in pkg_dir_1"
    );

    // 2. App build auto-fetches GitHub dep into pkg_dir_2 and writes solix.lock
    write_app_project(
        &app_dir,
        "app_gh",
        "      gh_lib:\n        github: \"acme/gh_lib\"\n        version: \"1.0.0\"",
        "gh_lib",
        "GhOps::inc(9)",
    );
    execute_build(BuildArgs {
        path: app_dir.clone(),
        platform: None,
        profile: Some("release".to_string()),
        debug: false,
        release: false,
        test: false,
        pkg_dir: Some(pkg_dir_2.clone()),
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
    })
    .expect("app with github dep should build");

    let lock = SolixLockfile::load_from_project_root(&app_dir)
        .expect("load lock")
        .expect("solix.lock exists");
    let locked_entry = lock.packages.get("gh_lib").expect("gh_lib locked");
    assert_eq!(locked_entry.github.as_deref(), Some("acme/gh_lib"));
    assert_eq!(locked_entry.version, "1.0.0");

    // 3. Negative: tampered solix.lock SHA-256 fails build
    let mut tampered_lock = lock.clone();
    tampered_lock
        .packages
        .get_mut("gh_lib")
        .expect("gh_lib")
        .sha256 = "0".repeat(64);
    tampered_lock
        .save_to_project_root(&app_dir)
        .expect("save tampered lock");

    let mismatch_err = execute_build(BuildArgs {
        path: app_dir.clone(),
        platform: None,
        profile: Some("release".to_string()),
        debug: false,
        release: false,
        test: false,
        pkg_dir: Some(pkg_dir_2.clone()),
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
    })
    .expect_err("SHA-256 mismatch in solix.lock must fail build");
    assert!(
        mismatch_err
            .to_string()
            .contains("SHA-256 checksum mismatch"),
        "unexpected error: {mismatch_err}"
    );

    // 4. `solix update` repairs lockfile and subsequent build passes
    execute_update(UpdateArgs {
        path: app_dir.clone(),
        package: Some("gh_lib".to_string()),
        profile: "release".to_string(),
        pkg_dir: Some(pkg_dir_2.clone()),
    })
    .expect("solix update should refresh lockfile");

    let refreshed = SolixLockfile::load_from_project_root(&app_dir)
        .expect("load refreshed")
        .expect("lock exists");
    assert_eq!(refreshed.packages["gh_lib"].sha256, locked_entry.sha256);
}

#[test]
fn test_github_source_tarball_fallback_builds_and_installs() {
    let _guard = GITHUB_ENV_LOCK.lock().expect("lock github env");
    let temp = tempdir().expect("tempdir");
    let mock_gh = temp.path().join("mock_github_src");
    let src_root = temp.path().join("src_tar_staging");
    let pkg_dir = temp.path().join("pkg_root/packages");
    fs::create_dir_all(&pkg_dir).expect("create pkg_dir");

    let repo_dir = src_root.join("src_lib-1.0.0");
    write_library_project(&repo_dir, "src_lib", "1.0.0", "SrcOps", "inc");

    let archive_dir = mock_gh.join("acme/src_lib/archive/refs/tags");
    fs::create_dir_all(&archive_dir).expect("create archive dir");
    let tar_path = archive_dir.join("v1.0.0.tar.gz");
    let tar_status = Command::new("tar")
        .arg("-czf")
        .arg(&tar_path)
        .arg("-C")
        .arg(&src_root)
        .arg("src_lib-1.0.0")
        .status()
        .expect("run tar");
    assert!(tar_status.success(), "tarball creation failed");

    let latest_dir = mock_gh.join("repos/acme/src_lib/releases");
    fs::create_dir_all(&latest_dir).expect("create latest dir");
    fs::write(latest_dir.join("latest.json"), r#"{"tag_name":"v1.0.0"}"#)
        .expect("write latest.json");

    let mock_url = format!("file://{}", mock_gh.display());
    let _env = EnvVarGuard::set("SOLIX_GITHUB_BASE_URL", &mock_url);

    let code = run(Cli {
        command: Commands::Install(InstallArgs {
            subcommand: None,
            path: Some(PathBuf::from("github:acme/src_lib")),
            force: false,
            profile: Some("release".to_string()),
            pkg_dir: Some(pkg_dir.clone()),
        }),
    })
    .expect("github source tarball fallback install should succeed");
    assert_eq!(code, 0);
    assert!(
        pkg_dir.join("src_lib-release@1.0.0/src_lib.slxp").is_file(),
        "expected built src_lib.slxp in store"
    );
}

#[test]
fn test_new_ci_scaffolds_release_workflow_and_manifest_rejects_dual_source() {
    let temp = tempdir().expect("tempdir");
    let proj_dir = temp.path().join("ci_pkg");
    let code = run(Cli {
        command: Commands::New(NewArgs {
            subcommand: None,
            path: Some(proj_dir.clone()),
            name: Some("ci_pkg".to_string()),
            version: "0.1.0".to_string(),
            description: "CI test package".to_string(),
            license: "Apache-2.0".to_string(),
            authors: vec![],
            main: "Main::main".to_string(),
            test: "TestRunner::test".to_string(),
            lib: true,
            native: None,
            no_native: true,
            no_std: true,
            deps: vec![],
            ci: true,
            force: false,
        }),
    })
    .expect("solix new --ci should succeed");
    assert_eq!(code, 0);
    let workflow_path = proj_dir.join(".github/workflows/release.yml");
    assert!(workflow_path.is_file(), "release.yml should be created");
    let workflow_text = fs::read_to_string(&workflow_path).expect("read release.yml");
    assert!(
        workflow_text.contains("reusable-package-release.yml@"),
        "workflow should reference reusable release workflow: {workflow_text}"
    );

    let dual_source_yaml = r#"configuration:
  name: bad_dual
  version: "0.1.0"
profiles:
  release:
    entrypoint: Main::main
    dependencies:
      helper:
        github: "acme/helper"
        path: "../helper"
"#;
    assert!(
        ProjectManifest::from_yaml_str(dual_source_yaml).is_err(),
        "dependency specifying both github and path must be rejected"
    );
}
