//! Pluggable external package resolution boundary for standard `import` statements.
//!
//! Keeps Lexer and Parser 100% decoupled from project manifests and package stores while
//! enabling strict Manifest mode vs On-the-Fly script mode in `solix-toolchain`.

#![forbid(unsafe_code)]

use crate::diagnostics::CompilationDiagnostic;
use miette::SourceSpan;
use solix_common::solver::SolvedPackage;
use std::fmt::Debug;

/// Resolves an external top-level package referenced by a standard `import` statement
/// when that package does not match any local module in the current compilation unit.
pub trait PackageResolver: Send + Sync + Debug {
    /// Attempts to resolve `package_name` for an `import` at `import_span`.
    ///
    /// - Return `Ok(Some(pkg))` when `package_name` resolves to an external package.
    /// - Return `Ok(None)` when `package_name` is not an external package (allowing
    ///   normal local symbol resolution or standard unresolved-import diagnostics).
    /// - Return `Err(diagnostics)` when resolution is explicitly rejected (for example,
    ///   importing an undeclared package in strict Manifest mode).
    ///
    /// # Errors
    /// Returns compiler diagnostics when external package resolution fails or is forbidden.
    fn resolve_package(
        &self,
        package_name: &str,
        import_span: SourceSpan,
    ) -> Result<Option<SolvedPackage>, Vec<CompilationDiagnostic>>;
}
