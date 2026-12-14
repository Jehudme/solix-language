//! Shared test harness and language fixture loaders for solix-compilation integration tests.

#![forbid(unsafe_code)]
#![allow(dead_code)]

use solix_common::bytecode::BinaryProgram;
use solix_compilation::CompilationContext::{CompilationContext, CompilationOptions};
use std::fs;
use std::path::{Path, PathBuf};

/// Compiles a single Solix source file into an executable [`BinaryProgram`].
///
/// # Panics
/// Panics if lexing, parsing, binding, or bytecode emission fails.
pub fn compile_source(source_code: &str) -> BinaryProgram {
    let options = CompilationOptions::new().with_source("test_main.slx", source_code);
    let mut context = CompilationContext::new(options);

    context.execute().expect("Compilation failed");

    let artifacts = context
        .emission_artifacts
        .as_ref()
        .expect("Bytecode emission artifacts must be present");
    artifacts.program.clone()
}

/// Asserts that compiling `source_code` fails with a diagnostic containing `expected_error_or_code`.
///
/// # Panics
/// Panics if compilation succeeds, if raw `SourceSpan {` debug formatting leaks into error messages,
/// or if the error does not contain the expected pattern / code.
pub fn assert_compile_error(source_code: &str, expected_error_or_code: &str) {
    let options = CompilationOptions::new().with_source("error_test.slx", source_code);
    let mut context = CompilationContext::new(options);

    match context.execute() {
        Ok(_) => panic!(
            "Expected compilation to fail with error matching '{expected_error_or_code}', but compilation succeeded!",
        ),
        Err(diagnostics) => {
            for diagnostic in &diagnostics {
                let display_message = format!("{diagnostic}");
                assert!(
                    !display_message.contains("SourceSpan {"),
                    "Diagnostic Display leaked raw SourceSpan debug formatting:\n{display_message}"
                );
            }

            let combined_message = diagnostics
                .iter()
                .map(|diagnostic| format!("{} {}", diagnostic.error_code(), diagnostic))
                .collect::<Vec<_>>()
                .join("\n");

            let matches_code = diagnostics
                .iter()
                .any(|diagnostic| diagnostic.error_code() == expected_error_or_code);
            let matches_text = combined_message
                .to_lowercase()
                .contains(&expected_error_or_code.to_lowercase())
                || combined_message.contains(expected_error_or_code);

            assert!(
                matches_code || matches_text,
                "Expected error matching '{expected_error_or_code}', got:\n{combined_message}"
            );
        }
    }
}

/// Represents an automated Solix language test fixture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageFixture {
    pub file_path: PathBuf,
    pub source_content: String,
    pub expected_error_code: Option<String>,
}

impl LanguageFixture {
    /// Loads an individual fixture file from disk and parses diagnostic metadata headers.
    pub fn load_from_path(file_path: impl AsRef<Path>) -> std::io::Result<Self> {
        let path_reference = file_path.as_ref();
        let source_content = fs::read_to_string(path_reference)?;

        // Negative fixtures declare expected error in header: // EXPECT_ERROR: E0001
        let expected_error_code = source_content
            .lines()
            .find(|line_reference| line_reference.starts_with("// EXPECT_ERROR:"))
            .map(|line_reference| {
                line_reference
                    .replace("// EXPECT_ERROR:", "")
                    .trim()
                    .to_string()
            });

        Ok(Self {
            file_path: path_reference.to_path_buf(),
            source_content,
            expected_error_code,
        })
    }
}
