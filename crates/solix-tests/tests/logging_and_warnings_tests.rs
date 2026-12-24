//! Integration tests for structured `LogLevel`/`LogOutput` logging (console & file)
//! and non-fatal `W01xx`–`W04xx` warning diagnostics (excluding `shadowed_variable`
//! and attribute-specific warnings).

use solix_common::project::ProjectManifest;
use solix_common::{LogFormat, LogLevel, LogOutput};
use solix_compilation::BuildProfile;
use solix_compilation::CompilationContext::{CompilationContext, CompilationOptions};
use solix_compilation::pipeline::CompilationPipeline;
use solix_toolchain::logging::{resolve_log_config, with_log_sink};
use std::fs;
use tempfile::TempDir;

fn compile_and_collect_warnings(source: &str, profile: BuildProfile) -> Vec<String> {
    let options = CompilationOptions::new()
        .with_source("main.slx", source)
        .with_profile(profile);
    let mut context = CompilationContext::new(options);
    let _ = CompilationPipeline::for_profile(profile).execute(&mut context);
    context
        .warnings
        .iter()
        .map(|loc_warn| loc_warn.warning.error_code().to_string())
        .collect()
}

#[test]
fn test_negative_no_shadowed_variable_warning() {
    let source = r#"
package demo;
public int32 main() {
    int32 value = 1;
    if (value > 0) {
        int32 value = 2;
        if (value == 2) {
            return value;
        }
    }
    return value;
}
"#;
    let codes = compile_and_collect_warnings(source, BuildProfile::Debug);
    assert!(
        !codes.iter().any(|code| code == "W0200"),
        "shadowed_variable (W0200) must not exist, got {codes:?}"
    );
}

#[test]
fn test_positive_unused_and_dead_code_warnings() {
    let source = r#"
package demo;

public class Sample {
    private int32 unused_fld = 1;
    private int32 _ignored_fld = 2;

    private void unused_fn() {}

    public int32 compute(int32 used, int32 unused_param, int32 _ignored_param) {
        int32 never_read = 5;
        int32 _ok_unused = 6;
        return used;
        int32 unreachable_val = 7;
    }
}

public int32 main() {
    Sample sample = new Sample();
    sample.compute(1, 2, 3);
    return 0;
}
"#;
    let codes = compile_and_collect_warnings(source, BuildProfile::Debug);
    assert!(
        codes.contains(&"W0100".to_string()),
        "expected W0100 in {codes:?}"
    );
    assert!(
        codes.contains(&"W0101".to_string()),
        "expected W0101 in {codes:?}"
    );
    assert!(
        codes.contains(&"W0103".to_string()),
        "expected W0103 in {codes:?}"
    );
    assert!(
        codes.contains(&"W0104".to_string()),
        "expected W0104 in {codes:?}"
    );
    assert!(
        codes.contains(&"W0105".to_string()),
        "expected W0105 in {codes:?}"
    );
    assert!(
        codes.contains(&"W0106".to_string()),
        "expected W0106 in {codes:?}"
    );
}

#[test]
fn test_positive_correctness_warnings() {
    let source = r#"
package demo;

public class Base {
    public virtual void act() {}
}

public class Child extends Base {
    public void act() {}
}

public int32 main() {
    int32 num = 10;
    num = num;
    if (true) {
        num = (int32)num;
    }
    float64 ratio = 5 / 2;
    try {
        num = num + 1;
    } catch (Exception err) {
    } catch (RuntimeException sub_err) {
    }
    if (ratio > 0.0) {
        return num;
    }
    return num;
}
"#;
    let codes = compile_and_collect_warnings(source, BuildProfile::Debug);
    assert!(
        codes.contains(&"W0201".to_string()),
        "expected W0201 in {codes:?}"
    );
    assert!(
        codes.contains(&"W0202".to_string()),
        "expected W0202 in {codes:?}"
    );
    assert!(
        codes.contains(&"W0203".to_string()),
        "expected W0203 in {codes:?}"
    );
    assert!(
        codes.contains(&"W0205".to_string()),
        "expected W0205 in {codes:?}"
    );
    assert!(
        codes.contains(&"W0207".to_string()),
        "expected W0207 in {codes:?}"
    );
    assert!(
        codes.contains(&"W0208".to_string()),
        "expected W0208 in {codes:?}"
    );
    assert!(
        codes.contains(&"W0209".to_string()),
        "expected W0209 in {codes:?}"
    );
}

#[test]
fn test_positive_performance_and_lifecycle_warnings() {
    let source = r#"
package demo;

public class NodeA {
    public NodeB next;
}

public class NodeB {
    public NodeA back;
}

public class AcyclicWeak {
    public weak NodeA target;
}

public class EmptyDtor {
    ~EmptyDtor() {}
}

public class ThrowingDtor {
    ~ThrowingDtor() {
        throw new RuntimeException("boom");
    }
}

public class Config {
    public static int32 helper() { return 42; }
    public static int32 HEAVY = Config::helper();
    public static NodeA CACHE = null;
}

public class Base {
    public virtual void step() {}
}

public class L1 extends Base {}
public class L2 extends L1 {}
public class L3 extends L2 {}
public class L4 extends L3 {}
public class L5 extends L4 {}
public class L6 extends L5 {}
public class L7 extends L6 {}

public int32 fact(int32 count) {
    if (count <= 1) {
        return 1;
    }
    return count * fact(count - 1);
}

public int32 many_params(int32 p1, int32 p2, int32 p3, int32 p4, int32 p5, int32 p6, int32 p7, int32 p8, int32 p9) {
    return p1 + p2 + p3 + p4 + p5 + p6 + p7 + p8 + p9;
}

public int32 main() {
    string acc = "";
    Base runner = new Base();
    for (int32 idx = 0; idx < 3; idx = idx + 1) {
        acc = acc + "x";
        NodeA temp = new NodeA();
        runner.step();
    }
    try {
        for (int32 inner = 0; inner < 2; inner = inner + 1) {
        }
    } catch (Exception err) {
        int32 ignored_code = 1;
    }
    int32 res = fact(4) + many_params(1, 2, 3, 4, 5, 6, 7, 8, 9) + Config::HEAVY;
    if (acc == "") {
        return 0;
    }
    return res;
}
"#;
    let codes = compile_and_collect_warnings(source, BuildProfile::Debug);
    assert!(
        codes.contains(&"W0300".to_string()),
        "expected W0300 in {codes:?}"
    );
    assert!(
        codes.contains(&"W0301".to_string()),
        "expected W0301 in {codes:?}"
    );
    assert!(
        codes.contains(&"W0302".to_string()),
        "expected W0302 in {codes:?}"
    );
    assert!(
        codes.contains(&"W0307".to_string()),
        "expected W0307 in {codes:?}"
    );
    assert!(
        codes.contains(&"W0310".to_string()),
        "expected W0310 in {codes:?}"
    );
    assert!(
        codes.contains(&"W0312".to_string()),
        "expected W0312 in {codes:?}"
    );
    assert!(
        codes.contains(&"W0313".to_string()),
        "expected W0313 in {codes:?}"
    );
    assert!(
        codes.contains(&"W0314".to_string()),
        "expected W0314 in {codes:?}"
    );
    assert!(
        codes.contains(&"W0400".to_string()),
        "expected W0400 in {codes:?}"
    );
    assert!(
        codes.contains(&"W0401".to_string()),
        "expected W0401 in {codes:?}"
    );
    assert!(
        codes.contains(&"W0404".to_string()),
        "expected W0404 in {codes:?}"
    );
    assert!(
        codes.contains(&"W0405".to_string()),
        "expected W0405 in {codes:?}"
    );
    assert!(
        codes.contains(&"W0406".to_string()),
        "expected W0406 in {codes:?}"
    );
    assert!(
        codes.contains(&"W0409".to_string()),
        "expected W0409 in {codes:?}"
    );
}

#[test]
fn test_positive_deny_warnings_fails_compilation() {
    let source = r#"
package demo;
public int32 main() {
    int32 unused_val = 99;
    return 0;
}
"#;
    let options = CompilationOptions::new()
        .with_source("main.slx", source)
        .with_profile(BuildProfile::Debug)
        .with_deny_warnings(true);
    let mut context = CompilationContext::new(options);
    let err = CompilationPipeline::for_profile(BuildProfile::Debug)
        .execute(&mut context)
        .expect_err("deny_warnings must fail compilation");
    assert!(
        err.iter().any(|diag| diag.error_code() == "W0100"),
        "expected denied W0100 diagnostic, got {err:?}"
    );
}

#[test]
fn test_positive_log_output_file_and_level_filtering() {
    let temp = TempDir::new().expect("temp dir");
    let info_log = temp.path().join("logs").join("info.log");
    let debug_log = temp.path().join("logs").join("debug.log");
    let trace_log = temp.path().join("logs").join("trace.log");
    let err_log = temp.path().join("logs").join("error.log");

    let source = r#"
package demo;
public class Boxed {
    public int32 value = 1;
}
public int32 main() {
    Boxed item = new Boxed();
    return item.value;
}
"#;

    let run_with_log = |level: LogLevel, path: &std::path::Path| {
        let output = LogOutput::File(path.to_path_buf());
        with_log_sink(level, &output, LogFormat::Text, || {
            let options = CompilationOptions::new()
                .with_source("main.slx", source)
                .with_profile(BuildProfile::Debug)
                .with_log_level(level)
                .with_log_output(output.clone())
                .with_log_format(LogFormat::Text);
            let mut context = CompilationContext::new(options);
            CompilationPipeline::for_profile(BuildProfile::Debug)
                .execute(&mut context)
                .expect("should compile");
        })
        .expect("log sink");
        fs::read_to_string(path).unwrap_or_default()
    };

    let info_text = run_with_log(LogLevel::Info, &info_log);
    assert!(
        info_text.contains("[INFO]"),
        "expected [INFO] in:\n{info_text}"
    );
    assert!(
        info_text.contains("compilation summary"),
        "expected compilation summary in:\n{info_text}"
    );
    assert!(
        !info_text.contains("[DEBUG]"),
        "did not expect [DEBUG] at info level:\n{info_text}"
    );

    let debug_text = run_with_log(LogLevel::Debug, &debug_log);
    assert!(
        debug_text.contains("[DEBUG]"),
        "expected [DEBUG] in:\n{debug_text}"
    );
    assert!(
        debug_text.contains("class layout"),
        "expected class layout in:\n{debug_text}"
    );
    assert!(
        debug_text.contains("binary size breakdown"),
        "expected binary size breakdown in:\n{debug_text}"
    );

    let trace_text = run_with_log(LogLevel::Trace, &trace_log);
    assert!(
        trace_text.contains("[TRACE]"),
        "expected [TRACE] in:\n{trace_text}"
    );
    assert!(
        trace_text.contains("phase entered"),
        "expected phase entered in:\n{trace_text}"
    );

    let err_text = run_with_log(LogLevel::Error, &err_log);
    assert!(
        !err_text.contains("[INFO]") && !err_text.contains("[DEBUG]"),
        "error level must suppress info/debug logs, got:\n{err_text}"
    );

    // JSON log export produces a valid structured comparison report with build, summary, phases, and events.
    let json_log = temp.path().join("logs").join("debug.json");
    let json_output = LogOutput::File(json_log.clone());
    with_log_sink(LogLevel::Debug, &json_output, LogFormat::Json, || {
        let options = CompilationOptions::new()
            .with_source("main.slx", source)
            .with_profile(BuildProfile::Debug)
            .with_log_level(LogLevel::Debug)
            .with_log_output(json_output.clone())
            .with_log_format(LogFormat::Json);
        let mut context = CompilationContext::new(options);
        CompilationPipeline::for_profile(BuildProfile::Debug)
            .execute(&mut context)
            .expect("should compile");
    })
    .expect("json log sink");
    let json_text = fs::read_to_string(&json_log).expect("read json log");
    assert!(
        json_text.trim_start().starts_with('{') && json_text.trim_end().ends_with('}'),
        "expected JSON object in:\n{json_text}"
    );
    assert!(
        json_text.contains("\"log_level\": \"debug\""),
        "missing log_level in:\n{json_text}"
    );
    assert!(
        json_text.contains("\"build\": {"),
        "missing build object in:\n{json_text}"
    );
    assert!(
        json_text.contains("\"summary\": {"),
        "missing summary object in:\n{json_text}"
    );
    assert!(
        json_text.contains("\"name\": \"Lexical Analysis\"")
            && json_text.contains("\"duration_us\":"),
        "expected full phase name and duration_us in:\n{json_text}"
    );
    assert!(
        json_text.contains("\"events\": ["),
        "expected events array in:\n{json_text}"
    );
}

#[test]
fn test_positive_manifest_log_level_and_output_config() {
    let yaml = r#"
manifest_version: 1
configuration:
  name: logged_app
  version: 0.1.0
profiles:
  release:
    entrypoint: Main::main
    log_level: debug
    log_output: logs/release.log
    deny_warnings: true
  debug:
    entrypoint: Main::main
    log_level: info
    log_file: console
"#;
    let manifest = ProjectManifest::from_yaml_str(yaml).expect("parse manifest");
    let release = manifest
        .resolve_profile("release")
        .expect("release profile");
    assert_eq!(release.log_level, LogLevel::Debug);
    assert_eq!(
        release.log_output,
        LogOutput::File(std::path::PathBuf::from("logs/release.log"))
    );
    assert!(release.deny_warnings);

    let debug = manifest.resolve_profile("debug").expect("debug profile");
    assert_eq!(debug.log_level, LogLevel::Info);
    assert_eq!(debug.log_output, LogOutput::Console);

    // CLI override takes precedence over manifest settings.
    let (lvl, out, fmt) = resolve_log_config(
        Some("trace"),
        Some(std::path::Path::new("cli.json")),
        None,
        Some(release.log_level),
        Some(&release.log_output),
        Some(release.log_format),
    )
    .expect("resolve config");
    assert_eq!(lvl, LogLevel::Trace);
    assert_eq!(out, LogOutput::File(std::path::PathBuf::from("cli.json")));
    // Explicit manifest log_format takes precedence unless CLI overrides it; verify CLI json override:
    let (_, _, cli_fmt) = resolve_log_config(
        Some("info"),
        Some(std::path::Path::new("cli.log")),
        Some("json"),
        Some(release.log_level),
        Some(&release.log_output),
        None,
    )
    .expect("resolve cli format");
    assert_eq!(fmt, LogFormat::Json);
    assert_eq!(cli_fmt, LogFormat::Json);
    let (_, _, inferred_fmt) = resolve_log_config(
        Some("info"),
        Some(std::path::Path::new("compare.json")),
        None,
        Some(release.log_level),
        Some(&release.log_output),
        None,
    )
    .expect("resolve inferred format");
    assert_eq!(inferred_fmt, LogFormat::Json);
}

#[test]
fn test_positive_implicit_narrowing_warns_w0503_and_string_char_array_converts() {
    let source = r#"
package demo;

@Suppress(["W0503"])
public int32 suppressed_narrow(int64 big) {
    int32 val = big;
    return val;
}

public int32 main() {
    int64 wide = 42L;
    int32 narrow = wide;
    float64 dbl = 3.5;
    int32 trunc = dbl;
    int32 explicit_cast = (int32)dbl;
    string text = "hi";
    char[] chars = text;
    string back = chars;
    if (back != "") {
        return narrow + trunc + explicit_cast + suppressed_narrow(1L);
    }
    return 0;
}
"#;
    let options = CompilationOptions::new()
        .with_source("main.slx", source)
        .with_profile(BuildProfile::Debug);
    let mut context = CompilationContext::new(options);
    CompilationPipeline::for_profile(BuildProfile::Debug)
        .execute(&mut context)
        .expect("implicit narrowing and string<->char[] should compile");

    let w0503_count = context
        .warnings
        .iter()
        .filter(|loc| loc.warning.error_code() == "W0503")
        .count();
    assert_eq!(
        w0503_count, 2,
        "expected exactly 2 unsuppressed W0503 warnings (narrow + trunc), got {:?}",
        context.warnings
    );

    // Non-numeric mismatch must still fail compilation.
    let bad_src = r#"
package demo;
public int32 main() {
    int32 nope = "hello";
    return nope;
}
"#;
    let bad_opts = CompilationOptions::new()
        .with_source("bad.slx", bad_src)
        .with_profile(BuildProfile::Debug);
    let mut bad_ctx = CompilationContext::new(bad_opts);
    assert!(
        CompilationPipeline::for_profile(BuildProfile::Debug)
            .execute(&mut bad_ctx)
            .is_err(),
        "string -> int32 must still fail"
    );
}
