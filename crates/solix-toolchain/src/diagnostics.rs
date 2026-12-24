//! High-fidelity compiler diagnostic reporting powered by `miette`.

#![forbid(unsafe_code)]

use miette::{NamedSource, Report};
use solix_compilation::{BindingError, CompilationDiagnostic, CompilationWarning, LocatedWarning};

fn is_dummy_span(span: miette::SourceSpan) -> bool {
    span.offset() == 0 && span.len() <= 1
}

fn is_dependency_error_without_location(diagnostic: &CompilationDiagnostic) -> bool {
    let inner = match diagnostic {
        CompilationDiagnostic::Located(loc) => loc.diagnostic.as_ref(),
        other => other,
    };
    let is_dep_variant = matches!(
        inner,
        CompilationDiagnostic::Bind(
            BindingError::ExternalPackageNotFound { .. }
                | BindingError::IncompatibleDependencyVersion { .. }
                | BindingError::DependencyChecksumMismatch { .. }
                | BindingError::DependencyMissingExportedAst { .. }
                | BindingError::VisiblePackageConflict { .. }
        )
    );
    if !is_dep_variant {
        return false;
    }
    diagnostic.source_id().is_none() || diagnostic.source_span().is_none_or(is_dummy_span)
}

fn is_module_level_warning(warning: &CompilationWarning) -> bool {
    matches!(
        warning,
        CompilationWarning::ConstantPoolPressure { .. }
            | CompilationWarning::HighRegisterPressure { .. }
    ) && is_dummy_span(warning.source_span())
}

/// Formats a single [`CompilationDiagnostic`] via `miette`, omitting source snippets
/// for unlocated project-level dependency errors so `package ...;` is never misblamed.
#[must_use]
pub fn format_diagnostic_report(
    source_names: &[String],
    sources: &[String],
    diagnostic: &CompilationDiagnostic,
) -> String {
    if is_dependency_error_without_location(diagnostic) {
        let report = Report::new(diagnostic.clone());
        return format!("{report:?}");
    }

    let source_pair = if let Some(source_id) = diagnostic.source_id()
        && let Some(name) = source_names.get(source_id as usize)
        && let Some(src) = sources.get(source_id as usize)
    {
        Some((name.as_str(), src.as_str()))
    } else {
        None
    };

    if let Some((file_name, file_src)) = source_pair
        && !file_name.is_empty()
    {
        let report = Report::new(diagnostic.clone())
            .with_source_code(NamedSource::new(file_name, file_src.to_string()));
        format!("{report:?}")
    } else {
        let report = Report::new(diagnostic.clone());
        format!("{report:?}")
    }
}

/// Formats and renders a list of [`CompilationDiagnostic`]s to standard error.
pub fn render_diagnostics(
    source_names: &[String],
    sources: &[String],
    diagnostics: &[CompilationDiagnostic],
) {
    for diagnostic in diagnostics {
        let rendered = format_diagnostic_report(source_names, sources, diagnostic);
        eprintln!("{rendered}");
    }
}

/// Formats a single [`LocatedWarning`] via `miette`.
#[must_use]
pub fn format_warning_report(
    source_names: &[String],
    sources: &[String],
    loc_warn: &LocatedWarning,
) -> String {
    if is_module_level_warning(&loc_warn.warning) {
        let report = Report::new(loc_warn.warning.clone());
        return format!("{report:?}");
    }

    let source_pair = if let Some(name) = source_names.get(loc_warn.source_id as usize)
        && let Some(src) = sources.get(loc_warn.source_id as usize)
    {
        Some((name.as_str(), src.as_str()))
    } else {
        None
    };

    if let Some((file_name, file_src)) = source_pair
        && !file_name.is_empty()
    {
        let report = Report::new(loc_warn.warning.clone())
            .with_source_code(NamedSource::new(file_name, file_src.to_string()));
        format!("{report:?}")
    } else {
        let report = Report::new(loc_warn.warning.clone());
        format!("{report:?}")
    }
}

/// Formats and renders non-fatal [`LocatedWarning`]s to standard error using `miette` snippets.
pub fn render_warnings(source_names: &[String], sources: &[String], warnings: &[LocatedWarning]) {
    for loc_warn in warnings {
        let rendered = format_warning_report(source_names, sources, loc_warn);
        eprintln!("{rendered}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use miette::SourceSpan;

    #[test]
    fn test_dependency_error_does_not_highlight_package_statement() {
        let names = vec!["main.slx".to_string()];
        let srcs = vec!["package demo;\npublic int32 main() { return 0; }\n".to_string()];
        let dep_err = CompilationDiagnostic::Bind(BindingError::ExternalPackageNotFound {
            name: "missing_pkg".to_string(),
            reason: "Package not found in package store".to_string(),
            span: SourceSpan::new(0.into(), 1),
        });
        let rendered = format_diagnostic_report(&names, &srcs, &dep_err);
        assert!(
            rendered.contains("missing_pkg"),
            "expected package name in output:\n{rendered}"
        );
        assert!(
            !rendered.contains("package demo;"),
            "dependency error must NOT misblame the package statement:\n{rendered}"
        );
    }

    #[test]
    fn test_warning_uses_miette_source_snippet_and_skips_module_dummy_span() {
        let names = vec!["main.slx".to_string()];
        let srcs = vec![
            "package demo;\npublic int32 main() {\n    int32 unused = 1;\n    return 0;\n}\n"
                .to_string(),
        ];
        let var_offset = srcs[0].find("unused").expect("find ident");
        let loc_warn = LocatedWarning::new(
            0,
            CompilationWarning::UnusedVariable {
                name: "unused".to_string(),
                span: SourceSpan::new(var_offset.into(), 6),
            },
        );
        let rendered = format_warning_report(&names, &srcs, &loc_warn);
        assert!(
            rendered.contains("main.slx"),
            "expected filename:\n{rendered}"
        );
        assert!(
            rendered.contains("never read"),
            "expected label:\n{rendered}"
        );
        assert!(
            rendered.contains("help:"),
            "expected help hint:\n{rendered}"
        );

        let module_warn = LocatedWarning::new(
            0,
            CompilationWarning::ConstantPoolPressure {
                used: 60000,
                limit: 65535,
                percent: 91,
                span: SourceSpan::new(0.into(), 1),
            },
        );
        let rendered_mod = format_warning_report(&names, &srcs, &module_warn);
        assert!(
            !rendered_mod.contains("package demo;"),
            "module-level warning must NOT underline package statement:\n{rendered_mod}"
        );
    }
}
