//! High-fidelity compiler diagnostic reporting powered by `miette`.

#![forbid(unsafe_code)]

use miette::{NamedSource, Report};
use solix_compilation::{CompilationDiagnostic, LocatedWarning};

/// Formats and renders a list of [`CompilationDiagnostic`]s to standard error.
pub fn render_diagnostics(
    source_names: &[String],
    sources: &[String],
    diagnostics: &[CompilationDiagnostic],
) {
    for diagnostic in diagnostics {
        let (file_name, file_src) = if let Some(source_id) = diagnostic.source_id()
            && let Some(name) = source_names.get(source_id as usize)
            && let Some(src) = sources.get(source_id as usize)
        {
            (name.as_str(), src.as_str())
        } else if let (Some(name), Some(src)) = (source_names.first(), sources.first()) {
            (name.as_str(), src.as_str())
        } else {
            ("", "")
        };

        if !file_name.is_empty() {
            let report = Report::new(diagnostic.clone())
                .with_source_code(NamedSource::new(file_name, file_src.to_string()));
            eprintln!("{report:?}");
        } else {
            let report = Report::new(diagnostic.clone());
            eprintln!("{report:?}");
        }
    }
}

/// Formats and renders non-fatal [`LocatedWarning`]s to standard error using `miette` snippets.
pub fn render_warnings(source_names: &[String], sources: &[String], warnings: &[LocatedWarning]) {
    for loc_warn in warnings {
        let (file_name, file_src) = if let Some(name) =
            source_names.get(loc_warn.source_id as usize)
            && let Some(src) = sources.get(loc_warn.source_id as usize)
        {
            (name.as_str(), src.as_str())
        } else if let (Some(name), Some(src)) = (source_names.first(), sources.first()) {
            (name.as_str(), src.as_str())
        } else {
            ("", "")
        };

        if !file_name.is_empty() {
            let report = Report::new(loc_warn.warning.clone())
                .with_source_code(NamedSource::new(file_name, file_src.to_string()));
            eprintln!("{report:?}");
        } else {
            let report = Report::new(loc_warn.warning.clone());
            eprintln!("{report:?}");
        }
    }
}
