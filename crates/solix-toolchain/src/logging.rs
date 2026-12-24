//! Zero-dependency `tracing` subscriber routing compiler and runtime logs to console or file.

#![forbid(unsafe_code)]

use solix_common::{LogLevel, LogOutput};
use std::collections::HashMap;
use std::fmt::{self, Write as FmtWrite};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, IsTerminal, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Metadata, Subscriber};

static NEXT_SPAN_ID: AtomicU64 = AtomicU64::new(1);
static ACTIVE_REPORT: OnceLock<Arc<Mutex<ConsoleReport>>> = OnceLock::new();

#[derive(Default)]
struct ConsoleReport {
    color: bool,
    debug_lines: Vec<String>,
    build_line: Option<String>,
    phase_timings: Vec<(String, String)>,
    extra_info: Vec<String>,
    summary_line: Option<String>,
}

enum LogSink {
    Console {
        color: bool,
        grouped: bool,
        report: Arc<Mutex<ConsoleReport>>,
    },
    File(Mutex<BufWriter<File>>),
}

impl LogSink {
    fn open(level: LogLevel, output: &LogOutput) -> io::Result<Self> {
        match output {
            LogOutput::Console => {
                let color = io::stderr().is_terminal();
                let report = ACTIVE_REPORT
                    .get_or_init(|| Arc::new(Mutex::new(ConsoleReport::default())))
                    .clone();
                if let Ok(mut state) = report.lock() {
                    state.color = color;
                }
                Ok(Self::Console {
                    color,
                    // Buffer Debug + Info into a clean trailing Report section; keep Trace live.
                    grouped: level != LogLevel::Trace,
                    report,
                })
            }
            LogOutput::File(path) => {
                if let Some(parent) = path.parent()
                    && !parent.as_os_str().is_empty()
                {
                    fs::create_dir_all(parent)?;
                }
                let file = OpenOptions::new().create(true).append(true).open(path)?;
                Ok(Self::File(Mutex::new(BufWriter::new(file))))
            }
        }
    }

    fn is_console(&self) -> bool {
        matches!(self, Self::Console { .. })
    }

    fn write_raw(&self, text: &str) {
        match self {
            Self::Console { .. } => {
                let stderr = io::stderr();
                let mut handle = stderr.lock();
                let _ = handle.write_all(text.as_bytes());
                let _ = handle.flush();
            }
            Self::File(mutex) => {
                if let Ok(mut writer) = mutex.lock() {
                    let _ = writer.write_all(text.as_bytes());
                    let _ = writer.flush();
                }
            }
        }
    }

    fn write_line(&self, line: &str) {
        let mut owned = String::with_capacity(line.len() + 1);
        owned.push_str(line);
        owned.push('\n');
        self.write_raw(&owned);
    }
}

/// Structured `tracing::Subscriber` filtered by [`LogLevel`] writing to [`LogOutput`].
pub struct SolixLogSubscriber {
    level: LogLevel,
    sink: Arc<LogSink>,
}

impl SolixLogSubscriber {
    /// Creates a new subscriber writing events up to `level` into `output`.
    ///
    /// # Errors
    /// Returns an `io::Error` if opening the configured log file fails.
    pub fn new(level: LogLevel, output: &LogOutput) -> io::Result<Self> {
        Ok(Self {
            level,
            sink: Arc::new(LogSink::open(level, output)?),
        })
    }

    fn level_rank(level: &Level) -> u8 {
        match *level {
            Level::ERROR => LogLevel::Error as u8,
            Level::WARN => LogLevel::Warn as u8,
            Level::INFO => LogLevel::Info as u8,
            Level::DEBUG => LogLevel::Debug as u8,
            Level::TRACE => LogLevel::Trace as u8,
        }
    }
}

struct LineFieldVisitor {
    message: String,
    fields: Vec<(String, String)>,
}

impl LineFieldVisitor {
    fn new() -> Self {
        Self {
            message: String::new(),
            fields: Vec::new(),
        }
    }

    fn as_map(&self) -> HashMap<&str, &str> {
        self.fields
            .iter()
            .map(|(name, val)| (name.as_str(), val.as_str()))
            .collect()
    }
}

impl Visit for LineFieldVisitor {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        if field.name() == "message" {
            let _ = write!(&mut self.message, "{value:?}");
        } else {
            self.fields
                .push((field.name().to_string(), format!("{value:?}")));
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message.push_str(value);
        } else {
            self.fields
                .push((field.name().to_string(), value.to_string()));
        }
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.fields
            .push((field.name().to_string(), value.to_string()));
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.fields
            .push((field.name().to_string(), value.to_string()));
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.fields
            .push((field.name().to_string(), value.to_string()));
    }
}

fn short_target(target: &str) -> &str {
    match target {
        "solix_compilation::pipeline" => "",
        "solix_compilation::phases::optimizer::ast_inliner" => "inliner",
        "solix_compilation::phases::optimizer::bytecode_optimizer" => "optimizer",
        "solix_compilation::phases::emitter::reachability" => "linker",
        "solix_runtime::vm::engine" => "vm",
        other => other.rsplit("::").next().unwrap_or(other),
    }
}

fn short_phase(name: &str) -> &str {
    match name {
        "Dependency Resolution" => "deps",
        "Lexical Analysis" => "lex",
        "Syntax Parsing" => "parse",
        "Semantic Analysis & Type Binding" => "bind",
        "AST Function & Method Inliner" => "inline",
        "Bytecode Emission" => "emit",
        "Bytecode Peephole & Superinstruction Optimizer" => "opt",
        other => other,
    }
}

fn format_duration_us(raw: &str) -> String {
    match raw.parse::<u64>() {
        Ok(micros) if micros >= 1000 => format!("{:.1} ms", micros as f64 / 1000.0),
        Ok(micros) => format!("{micros} µs"),
        Err(_) => raw.to_string(),
    }
}

fn format_bytes(raw: &str) -> String {
    match raw.parse::<u64>() {
        Ok(bytes) if bytes >= 1024 * 1024 => format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0)),
        Ok(bytes) if bytes >= 1024 => format!("{:.2} KB", bytes as f64 / 1024.0),
        Ok(bytes) => format!("{bytes} B"),
        Err(_) => raw.to_string(),
    }
}

fn report_header(color: bool) -> String {
    const TOTAL_WIDTH: usize = 64;
    let prefix = "── Report ";
    let fill_len = TOTAL_WIDTH.saturating_sub(prefix.chars().count());
    let rule: String = std::iter::repeat_n('─', fill_len).collect();
    if color {
        format!("\x1b[1;36m{prefix}\x1b[2m{rule}\x1b[0m")
    } else {
        format!("{prefix}{rule}")
    }
}

fn paint_trace_tag(level: &Level, color: bool) -> String {
    let label = match *level {
        Level::ERROR => "error",
        Level::WARN => " warn",
        Level::INFO => " info",
        Level::DEBUG => "debug",
        Level::TRACE => "trace",
    };
    if !color {
        return label.to_string();
    }
    let code = match *level {
        Level::ERROR => "1;31",
        Level::WARN => "1;33",
        Level::INFO => "1;36",
        Level::DEBUG => "1;34",
        Level::TRACE => "2;37",
    };
    format!("\x1b[{code}m{label}\x1b[0m")
}

fn format_summary_line(map: &HashMap<&str, &str>, color: bool) -> String {
    let status = map.get("status").copied().unwrap_or("ok");
    let total_ms = map.get("total_ms").copied().unwrap_or("0");
    let warnings = map.get("warnings").copied().unwrap_or("0");
    let errors = map.get("errors").copied().unwrap_or("0");
    if status == "ok" {
        let classes = map.get("classes").copied().unwrap_or("0");
        let functions = map.get("functions").copied().unwrap_or("0");
        let size = map
            .get("binary_bytes")
            .map_or_else(|| "0 B".to_string(), |raw| format_bytes(raw));
        let mark = if color {
            "\x1b[1;32m✓ ok\x1b[0m"
        } else {
            "✓ ok"
        };
        return format!(
            "{mark}     {total_ms} ms · {classes} classes · {functions} funcs · {size} · {errors} errors · {warnings} warnings"
        );
    }
    let mark = if color {
        "\x1b[1;31m✗ fail\x1b[0m"
    } else {
        "✗ fail"
    };
    format!("{mark}   {total_ms} ms · {errors} errors · {warnings} warnings")
}

fn format_compact_line(target: &str, visitor: &LineFieldVisitor, color: bool) -> String {
    let dim_open = if color { "\x1b[2m" } else { "" };
    let dim_close = if color { "\x1b[0m" } else { "" };
    let map = visitor.as_map();

    match visitor.message.as_str() {
        "phase entered" => {
            let phase = map.get("phase").copied().unwrap_or("phase");
            return format!("{dim_open}→ {phase}{dim_close}");
        }
        "phase completed" => {
            let phase = short_phase(map.get("phase").copied().unwrap_or("phase"));
            let dur = map
                .get("duration_us")
                .map_or_else(String::new, |raw| format_duration_us(raw));
            return format!("time      {phase} {dur}");
        }
        "compilation started" => {
            let pkg = map.get("package").copied().unwrap_or("app");
            let ver = map.get("version").copied().unwrap_or("0.1.0");
            let profile = map.get("profile").copied().unwrap_or("release");
            let kind = map.get("target_kind").copied().unwrap_or("executable");
            let jit = map.get("jit_mode").copied().unwrap_or("Tiered");
            return format!("build     {pkg} v{ver} ({profile}, {kind}, jit={jit})");
        }
        "compilation summary" => return format_summary_line(&map, color),
        "class layout" => {
            let cls = map.get("class").copied().unwrap_or("?");
            let size = map
                .get("instance_size_bytes")
                .map_or_else(|| "?".to_string(), |raw| format_bytes(raw));
            let refs = map.get("ref_field_count").copied().unwrap_or("0");
            let pod = map.get("is_pod").copied().unwrap_or("false");
            return format!("class     {cls:<20} {size:>6}  refs={refs}  pod={pod}");
        }
        "binary size breakdown" => {
            let size = map
                .get("total_bytes")
                .map_or_else(|| "0 B".to_string(), |raw| format_bytes(raw));
            let classes = map.get("classes").copied().unwrap_or("0");
            let functions = map.get("functions").copied().unwrap_or("0");
            let constants = map.get("constants").copied().unwrap_or("0");
            let statics = map.get("static_slots").copied().unwrap_or("0");
            return format!(
                "binary    {size} ({classes} classes, {functions} funcs, {constants} consts, {statics} statics)"
            );
        }
        "post-optimization dead function pruning" => {
            let before = map.get("functions_before").copied().unwrap_or("0");
            let after = map.get("functions_after").copied().unwrap_or("0");
            let removed = map.get("removed_count").copied().unwrap_or("0");
            return format!("optimize  pruned {removed} dead funcs ({before} → {after})");
        }
        "AST inline skipped" => {
            let callee = map.get("callee").copied().unwrap_or("?");
            let stmts = map.get("stmt_count").copied().unwrap_or("?");
            let limit = map.get("threshold").copied().unwrap_or("?");
            return format!("inliner   skipped {callee} ({stmts} stmts, threshold {limit})");
        }
        "AST inline candidate accepted" => {
            let callee = map.get("callee").copied().unwrap_or("?");
            let stmts = map.get("stmt_count").copied().unwrap_or("?");
            return format!("inliner   accepted {callee} ({stmts} stmts)");
        }
        _ => {}
    }

    let label = short_target(target);
    let mut extras = String::new();
    for (name, val) in &visitor.fields {
        let _ = write!(&mut extras, " {name}={val}");
    }
    if label.is_empty() {
        format!("{}{dim_open}{extras}{dim_close}", visitor.message)
    } else {
        format!(
            "{label:<9} {}{dim_open}{extras}{dim_close}",
            visitor.message
        )
    }
}

/// Flushes any buffered console `Debug` / `Info` / summary entries under a single `── Report ──` header.
/// Call this after rendering `miette` warnings and errors so diagnostics appear first and the report sits at the bottom.
pub fn flush_console_report() {
    let Some(report_arc) = ACTIVE_REPORT.get() else {
        return;
    };
    let mut out = String::new();
    if let Ok(mut state) = report_arc.lock() {
        let has_anything = !state.debug_lines.is_empty()
            || state.build_line.is_some()
            || !state.phase_timings.is_empty()
            || !state.extra_info.is_empty()
            || state.summary_line.is_some();
        if !has_anything {
            return;
        }
        let color = state.color;
        let _ = writeln!(&mut out, "{}", report_header(color));
        let had_debug = !state.debug_lines.is_empty();
        for debug_line in state.debug_lines.drain(..) {
            let _ = writeln!(&mut out, "  {debug_line}");
        }
        if !state.extra_info.is_empty()
            || state.build_line.is_some()
            || !state.phase_timings.is_empty()
        {
            if had_debug {
                out.push('\n');
            }
            if let Some(build_line) = state.build_line.take() {
                let _ = writeln!(&mut out, "  {build_line}");
            }
            if !state.phase_timings.is_empty() {
                let joined = state
                    .phase_timings
                    .drain(..)
                    .map(|(phase, dur)| format!("{phase} {dur}"))
                    .collect::<Vec<_>>()
                    .join(" · ");
                let _ = writeln!(&mut out, "  time      {joined}");
            }
            for line in state.extra_info.drain(..) {
                let _ = writeln!(&mut out, "  {line}");
            }
        }
        if let Some(summary) = state.summary_line.take() {
            out.push('\n');
            let _ = writeln!(&mut out, "  {summary}");
        }
    }
    if !out.is_empty() {
        let stderr = io::stderr();
        let mut handle = stderr.lock();
        let _ = handle.write_all(out.as_bytes());
        let _ = handle.flush();
    }
}

impl Subscriber for SolixLogSubscriber {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        if self.level == LogLevel::Off {
            return false;
        }
        // On console, warnings are rendered with rich `miette` source snippets instead of single lines.
        if self.sink.is_console()
            && *metadata.level() == Level::WARN
            && metadata.target() == "solix_compilation::CompilationContext"
        {
            return false;
        }
        Self::level_rank(metadata.level()) <= (self.level as u8)
    }

    fn new_span(&self, _span: &Attributes<'_>) -> Id {
        Id::from_u64(NEXT_SPAN_ID.fetch_add(1, Ordering::Relaxed))
    }

    fn record(&self, _span: &Id, _values: &Record<'_>) {}

    fn record_follows_from(&self, _span: &Id, _follows: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let metadata = event.metadata();
        if !self.enabled(metadata) {
            return;
        }
        let mut visitor = LineFieldVisitor::new();
        event.record(&mut visitor);

        match self.sink.as_ref() {
            LogSink::Console {
                color,
                grouped,
                report,
            } => {
                if !grouped {
                    let tag = paint_trace_tag(metadata.level(), *color);
                    let body = format_compact_line(metadata.target(), &visitor, *color);
                    self.sink.write_line(&format!("  {tag}  {body}"));
                    return;
                }

                let map = visitor.as_map();
                if *metadata.level() == Level::DEBUG {
                    let body = format_compact_line(metadata.target(), &visitor, *color);
                    if let Ok(mut state) = report.lock() {
                        state.debug_lines.push(body);
                    }
                    return;
                }

                if *metadata.level() == Level::INFO {
                    if let Ok(mut state) = report.lock() {
                        match visitor.message.as_str() {
                            "compilation started" => {
                                state.build_line =
                                    Some(format_compact_line(metadata.target(), &visitor, *color));
                            }
                            "phase completed" => {
                                let phase =
                                    short_phase(map.get("phase").copied().unwrap_or("phase"))
                                        .to_string();
                                let dur = map
                                    .get("duration_us")
                                    .map_or_else(String::new, |raw| format_duration_us(raw));
                                state.phase_timings.push((phase, dur));
                            }
                            "compilation summary" => {
                                state.summary_line = Some(format_summary_line(&map, *color));
                            }
                            _ => {
                                state.extra_info.push(format_compact_line(
                                    metadata.target(),
                                    &visitor,
                                    *color,
                                ));
                            }
                        }
                    }
                    return;
                }

                let tag = paint_trace_tag(metadata.level(), *color);
                let body = format_compact_line(metadata.target(), &visitor, *color);
                self.sink.write_line(&format!("  {tag}  {body}"));
            }
            LogSink::File(_) => {
                let level_label = metadata.level().as_str();
                let target = metadata.target();
                let mut extras = String::new();
                for (name, val) in &visitor.fields {
                    let _ = write!(&mut extras, " {name}={val}");
                }
                let formatted = if visitor.message.is_empty() {
                    format!("[{level_label}] {target}:{extras}")
                } else {
                    format!("[{level_label}] {target}: {}{extras}", visitor.message)
                };
                self.sink.write_line(&formatted);
            }
        }
    }

    fn enter(&self, _span: &Id) {}

    fn exit(&self, _span: &Id) {}
}

/// Resolves effective `(LogLevel, LogOutput)` from CLI overrides, manifest profile defaults, and fallback defaults.
///
/// # Errors
/// Returns an error if `cli_level` is not a valid [`LogLevel`] string.
pub fn resolve_log_config(
    cli_level: Option<&str>,
    cli_file: Option<&Path>,
    profile_level: Option<LogLevel>,
    profile_output: Option<&LogOutput>,
) -> anyhow::Result<(LogLevel, LogOutput)> {
    let level = if let Some(raw_level) = cli_level {
        raw_level
            .parse::<LogLevel>()
            .map_err(|err| anyhow::anyhow!(err))?
    } else if let Some(env_level) = std::env::var("SOLIX_LOG")
        .ok()
        .filter(|val| !val.is_empty())
    {
        env_level
            .parse::<LogLevel>()
            .map_err(|err| anyhow::anyhow!(err))?
    } else {
        profile_level.unwrap_or(LogLevel::Warn)
    };

    let output = if let Some(file_path) = cli_file {
        LogOutput::File(file_path.to_path_buf())
    } else if let Some(configured) = profile_output {
        configured.clone()
    } else {
        LogOutput::Console
    };

    Ok((level, output))
}

/// Installs a global [`SolixLogSubscriber`] for CLI execution (no-op if a subscriber is already set).
///
/// # Errors
/// Returns an error if the configured log file cannot be opened.
pub fn install_global_logger(level: LogLevel, output: &LogOutput) -> anyhow::Result<()> {
    let subscriber = SolixLogSubscriber::new(level, output)?;
    let _ = tracing::subscriber::set_global_default(subscriber);
    Ok(())
}

/// Runs `action` with a thread-scoped [`SolixLogSubscriber`] (ideal for tests and programmatic callers).
///
/// # Errors
/// Returns an error if the configured log file cannot be opened.
pub fn with_log_sink<ReturnValue>(
    level: LogLevel,
    output: &LogOutput,
    action: impl FnOnce() -> ReturnValue,
) -> anyhow::Result<ReturnValue> {
    let subscriber = SolixLogSubscriber::new(level, output)?;
    Ok(tracing::subscriber::with_default(subscriber, action))
}
