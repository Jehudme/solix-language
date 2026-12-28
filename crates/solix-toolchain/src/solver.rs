//! Client module solver, cross-platform package store manager, and dual-mode `PackageResolver` implementations.

#![forbid(unsafe_code)]

use miette::SourceSpan;
pub use solix_common::solver::{
    ClientModuleSolver, DependencyRequirement, InMemoryModuleSolver, ModuleSolver, PackageVersion,
    SolvedPackage, SolverError, resolve_native_cache_dir, resolve_package_store_dir,
};
use solix_compilation::PackageResolver;
use solix_compilation::diagnostics::{BindingError, CompilationDiagnostic};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Strict Manifest-mode package resolver.
///
/// Permits only external packages explicitly declared in `manifest.yaml` (or CLI `--deps`
/// overrides). Any `import <pkg>.*` for an undeclared non-local package fails with a clear
/// diagnostic instructing the developer to declare it in `manifest.yaml`.
#[derive(Debug, Clone)]
pub struct ManifestPackageResolver {
    declared_packages: HashSet<String>,
}

impl ManifestPackageResolver {
    /// Creates a new strict manifest resolver from the set of declared dependency names.
    #[must_use]
    pub fn new(declared_packages: HashSet<String>) -> Self {
        Self { declared_packages }
    }
}

impl PackageResolver for ManifestPackageResolver {
    fn resolve_package(
        &self,
        package_name: &str,
        import_span: SourceSpan,
    ) -> Result<Option<SolvedPackage>, Vec<CompilationDiagnostic>> {
        if self.declared_packages.contains(package_name) {
            return Ok(None);
        }
        Err(vec![CompilationDiagnostic::from(
            BindingError::ExternalPackageNotFound {
                name: package_name.to_string(),
                reason: format!(
                    "Package '{package_name}' is not declared in manifest.yaml dependencies. Add it under 'dependencies:' in manifest.yaml or run 'solix add {package_name}'."
                ),
                span: import_span,
            },
        )])
    }
}

/// On-the-Fly script-mode package resolver.
///
/// Used when compiling or running standalone `.slx` files without a `manifest.yaml`.
/// Resolves unknown top-level packages via optional CLI `--dep name@version[:profile]` overrides
/// or falls back to the latest installed version in `~/.solix/packages`.
#[derive(Debug, Clone)]
pub struct InstalledPackageResolver {
    solver: Arc<dyn ModuleSolver>,
    overrides: HashMap<String, DependencyRequirement>,
}

impl InstalledPackageResolver {
    /// Creates a new on-the-fly resolver backed by `solver` and optional CLI `--dep` overrides.
    #[must_use]
    pub fn new(solver: Arc<dyn ModuleSolver>, overrides: Vec<DependencyRequirement>) -> Self {
        let mut override_map = HashMap::new();
        for req in overrides {
            override_map.insert(req.name.clone(), req);
        }
        Self {
            solver,
            overrides: override_map,
        }
    }
}

impl PackageResolver for InstalledPackageResolver {
    fn resolve_package(
        &self,
        package_name: &str,
        import_span: SourceSpan,
    ) -> Result<Option<SolvedPackage>, Vec<CompilationDiagnostic>> {
        let result = if let Some(req) = self.overrides.get(package_name) {
            self.solver
                .resolve_constraint(&req.name, req.version, req.constraint_kind)
        } else {
            self.solver.resolve_latest(package_name)
        };

        match result {
            Ok(pkg) => Ok(Some(pkg)),
            Err(SolverError::PackageNotFound { .. }) => {
                if self.overrides.contains_key(package_name) {
                    Err(vec![CompilationDiagnostic::from(
                        BindingError::ExternalPackageNotFound {
                            name: package_name.to_string(),
                            reason:
                                "Requested --dep package was not found in the local package store"
                                    .to_string(),
                            span: import_span,
                        },
                    )])
                } else {
                    Ok(None)
                }
            }
            Err(other_error) => Err(vec![CompilationDiagnostic::from(
                BindingError::IncompatibleDependencyVersion {
                    name: package_name.to_string(),
                    reason: format!("Failed to resolve package '{package_name}': {other_error}"),
                    span: import_span,
                },
            )]),
        }
    }
}
