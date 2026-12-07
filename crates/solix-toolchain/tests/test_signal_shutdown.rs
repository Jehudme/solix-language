//! End-to-end OS signal shutdown tests (`SIGINT` / `SIGTERM` -> Stage 1 -> Stage 2) for `solix run` (#479).

#![cfg(unix)]

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn create_temp_script(
    dir: &tempfile::TempDir,
    file_name: &str,
    content: &str,
) -> std::path::PathBuf {
    let path = dir.path().join(file_name);
    std::fs::write(&path, content).expect("write test solix script");
    path
}

fn send_unix_signal(pid: u32, signal_name: &str) {
    let status = Command::new("kill")
        .arg(format!("-{signal_name}"))
        .arg(pid.to_string())
        .status()
        .expect("invoke kill");
    assert!(status.success(), "kill -{signal_name} {pid} failed");
}

#[test]
fn test_sigint_triggers_stage1_clean_catch_and_exit() {
    let temp_dir = tempfile::tempdir().expect("tempdir");
    let script_path = create_temp_script(
        &temp_dir,
        "sigint_clean.slx",
        r#"
public class Main {
    public static native void println(string text);

    public static int32 main() {
        Main::println("READY_FOR_SIGINT");
        try {
            while (true) {
                Thread::sleep(50L);
            }
        } catch (ThreadInterruptedException err) {
            Main::println("STAGE1_CLEANUP_DONE");
        }
        return 0;
    }
}
"#,
    );

    let mut child = Command::new(env!("CARGO_BIN_EXE_solix"))
        .arg("run")
        .arg("source")
        .arg(&script_path)
        .arg("--thread-stop-timeout-ms")
        .arg("2000")
        .arg("--thread-stop-budget")
        .arg("10000")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn solix run");

    let stdout_pipe = child.stdout.take().expect("stdout pipe");
    let mut reader = BufReader::new(stdout_pipe);
    let mut lines = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut saw_ready = false;

    while Instant::now() < deadline {
        let mut line = String::new();
        let bytes = reader.read_line(&mut line).expect("read stdout line");
        if bytes == 0 {
            break;
        }
        let trimmed = line.trim().to_string();
        let is_ready = trimmed.contains("READY_FOR_SIGINT");
        lines.push(trimmed);
        if is_ready && !saw_ready {
            saw_ready = true;
            send_unix_signal(child.id(), "INT");
        }
    }

    let status = child.wait().expect("wait for solix run");
    assert!(saw_ready, "did not observe READY_FOR_SIGINT in {lines:?}");
    assert!(
        lines
            .iter()
            .any(|entry| entry.contains("STAGE1_CLEANUP_DONE")),
        "expected STAGE1_CLEANUP_DONE in {lines:?}"
    );
    assert!(
        status.success(),
        "expected clean exit after Stage 1 cleanup, got {status:?}"
    );
}

#[test]
fn test_sigterm_escalates_to_stage2_abort_when_catch_hangs() {
    let temp_dir = tempfile::tempdir().expect("tempdir");
    let script_path = create_temp_script(
        &temp_dir,
        "sigterm_escalate.slx",
        r#"
public class Main {
    public static native void println(string text);

    public static int32 main() {
        Main::println("READY_FOR_SIGTERM");
        try {
            while (true) {
                Thread::sleep(50L);
            }
        } catch (ThreadInterruptedException err) {
            Main::println("STAGE1_CAUGHT_NOW_HANGING");
            Thread::sleep(10000L);
        }
        return 0;
    }
}
"#,
    );

    let mut child = Command::new(env!("CARGO_BIN_EXE_solix"))
        .arg("run")
        .arg("source")
        .arg(&script_path)
        .arg("--thread-stop-timeout-ms")
        .arg("200")
        .arg("--thread-stop-budget")
        .arg("50000000")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn solix run");

    let stdout_pipe = child.stdout.take().expect("stdout pipe");
    let mut reader = BufReader::new(stdout_pipe);
    let mut lines = Vec::new();
    let start_time = Instant::now();
    let deadline = start_time + Duration::from_secs(10);
    let mut saw_ready = false;

    while Instant::now() < deadline {
        let mut line = String::new();
        let bytes = reader.read_line(&mut line).expect("read stdout line");
        if bytes == 0 {
            break;
        }
        let trimmed = line.trim().to_string();
        let is_ready = trimmed.contains("READY_FOR_SIGTERM");
        lines.push(trimmed);
        if is_ready && !saw_ready {
            saw_ready = true;
            send_unix_signal(child.id(), "TERM");
        }
    }

    let status = child.wait().expect("wait for solix run");
    let elapsed = start_time.elapsed();
    assert!(saw_ready, "did not observe READY_FOR_SIGTERM in {lines:?}");
    assert!(
        lines
            .iter()
            .any(|entry| entry.contains("STAGE1_CAUGHT_NOW_HANGING")),
        "expected STAGE1_CAUGHT_NOW_HANGING in {lines:?}"
    );
    assert!(
        elapsed < Duration::from_secs(5),
        "Stage 2 wall-clock fallback took too long: {elapsed:?}"
    );
    assert!(
        !status.success(),
        "expected non-zero exit after Stage 2 ThreadAbortError, got {status:?}"
    );
}
