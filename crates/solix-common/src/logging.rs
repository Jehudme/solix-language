//! Shared structured logging level and output destination configuration.

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Logging verbosity level for compiler and runtime telemetry.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    /// Suppress all log output and non-error diagnostic reports.
    Off = 0,
    /// Emit only errors and fatal aborts.
    Error = 1,
    /// Emit errors and non-fatal warnings (default).
    #[default]
    Warn = 2,
    /// Emit errors, warnings, and high-level build/runtime summaries.
    Info = 3,
    /// Emit performance, layout, inlining, escape analysis, DCE, and JIT decisions.
    Debug = 4,
    /// Emit fine-grained per-phase and per-item compiler/runtime internals.
    Trace = 5,
}

impl LogLevel {
    /// Returns the canonical lowercase string label for this level.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Error => "error",
            Self::Warn => "warn",
            Self::Info => "info",
            Self::Debug => "debug",
            Self::Trace => "trace",
        }
    }

    /// Returns whether an event at `candidate` should be emitted under `self`.
    #[must_use]
    pub const fn allows(self, candidate: Self) -> bool {
        (candidate as u8) <= (self as u8) && (self as u8) > 0
    }
}

impl std::fmt::Display for LogLevel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl std::str::FromStr for LogLevel {
    type Err = String;

    fn from_str(input_str: &str) -> Result<Self, Self::Err> {
        match input_str.trim().to_ascii_lowercase().as_str() {
            "off" | "none" | "quiet" => Ok(Self::Off),
            "error" | "err" => Ok(Self::Error),
            "warn" | "warning" => Ok(Self::Warn),
            "info" => Ok(Self::Info),
            "debug" => Ok(Self::Debug),
            "trace" => Ok(Self::Trace),
            other => Err(format!(
                "Invalid log level '{other}', expected one of: off, error, warn, info, debug, trace"
            )),
        }
    }
}

/// Output format for compiler and runtime log files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogFormat {
    /// Human-readable plain text log lines (default).
    #[default]
    Text,
    /// Structured JSON report with build metadata, phase timings, summary, and events.
    Json,
}

impl LogFormat {
    /// Returns the canonical lowercase string label for this format.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Json => "json",
        }
    }

    /// Infers log format from a file path extension (`.json` → [`Self::Json`], otherwise [`Self::Text`]).
    #[must_use]
    pub fn infer_from_path(path: &std::path::Path) -> Self {
        if path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext_str| ext_str.eq_ignore_ascii_case("json"))
        {
            Self::Json
        } else {
            Self::Text
        }
    }
}

impl std::fmt::Display for LogFormat {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl std::str::FromStr for LogFormat {
    type Err = String;

    fn from_str(input_str: &str) -> Result<Self, Self::Err> {
        match input_str.trim().to_ascii_lowercase().as_str() {
            "text" | "txt" | "plain" => Ok(Self::Text),
            "json" => Ok(Self::Json),
            other => Err(format!(
                "Invalid log format '{other}', expected one of: text, json"
            )),
        }
    }
}

/// Optional file export destination for compiler and runtime logs (console logging is always active unless [`LogLevel::Off`]).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogOutput {
    /// Log only to the console (`stderr`, default).
    #[default]
    Console,
    /// Also write logs to the specified file path (parent directories created if needed).
    File(PathBuf),
}

impl LogOutput {
    /// Parses a manifest or CLI output destination string (`"console"` or a file path).
    #[must_use]
    pub fn parse_setting(raw_value: &str) -> Self {
        let trimmed = raw_value.trim();
        if trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("console")
            || trimmed.eq_ignore_ascii_case("stderr")
            || trimmed.eq_ignore_ascii_case("stdout")
        {
            Self::Console
        } else {
            Self::File(PathBuf::from(trimmed))
        }
    }

    /// Returns the file path if logging is directed to a file.
    #[must_use]
    pub fn file_path(&self) -> Option<&std::path::Path> {
        match self {
            Self::Console => None,
            Self::File(path) => Some(path.as_path()),
        }
    }
}

impl std::fmt::Display for LogOutput {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Console => formatter.write_str("console"),
            Self::File(path) => write!(formatter, "{}", path.display()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_log_level_parse_and_ordering() {
        assert_eq!("off".parse::<LogLevel>().ok(), Some(LogLevel::Off));
        assert_eq!("ERROR".parse::<LogLevel>().ok(), Some(LogLevel::Error));
        assert_eq!("warning".parse::<LogLevel>().ok(), Some(LogLevel::Warn));
        assert_eq!("info".parse::<LogLevel>().ok(), Some(LogLevel::Info));
        assert_eq!("debug".parse::<LogLevel>().ok(), Some(LogLevel::Debug));
        assert_eq!("trace".parse::<LogLevel>().ok(), Some(LogLevel::Trace));
        assert!("verbose_invalid".parse::<LogLevel>().is_err());

        assert!(!LogLevel::Off.allows(LogLevel::Error));
        assert!(LogLevel::Warn.allows(LogLevel::Error));
        assert!(LogLevel::Warn.allows(LogLevel::Warn));
        assert!(!LogLevel::Warn.allows(LogLevel::Info));
        assert!(LogLevel::Trace.allows(LogLevel::Debug));
        assert_eq!(LogLevel::default(), LogLevel::Warn);
    }

    #[test]
    fn test_log_output_parse_and_display() {
        assert_eq!(LogOutput::default(), LogOutput::Console);
        assert_eq!(LogOutput::parse_setting("console"), LogOutput::Console);
        assert_eq!(LogOutput::parse_setting("stderr"), LogOutput::Console);
        assert_eq!(LogOutput::parse_setting(""), LogOutput::Console);
        assert_eq!(
            LogOutput::parse_setting("logs/build.log"),
            LogOutput::File(PathBuf::from("logs/build.log"))
        );
        assert_eq!(LogOutput::Console.to_string(), "console");
        assert_eq!(
            LogOutput::File(PathBuf::from("logs/build.log")).to_string(),
            "logs/build.log"
        );
    }

    #[test]
    fn test_log_format_parse_and_infer() {
        assert_eq!(LogFormat::default(), LogFormat::Text);
        assert_eq!("text".parse::<LogFormat>().ok(), Some(LogFormat::Text));
        assert_eq!("txt".parse::<LogFormat>().ok(), Some(LogFormat::Text));
        assert_eq!("JSON".parse::<LogFormat>().ok(), Some(LogFormat::Json));
        assert!("yaml".parse::<LogFormat>().is_err());
        assert_eq!(
            LogFormat::infer_from_path(std::path::Path::new("logs/build.json")),
            LogFormat::Json
        );
        assert_eq!(
            LogFormat::infer_from_path(std::path::Path::new("logs/build.txt")),
            LogFormat::Text
        );
        assert_eq!(LogFormat::Json.to_string(), "json");
        assert_eq!(LogFormat::Text.to_string(), "text");
    }
}
