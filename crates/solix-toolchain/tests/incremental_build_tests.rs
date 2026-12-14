//! Integration tests for incremental build fingerprinting and `solix build --force` (#511).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, SystemTime};
use tempfile::tempdir;

fn solix_binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_solix"))
}

fn write_sample_project(dir: &Path) {
    fs::create_dir_all(dir.join("src")).expect("create src");
    fs::write(
        dir.join("manifest.yaml"),
        r#"configuration:
  name: inc_app
  version: "0.1.0"
profiles:
  release:
    entrypoint: Main::main
"#,
    )
    .expect("write manifest.yaml");
    fs::write(
        dir.join("src/main.slx"),
        r#"public class Main {
    public static int main() {
        return 0;
    }
}
"#,
    )
    .expect("write main.slx");
}

fn run_build(project_dir: &Path, force: bool) -> (bool, String) {
    let mut cmd = Command::new(solix_binary());
    cmd.arg("build").arg(project_dir).arg("--release");
    if force {
        cmd.arg("--force");
    }
    let output = cmd.output().expect("execute solix build");
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    (output.status.success(), format!("{stdout}\n{stderr}"))
}

fn file_mtime(path: &Path) -> SystemTime {
    fs::metadata(path)
        .expect("stat file")
        .modified()
        .expect("modified time")
}

#[test]
fn test_incremental_build_skips_when_unchanged_and_rebuilds_on_changes_or_force() {
    let temp = tempdir().expect("tempdir");
    let proj = temp.path().join("inc_app");
    write_sample_project(&proj);

    let out_slxp = proj.join("build/release/inc_app.slxp");
    let fp_file = proj.join("build/release/.build_fingerprint.json");

    // 1. Initial build produces .slxp and .build_fingerprint.json
    let (ok1, out1) = run_build(&proj, false);
    assert!(ok1, "initial build failed: {out1}");
    assert!(out_slxp.is_file(), "expected output .slxp");
    assert!(fp_file.is_file(), "expected .build_fingerprint.json");
    let mtime1 = file_mtime(&out_slxp);

    // 2. Second build with no changes prints "Up to date" and keeps mtime identical
    thread::sleep(Duration::from_millis(30));
    let (ok2, out2) = run_build(&proj, false);
    assert!(ok2, "second build failed: {out2}");
    assert!(
        out2.contains("Up to date"),
        "expected 'Up to date' on unchanged rebuild, got:\n{out2}"
    );
    assert_eq!(
        file_mtime(&out_slxp),
        mtime1,
        "output .slxp must not be rewritten"
    );

    // 3. `--force` bypasses fingerprint cache and rebuilds
    thread::sleep(Duration::from_millis(30));
    let (ok_force, out_force) = run_build(&proj, true);
    assert!(ok_force, "forced build failed: {out_force}");
    assert!(
        !out_force.contains("Up to date"),
        "forced build must not skip"
    );
    let mtime_force = file_mtime(&out_slxp);
    assert!(mtime_force > mtime1, "forced build should rewrite .slxp");

    // 4. Editing src/main.slx triggers rebuild
    thread::sleep(Duration::from_millis(30));
    fs::write(
        proj.join("src/main.slx"),
        r#"public class Main {
    public static int main() {
        return 42;
    }
}
"#,
    )
    .expect("update main.slx");
    let (ok_src, out_src) = run_build(&proj, false);
    assert!(ok_src, "rebuild after source edit failed: {out_src}");
    assert!(!out_src.contains("Up to date"));
    let mtime_src = file_mtime(&out_slxp);
    assert!(
        mtime_src > mtime_force,
        "source edit should trigger rebuild"
    );

    // 5. Editing manifest.yaml triggers rebuild
    thread::sleep(Duration::from_millis(30));
    fs::write(
        proj.join("manifest.yaml"),
        r#"configuration:
  name: inc_app
  version: "0.1.1"
profiles:
  release:
    entrypoint: Main::main
"#,
    )
    .expect("update manifest.yaml");
    let (ok_man, out_man) = run_build(&proj, false);
    assert!(ok_man, "rebuild after manifest edit failed: {out_man}");
    assert!(!out_man.contains("Up to date"));
    let mtime_man = file_mtime(&out_slxp);
    assert!(
        mtime_man > mtime_src,
        "manifest edit should trigger rebuild"
    );

    // 6. Editing solix.lock triggers rebuild
    thread::sleep(Duration::from_millis(30));
    fs::write(proj.join("solix.lock"), "version = 1\n").expect("write solix.lock");
    let (ok_lock, out_lock) = run_build(&proj, false);
    assert!(ok_lock, "rebuild after lockfile edit failed: {out_lock}");
    assert!(!out_lock.contains("Up to date"));
    assert!(
        file_mtime(&out_slxp) > mtime_man,
        "lockfile edit should trigger rebuild"
    );

    // 7. Deleting output .slxp triggers rebuild
    fs::remove_file(&out_slxp).expect("delete output .slxp");
    let (ok_del, out_del) = run_build(&proj, false);
    assert!(ok_del, "rebuild after deleting .slxp failed: {out_del}");
    assert!(!out_del.contains("Up to date"));
    assert!(out_slxp.is_file(), "deleted .slxp should be recreated");
}
