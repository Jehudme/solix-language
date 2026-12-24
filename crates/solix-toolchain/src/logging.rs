//! Zero-dependency `tracing` subscriber routing compiler and runtime logs to console or file.

#![forbid(unsafe_code)]

use solix_common::{LogLevel, LogOutput};
use std::fmt::{self, Write as FmtWrite};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Metadata, Subscriber};

static NEXT_SPAN_ID: AtomicU64 = AtomicU64::new(1);

enum LogSink {
    Console,
    File(Mutex<BufWriter<File>>),
}

impl LogSink {
    fn open(output: &LogOutput) -> io::Result<Self> {
        match output {
            LogOutput::Console => Ok(Self::Console),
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

    fn write_line(&self, line: &str) {
        match self {
            Self::Console => {
                let stderr = io::stderr();
                let mut handle = stderr.lock();
                let _ = handle.write_all(line.as_bytes());
                let _ = handle.write_all(b"\n");
                let _ = handle.flush();
            }
            Self::File(mutex) => {
                if let Ok(mut writer) = mutex.lock() {
                    let _ = writer.write_all(line.as_bytes());
                    let _ = writer.write_all(b"\n");
                    let _ = writer.flush();
                }
            }
        }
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
            sink: Arc::new(LogSink::open(output)?),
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
    fields: String,
}

impl LineFieldVisitor {
    fn new() -> Self {
        Self {
            message: String::new(),
            fields: String::new(),
        }
    }
}

impl Visit for LineFieldVisitor {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        if field.name() == "message" {
            let _ = write!(&mut self.message, "{value:?}");
        } else {
            let _ = write!(&mut self.fields, " {}={value:?}", field.name());
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message.push_str(value);
        } else {
            let _ = write!(&mut self.fields, " {}={value}", field.name());
        }
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        let _ = write!(&mut self.fields, " {}={value}", field.name());
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        let _ = write!(&mut self.fields, " {}={value}", field.name());
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        let _ = write!(&mut self.fields, " {}={value}", field.name());
    }
}

impl Subscriber for SolixLogSubscriber {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        if self.level == LogLevel::Off {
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
        let level_label = metadata.level().as_str();
        let target = metadata.target();
        let formatted = if visitor.message.is_empty() {
            format!("[{level_label}] {target}:{}", visitor.fields)
        } else if visitor.fields.is_empty() {
            format!("[{level_label}] {target}: {}", visitor.message)
        } else {
            format!(
                "[{level_label}] {target}: {}{}",
                visitor.message, visitor.fields
            )
        };
        self.sink.write_line(&formatted);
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
