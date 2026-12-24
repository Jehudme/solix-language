//! Zero-dependency `tracing` subscriber routing compiler and runtime logs to console or file.

#![forbid(unsafe_code)]

use solix_common::{LogLevel, LogOutput};
use std::collections::HashMap;
use std::fmt::{self, Write as FmtWrite};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, IsTerminal, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Metadata, Subscriber};

static NEXT_SPAN_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
struct ConsoleSections {
    info_lines: Vec<String>,
    debug_lines: Vec<String>,
}

enum LogSink {
    Console {
        color: bool,
        grouped: bool,
        sections: Mutex<ConsoleSections>,
    },
    File(Mutex<BufWriter<File>>),
}

impl LogSink {
    fn open(level: LogLevel, output: &LogOutput) -> io::Result<Self> {
        match output {
            LogOutput::Console => Ok(Self::Console {
                color: io::stderr().is_terminal(),
                // Group Info/Debug/Summary sections on console; keep Trace streaming live.
                grouped: level != LogLevel::Trace,
                sections: Mutex::new(ConsoleSections::default()),
            }),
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

fn format_duration_us(raw: &str) -> String {
    match raw.parse::<u64>() {
        Ok(micros) if micros >= 1000 => format!("{:.2} ms", micros as f64 / 1000.0),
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

fn section_title(title: &str, ansi: &str, color: bool) -> String {
    const TOTAL_WIDTH: usize = 64;
    let prefix = format!("── {title} ");
    let fill_len = TOTAL_WIDTH.saturating_sub(prefix.chars().count());
    let rule: String = std::iter::repeat_n('─', fill_len).collect();
    if color {
        format!("\x1b[{ansi}m{prefix}\x1b[2m{rule}\x1b[0m")
    } else {
        format!("{prefix}{rule}")
    }
}

fn thin_divider(color: bool) -> String {
    let line: String = std::iter::repeat_n('─', 60).collect();
    if color {
        format!("\x1b[2m{line}\x1b[0m")
    } else {
        line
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

fn format_body_line(target: &str, visitor: &LineFieldVisitor, color: bool) -> String {
    let dim_open = if color { "\x1b[2m" } else { "" };
    let dim_close = if color { "\x1b[0m" } else { "" };
    let map = visitor.as_map();

    match visitor.message.as_str() {
        "phase completed" => {
            let phase = map.get("phase").copied().unwrap_or("phase");
            let dur = map
                .get("duration_us")
                .map_or_else(String::new, |raw| format_duration_us(raw));
            return format!("{phase:<46} {dim_open}{dur:>10}{dim_close}");
        }
        "phase entered" => {
            let phase = map.get("phase").copied().unwrap_or("phase");
            return format!("{dim_open}→ {phase}{dim_close}");
        }
        "compilation started" => {
            let pkg = map.get("package").copied().unwrap_or("app");
            let ver = map.get("version").copied().unwrap_or("0.1.0");
            let profile = map.get("profile").copied().unwrap_or("release");
            let kind = map.get("target_kind").copied().unwrap_or("executable");
            let jit = map.get("jit_mode").copied().unwrap_or("Tiered");
            return format!("building {pkg} v{ver} ({profile}, {kind}, jit={jit})");
        }
        "compilation summary" => {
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
                let ok_mark = if color { "\x1b[1;32m✓\x1b[0m" } else { "✓" };
                return format!(
                    "{ok_mark} ok in {total_ms} ms  |  {classes} classes, {functions} funcs, {size}  |  {errors} errors, {warnings} warnings"
                );
            }
            let fail_mark = if color { "\x1b[1;31m✗\x1b[0m" } else { "✗" };
            return format!(
                "{fail_mark} failed in {total_ms} ms  |  {errors} errors, {warnings} warnings"
            );
        }
        "class layout" => {
            let cls = map.get("class").copied().unwrap_or("?");
            let size = map
                .get("instance_size_bytes")
                .map_or_else(|| "?".to_string(), |raw| format_bytes(raw));
            let refs = map.get("ref_field_count").copied().unwrap_or("0");
            let weak = map.get("weak_field_count").copied().unwrap_or("0");
            let vslots = map.get("vtable_slots").copied().unwrap_or("0");
            let pod = map.get("is_pod").copied().unwrap_or("false");
            return format!(
                "class      {cls:<24} {size:>6}  refs={refs} weak={weak} vslots={vslots} pod={pod}"
            );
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
                "binary     {size} ({classes} classes, {functions} funcs, {constants} consts, {statics} statics)"
            );
        }
        "post-optimization dead function pruning" => {
            let before = map.get("functions_before").copied().unwrap_or("0");
            let after = map.get("functions_after").copied().unwrap_or("0");
            let removed = map.get("removed_count").copied().unwrap_or("0");
            return format!("optimizer  pruned {removed} dead funcs ({before} → {after})");
        }
        "AST inline skipped" => {
            let callee = map.get("callee").copied().unwrap_or("?");
            let stmts = map.get("stmt_count").copied().unwrap_or("?");
            let limit = map.get("threshold").copied().unwrap_or("?");
            let reason = map.get("reason").copied().unwrap_or("?");
            return format!(
                "inliner    skipped {callee} ({stmts} stmts, threshold {limit}, {reason})"
            );
        }
        "AST inline candidate accepted" => {
            let callee = map.get("callee").copied().unwrap_or("?");
            let stmts = map.get("stmt_count").copied().unwrap_or("?");
            return format!("inliner    accepted {callee} ({stmts} stmts)");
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
            "{label:<10} {}{dim_open}{extras}{dim_close}",
            visitor.message
        )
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
                sections,
            } => {
                if !grouped {
                    let tag = paint_trace_tag(metadata.level(), *color);
                    let body = format_body_line(metadata.target(), &visitor, *color);
                    self.sink.write_line(&format!("  {tag}  {body}"));
                    return;
                }

                let body = format_body_line(metadata.target(), &visitor, *color);
                if *metadata.level() == Level::DEBUG {
                    if let Ok(mut state) = sections.lock() {
                        state.debug_lines.push(body);
                    }
                    return;
                }

                if visitor.message == "compilation summary" {
                    let mut out = String::new();
                    if let Ok(mut state) = sections.lock() {
                        if !state.debug_lines.is_empty() {
                            let _ =
                                writeln!(&mut out, "{}", section_title("Debug", "1;34", *color));
                            for debug_line in state.debug_lines.drain(..) {
                                let _ = writeln!(&mut out, "  {debug_line}");
                            }
                            out.push('\n');
                        }
                        let _ = writeln!(&mut out, "{}", section_title("Info", "1;36", *color));
                        for info_line in state.info_lines.drain(..) {
                            let _ = writeln!(&mut out, "  {info_line}");
                        }
                        let _ = writeln!(&mut out, "  {}", thin_divider(*color));
                        let _ = writeln!(&mut out, "  {body}\n");
                    }
                    self.sink.write_raw(&out);
                    return;
                }

                if *metadata.level() == Level::INFO {
                    if let Ok(mut state) = sections.lock() {
                        state.info_lines.push(body);
                    }
                    return;
                }

                let tag = paint_trace_tag(metadata.level(), *color);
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
