//! Semantic versioning, dependency requirement specifications, and the pluggable `ModuleSolver` trait.

#![forbid(unsafe_code)]

use crate::bytecode::binary::BinaryProgram;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

/// Parsed semantic version following the Solix `Major.Medium.Minor` format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PackageVersion {
    /// Major version component (breaking API changes).
    pub major: u32,
    /// Medium version component (backward-compatible feature additions).
    pub medium: u32,
    /// Minor version component (backward-compatible bug fixes and patches).
    pub minor: u32,
}

/// Version matching operator parsed from a dependency version constraint string.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
pub enum VersionConstraintKind {
    /// Wildcard `*` matching any version.
    Any,
    /// Caret `^` or bare version (`major` must match, `>=` required).
    #[default]
    Caret,
    /// Tilde `~` (`major` and `medium` must match, `minor >= required.minor`).
    Tilde,
    /// Exact `=` (`self == required`).
    Exact,
    /// Lower bound `>=` (`self >= required`).
    GreaterOrEqual,
}

impl PackageVersion {
    /// Creates a new explicit version triple.
    #[must_use]
    pub const fn new(major: u32, medium: u32, minor: u32) -> Self {
        Self {
            major,
            medium,
            minor,
        }
    }

    /// Parses a semantic version string in `"Major.Medium.Minor"` format.
    ///
    /// # Errors
    /// Returns a [`SolverError::InvalidVersionString`] if parsing fails or components are missing.
    pub fn parse(version_string: &str) -> Result<Self, SolverError> {
        let trimmed_version = version_string
            .trim()
            .strip_prefix('v')
            .unwrap_or(version_string.trim());
        let components: Vec<&str> = trimmed_version.split('.').collect();

        if components.len() != 3 {
            return Err(SolverError::InvalidVersionString {
                raw: version_string.to_string(),
                reason: format!(
                    "Expected exactly three components (major.medium.minor), found {}",
                    components.len()
                ),
            });
        }

        let major_number =
            components[0]
                .parse::<u32>()
                .map_err(|error| SolverError::InvalidVersionString {
                    raw: version_string.to_string(),
                    reason: format!("Invalid major version '{}': {error}", components[0]),
                })?;

        let medium_number =
            components[1]
                .parse::<u32>()
                .map_err(|error| SolverError::InvalidVersionString {
                    raw: version_string.to_string(),
                    reason: format!("Invalid medium version '{}': {error}", components[1]),
                })?;

        let minor_number =
            components[2]
                .parse::<u32>()
                .map_err(|error| SolverError::InvalidVersionString {
                    raw: version_string.to_string(),
                    reason: format!("Invalid minor version '{}': {error}", components[2]),
                })?;

        Ok(Self {
            major: major_number,
            medium: medium_number,
            minor: minor_number,
        })
    }

    /// Parses a dependency version constraint string into its base [`PackageVersion`].
    ///
    /// Accepts exact semver (`"6.0.1"`, `"v6.0.1"`), supported constraint prefixes
    /// (`">=6.0.1"`, `"^6.0.1"`, `"~6.0.1"`, `"=6.0.1"`), or wildcard (`"*"`).
    /// Explicitly rejects invalid or unsupported operators (such as `"=<"`, `"<>"`, `"<="`, `">"`, `"<"`).
    ///
    /// # Errors
    /// Returns a [`SolverError::InvalidVersionString`] if the constraint uses an unsupported
    /// operator or fails semantic version parsing.
    /// Parses a version constraint string and returns `(version, constraint_kind)`.
    ///
    /// # Errors
    /// Returns a [`SolverError::InvalidVersionString`] if the constraint uses an unsupported
    /// operator or fails semantic version parsing.
    pub fn parse_constraint_spec(
        constraint: &str,
    ) -> Result<(Self, VersionConstraintKind), SolverError> {
        let trimmed = constraint.trim();
        if trimmed.is_empty() {
            return Err(SolverError::InvalidVersionString {
                raw: constraint.to_string(),
                reason: "Version constraint cannot be empty".to_string(),
            });
        }
        if trimmed == "*" {
            return Ok((Self::new(0, 0, 0), VersionConstraintKind::Any));
        }

        for invalid_op in ["=<", "<>", "<=", "!=", "==", ">", "<"] {
            if let Some(rest) = trimmed.strip_prefix(invalid_op)
                && !(invalid_op == ">" && trimmed.starts_with(">="))
            {
                return Err(SolverError::InvalidVersionString {
                    raw: constraint.to_string(),
                    reason: format!(
                        "Unsupported version constraint operator '{invalid_op}' in '{trimmed}' (did you mean '>={}'?). Use exact semver (e.g. '6.0.1') or supported prefixes ('>=', '^', '~', '=').",
                        rest.trim()
                    ),
                });
            }
        }

        let (kind, version_body) = if let Some(rest) = trimmed.strip_prefix(">=") {
            (VersionConstraintKind::GreaterOrEqual, rest.trim())
        } else if let Some(rest) = trimmed.strip_prefix('^') {
            (VersionConstraintKind::Caret, rest.trim())
        } else if let Some(rest) = trimmed.strip_prefix('~') {
            (VersionConstraintKind::Tilde, rest.trim())
        } else if let Some(rest) = trimmed.strip_prefix('=') {
            (VersionConstraintKind::Exact, rest.trim())
        } else {
            (VersionConstraintKind::Caret, trimmed)
        };

        Ok((Self::parse(version_body)?, kind))
    }

    /// Parses a version constraint string.
    ///
    /// Accepts exact semver (`"6.0.1"`, `"v6.0.1"`), supported constraint prefixes
    /// (`">=6.0.1"`, `"^6.0.1"`, `"~6.0.1"`, `"=6.0.1"`), or wildcard (`"*"`).
    /// Explicitly rejects invalid or unsupported operators (such as `"=<"`, `"<>"`, `"<="`, `">"`, `"<"`).
    ///
    /// # Errors
    /// Returns a [`SolverError::InvalidVersionString`] if the constraint uses an unsupported
    /// operator or fails semantic version parsing.
    pub fn parse_constraint(constraint: &str) -> Result<Self, SolverError> {
        Self::parse_constraint_spec(constraint).map(|(version, _)| version)
    }

    /// Evaluates whether this candidate version satisfies `required` under `kind`.
    #[must_use]
    pub const fn satisfies_constraint(&self, required: &Self, kind: VersionConstraintKind) -> bool {
        match kind {
            VersionConstraintKind::Any => true,
            VersionConstraintKind::Exact => {
                self.major == required.major
                    && self.medium == required.medium
                    && self.minor == required.minor
            }
            VersionConstraintKind::Tilde => {
                self.major == required.major
                    && self.medium == required.medium
                    && self.minor >= required.minor
            }
            VersionConstraintKind::GreaterOrEqual => {
                if self.major != required.major {
                    self.major > required.major
                } else if self.medium != required.medium {
                    self.medium > required.medium
                } else {
                    self.minor >= required.minor
                }
            }
            VersionConstraintKind::Caret => self.is_compatible_with(required),
        }
    }

    /// Evaluates whether this candidate version is backward-compatible with a required minimum version.
    ///
    /// # SemVer Compatibility Rules:
    /// 1. Major version must match exactly (`candidate.major == required.major`).
    /// 2. Medium version must be equal or higher (`candidate.medium >= required.medium`).
    /// 3. If medium version matches, minor version must be equal or higher.
    /// 4. If medium version is strictly higher, any minor version is compatible.
    #[must_use]
    pub const fn is_compatible_with(&self, required: &Self) -> bool {
        if self.major != required.major {
            return false;
        }

        if self.medium < required.medium {
            return false;
        }

        if self.medium == required.medium {
            self.minor >= required.minor
        } else {
            true
        }
    }
}

impl fmt::Display for PackageVersion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.medium, self.minor)
    }
}

/// Controls whether a declared dependency is internal-only (`private`) or
/// re-exported along an unbroken `public` dependency chain to downstream consumers.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum DependencyVisibility {
    /// Internal implementation dependency (default); breaks transitive `public` exposure.
    #[default]
    Private,
    /// Publicly re-exported dependency visible to direct downstream consumers.
    Public,
}

impl DependencyVisibility {
    /// Returns `true` when visibility is `Private`.
    #[must_use]
    pub const fn is_private(&self) -> bool {
        matches!(self, Self::Private)
    }

    /// Returns `true` when visibility is `Public`.
    #[must_use]
    pub const fn is_public(&self) -> bool {
        matches!(self, Self::Public)
    }

    /// Parses `"private"` or `"public"` (case-insensitive).
    #[must_use]
    pub fn parse_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "private" => Some(Self::Private),
            "public" => Some(Self::Public),
            _ => None,
        }
    }
}

impl fmt::Display for DependencyVisibility {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Private => formatter.write_str("private"),
            Self::Public => formatter.write_str("public"),
        }
    }
}

/// A named package dependency requirement (e.g. `raylib@1.2.0`, `raylib-debug@1.2.0`, or `solix@2.0.0#release#e3b0c4...`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct DependencyRequirement {
    /// Package canonical identifier name.
    pub name: String,
    /// Optional requested build profile ("debug", "release", or "test").
    #[serde(default)]
    pub profile: Option<String>,
    /// Required minimum compatible semantic version.
    pub version: PackageVersion,
    /// Exact SHA-256 hex digest of the dependency `.slxb` binary at compile time.
    #[serde(default)]
    pub sha256: String,
    /// Dependency re-export visibility (`private` by default, skipped from serialization when `private`).
    #[serde(default, skip_serializing_if = "DependencyVisibility::is_private")]
    pub visibility: DependencyVisibility,
    /// SemVer constraint operator (`^`, `~`, `=`, `>=`, or `*`).
    #[serde(default)]
    pub constraint_kind: VersionConstraintKind,
}

fn split_trailing_visibility_token(raw: &str) -> (&str, Option<DependencyVisibility>) {
    if let Some((prefix, suffix)) = raw.rsplit_once(':')
        && let Some(vis) = DependencyVisibility::parse_str(suffix)
    {
        return (prefix.trim(), Some(vis));
    }
    (raw.trim(), None)
}

fn is_likely_sha256_token(token: &str) -> bool {
    token.len() >= 16 && token.bytes().all(|byte| byte.is_ascii_hexdigit())
}

impl DependencyRequirement {
    /// Creates a new dependency requirement.
    pub fn new(name: impl Into<String>, version: PackageVersion) -> Self {
        Self {
            name: name.into(),
            profile: None,
            version,
            sha256: String::new(),
            visibility: DependencyVisibility::Private,
            constraint_kind: VersionConstraintKind::Caret,
        }
    }

    /// Associates an explicit build profile (e.g. "debug", "release", "test") with this requirement.
    #[must_use]
    pub fn with_profile(mut self, profile: impl Into<String>) -> Self {
        self.profile = Some(profile.into());
        self
    }

    /// Associates an expected cryptographic SHA-256 checksum with this requirement.
    #[must_use]
    pub fn with_sha256(mut self, sha256: impl Into<String>) -> Self {
        self.sha256 = sha256.into();
        self
    }

    /// Configures dependency re-export visibility (`Public` or `Private`).
    #[must_use]
    pub const fn with_visibility(mut self, visibility: DependencyVisibility) -> Self {
        self.visibility = visibility;
        self
    }

    /// Parses a requirement specification string formatted as:
    /// - `name[-profile]@version` (e.g. `raylib-debug@5.5.0`, `raylib@5.5.0`)
    /// - `name@version#profile` (e.g. `raylib@5.5.0#debug`)
    /// - `name@version#sha256` or `name@version#profile#sha256`
    /// - Any of the above optionally suffixed with `:public` or `:private`
    ///
    /// # Errors
    /// Returns a [`SolverError`] if the format is invalid or version parsing fails.
    pub fn parse(specification: &str) -> Result<Self, SolverError> {
        let initial_trimmed = specification.trim();
        let (trimmed_spec, trailing_vis) = split_trailing_visibility_token(initial_trimmed);
        let parts: Vec<&str> = trimmed_spec.split('@').collect();

        if parts.len() != 2 {
            return Err(SolverError::InvalidVersionString {
                raw: specification.to_string(),
                reason: "Dependency specification must be formatted as 'name[-profile]@version' or 'name@version#profile'".to_string(),
            });
        }

        let raw_name = parts[0].trim();
        if raw_name.is_empty() {
            return Err(SolverError::InvalidVersionString {
                raw: specification.to_string(),
                reason: "Package name cannot be empty".to_string(),
            });
        }

        // Check if colon (':') separates profile, or fallback to -debug, -release, -test profile suffix
        let has_explicit_hash_profile = parts[1].contains('#');
        let (package_name, name_profile) = if let Some((base_name, colon_profile)) =
            raw_name.split_once(':')
        {
            let profile_trimmed = colon_profile.trim();
            if profile_trimmed.is_empty() || profile_trimmed.contains(':') {
                return Err(SolverError::InvalidVersionString {
                    raw: specification.to_string(),
                    reason: "Dependency profile after ':' cannot be empty or malformed".to_string(),
                });
            }
            (base_name.trim(), Some(profile_trimmed.to_string()))
        } else if !has_explicit_hash_profile {
            if let Some(stripped_name) = raw_name.strip_suffix("-debug") {
                (stripped_name, Some("debug".to_string()))
            } else if let Some(stripped_name) = raw_name.strip_suffix("-release") {
                (stripped_name, Some("release".to_string()))
            } else if let Some(stripped_name) = raw_name.strip_suffix("-test") {
                (stripped_name, Some("test".to_string()))
            } else {
                (raw_name, None)
            }
        } else {
            (raw_name, None)
        };

        if package_name.is_empty() {
            return Err(SolverError::InvalidVersionString {
                raw: specification.to_string(),
                reason: "Package name cannot be empty".to_string(),
            });
        }

        // Handle # after version: can be #<profile>, #<sha256>, or #<profile>#<sha256>
        let (version_str_raw, hash_profile, sha256_str) =
            if let Some((version_part, hash_part)) = parts[1].split_once('#') {
                let trimmed_hash = hash_part.trim();
                if trimmed_hash.is_empty() {
                    return Err(SolverError::InvalidVersionString {
                        raw: specification.to_string(),
                        reason: "Empty profile or checksum segment after '#'".to_string(),
                    });
                }
                if let Some((profile_part, sha_part)) = trimmed_hash.split_once('#') {
                    let trimmed_prof = profile_part.trim();
                    let trimmed_sha = sha_part.trim();
                    if trimmed_prof.is_empty() || trimmed_sha.is_empty() {
                        return Err(SolverError::InvalidVersionString {
                            raw: specification.to_string(),
                            reason: "Malformed '#profile#sha256' dependency modifier".to_string(),
                        });
                    }
                    (
                        version_part.trim(),
                        Some(trimmed_prof.to_string()),
                        trimmed_sha.to_string(),
                    )
                } else if !is_likely_sha256_token(trimmed_hash) {
                    (
                        version_part.trim(),
                        Some(trimmed_hash.to_string()),
                        String::new(),
                    )
                } else {
                    (version_part.trim(), None, trimmed_hash.to_string())
                }
            } else {
                (parts[1].trim(), None, String::new())
            };

        // Allow `:public` / `:private` directly on version segment before `#` (e.g. `pkg@1.0.0:public#debug`)
        let (version_without_vis, inline_vis) = split_trailing_visibility_token(version_str_raw);
        let visibility = trailing_vis
            .or(inline_vis)
            .unwrap_or(DependencyVisibility::Private);

        let (version_clean, colon_version_profile) =
            if let Some((clean_ver, profile_after_colon)) = version_without_vis.split_once(':') {
                let profile_trimmed = profile_after_colon.trim();
                if profile_trimmed.is_empty() || profile_trimmed.contains(':') {
                    return Err(SolverError::InvalidVersionString {
                        raw: specification.to_string(),
                        reason: "Invalid trailing ':' profile modifier".to_string(),
                    });
                }
                (clean_ver.trim(), Some(profile_trimmed.to_string()))
            } else {
                (version_without_vis, None)
            };

        // Explicit `#profile` / `:profile` takes precedence over `-debug`/`-release`/`-test` suffix
        // on the package name (which may be part of a package's actual name like `my-test`).
        let effective_profile = hash_profile.or(colon_version_profile).or(name_profile);
        let (parsed_version, constraint_kind) =
            PackageVersion::parse_constraint_spec(version_clean)?;

        Ok(Self {
            name: package_name.to_string(),
            profile: effective_profile,
            version: parsed_version,
            sha256: sha256_str,
            visibility,
            constraint_kind,
        })
    }
}

impl fmt::Display for DependencyRequirement {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let is_standard_profile =
            matches!(self.profile.as_deref(), Some("debug" | "release" | "test"));
        let base_name = if is_standard_profile && let Some(ref profile) = self.profile {
            format!("{}-{}", self.name, profile)
        } else {
            self.name.clone()
        };
        let custom_profile_suffix = if !is_standard_profile && let Some(ref profile) = self.profile
        {
            format!("#{profile}")
        } else {
            String::new()
        };
        let visibility_suffix = if self.visibility.is_public() {
            ":public"
        } else {
            ""
        };
        let constraint_prefix = match self.constraint_kind {
            VersionConstraintKind::Caret => "",
            VersionConstraintKind::Tilde => "~",
            VersionConstraintKind::Exact => "=",
            VersionConstraintKind::GreaterOrEqual => ">=",
            VersionConstraintKind::Any => "",
        };
        let version_display = if matches!(self.constraint_kind, VersionConstraintKind::Any) {
            "*".to_string()
        } else {
            format!("{constraint_prefix}{}", self.version)
        };
        if self.sha256.is_empty() {
            write!(
                formatter,
                "{base_name}@{version_display}{custom_profile_suffix}{visibility_suffix}"
            )
        } else {
            write!(
                formatter,
                "{base_name}@{version_display}{custom_profile_suffix}#{}{visibility_suffix}",
                self.sha256
            )
        }
    }
}

/// The payload returned by a [`ModuleSolver`] when an installed package is resolved.
#[derive(Debug, Clone)]
pub struct SolvedPackage {
    /// Canonical package name.
    pub name: String,
    /// Exact resolved package version.
    pub version: PackageVersion,
    /// Primary compiled bytecode container (.slxb) of the package.
    pub program: BinaryProgram,
    /// Secondary .slxb binaries if bundled inside a .slxarc archive container.
    pub secondary_programs: Vec<BinaryProgram>,
    /// Extracted host-platform native shared libraries (.so / .dll / .dylib) if available.
    pub native_libraries: Vec<PathBuf>,
}

impl SolvedPackage {
    /// Creates a new solved package payload.
    pub fn new(name: impl Into<String>, version: PackageVersion, program: BinaryProgram) -> Self {
        Self {
            name: name.into(),
            version,
            program,
            secondary_programs: Vec::new(),
            native_libraries: Vec::new(),
        }
    }

    /// Appends a secondary binary container.
    #[must_use]
    pub fn with_secondary_program(mut self, program: BinaryProgram) -> Self {
        self.secondary_programs.push(program);
        self
    }

    /// Appends a native shared library path.
    #[must_use]
    pub fn with_native_library(mut self, library_path: PathBuf) -> Self {
        self.native_libraries.push(library_path);
        self
    }
}

/// Errors emitted during package resolution, version solving, or artifact extraction.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SolverError {
    #[error("Invalid version string '{raw}': {reason}")]
    InvalidVersionString { raw: String, reason: String },

    #[error("Package '{name}' was not found in installed packages store")]
    PackageNotFound { name: String },

    #[error(
        "No compatible version found for package '{name}': required minimum {required}, available versions: [{}]",
        available.iter().map(|item| item.to_string()).collect::<Vec<_>>().join(", ")
    )]
    NoCompatibleVersion {
        name: String,
        required: PackageVersion,
        available: Vec<PackageVersion>,
    },

    #[error(
        "Incompatible dependency versions requested for package '{name}' in dependency tree: {first_version} vs {second_version}"
    )]
    IncompatibleVersionsInTree {
        name: String,
        first_version: PackageVersion,
        second_version: PackageVersion,
    },

    #[error("Package store I/O error at '{path}': {reason}")]
    IoError { path: PathBuf, reason: String },

    #[error("Failed to extract package archive: {reason}")]
    ExtractionError { reason: String },
}

/// Pluggable trait for fetching external packages during compilation and runtime.
pub trait ModuleSolver: Send + Sync + fmt::Debug {
    /// Finds and loads the highest installed version of `package_name` that is compatible
    /// with `min_version` (same major, >= medium, and >= minor if same medium).
    fn resolve_compatible(
        &self,
        package_name: &str,
        min_version: PackageVersion,
    ) -> Result<SolvedPackage, SolverError>;

    /// Finds and loads the absolute highest installed version of `package_name`.
    fn resolve_latest(&self, package_name: &str) -> Result<SolvedPackage, SolverError>;

    /// Resolves the highest installed version of `package_name` satisfying an explicit
    /// [`VersionConstraintKind`] constraint (`*`, `^`, `~`, `=`, `>=`).
    fn resolve_constraint(
        &self,
        package_name: &str,
        required_version: PackageVersion,
        constraint_kind: VersionConstraintKind,
    ) -> Result<SolvedPackage, SolverError> {
        match constraint_kind {
            VersionConstraintKind::Any => self.resolve_latest(package_name),
            VersionConstraintKind::Caret => self.resolve_compatible(package_name, required_version),
            VersionConstraintKind::Tilde
            | VersionConstraintKind::Exact
            | VersionConstraintKind::GreaterOrEqual => {
                let candidate = self.resolve_compatible(package_name, required_version)?;
                if candidate
                    .version
                    .satisfies_constraint(&required_version, constraint_kind)
                {
                    Ok(candidate)
                } else {
                    Err(SolverError::NoCompatibleVersion {
                        name: package_name.to_string(),
                        required: required_version,
                        available: vec![candidate.version],
                    })
                }
            }
        }
    }

    /// Resolves a compatible package matching an explicit SHA-256 content digest when present.
    ///
    /// Falls back to [`ModuleSolver::resolve_compatible`] when `expected_sha256` is empty or
    /// no exact digest match is indexed so callers still trigger deterministic checksum diagnostics.
    fn resolve_by_sha256(
        &self,
        package_name: &str,
        min_version: PackageVersion,
        expected_sha256: &str,
    ) -> Result<SolvedPackage, SolverError> {
        let _ = expected_sha256;
        self.resolve_compatible(package_name, min_version)
    }

    /// Returns a sorted list of all available top-level package names in the solver store.
    fn list_packages(&self) -> Vec<String> {
        Vec::new()
    }
}

/// An in-memory [`ModuleSolver`] implementation used for hermetic compiler and runtime testing.
#[derive(Debug, Default, Clone)]
pub struct InMemoryModuleSolver {
    packages: HashMap<String, Vec<SolvedPackage>>,
}

impl InMemoryModuleSolver {
    /// Creates an empty in-memory module solver.
    #[must_use]
    pub fn new() -> Self {
        Self {
            packages: HashMap::new(),
        }
    }

    /// Registers a solved package into the in-memory store.
    pub fn add_package(&mut self, package: SolvedPackage) {
        self.packages
            .entry(package.name.clone())
            .or_default()
            .push(package);
    }

    /// Builder method to register a solved package.
    #[must_use]
    pub fn with_package(mut self, package: SolvedPackage) -> Self {
        self.add_package(package);
        self
    }
}

impl ModuleSolver for InMemoryModuleSolver {
    fn resolve_compatible(
        &self,
        package_name: &str,
        min_version: PackageVersion,
    ) -> Result<SolvedPackage, SolverError> {
        let package_entries =
            self.packages
                .get(package_name)
                .ok_or_else(|| SolverError::PackageNotFound {
                    name: package_name.to_string(),
                })?;

        let mut compatible_entries: Vec<&SolvedPackage> = package_entries
            .iter()
            .filter(|candidate| candidate.version.is_compatible_with(&min_version))
            .collect();

        if compatible_entries.is_empty() {
            let available_versions: Vec<PackageVersion> =
                package_entries.iter().map(|entry| entry.version).collect();
            return Err(SolverError::NoCompatibleVersion {
                name: package_name.to_string(),
                required: min_version,
                available: available_versions,
            });
        }

        compatible_entries.sort_by_key(|entry| entry.version);
        let Some(winning_entry) = compatible_entries.last() else {
            return Err(SolverError::NoCompatibleVersion {
                name: package_name.to_string(),
                required: min_version,
                available: Vec::new(),
            });
        };
        Ok((*winning_entry).clone())
    }

    fn resolve_latest(&self, package_name: &str) -> Result<SolvedPackage, SolverError> {
        let package_entries =
            self.packages
                .get(package_name)
                .ok_or_else(|| SolverError::PackageNotFound {
                    name: package_name.to_string(),
                })?;

        if package_entries.is_empty() {
            return Err(SolverError::PackageNotFound {
                name: package_name.to_string(),
            });
        }

        let mut sorted_entries = package_entries.clone();
        sorted_entries.sort_by_key(|entry| entry.version);
        let winning_entry = sorted_entries
            .last()
            .ok_or_else(|| SolverError::PackageNotFound {
                name: package_name.to_string(),
            })?;
        Ok(winning_entry.clone())
    }

    fn resolve_constraint(
        &self,
        package_name: &str,
        required_version: PackageVersion,
        constraint_kind: VersionConstraintKind,
    ) -> Result<SolvedPackage, SolverError> {
        if constraint_kind == VersionConstraintKind::Any {
            return self.resolve_latest(package_name);
        }
        let package_entries =
            self.packages
                .get(package_name)
                .ok_or_else(|| SolverError::PackageNotFound {
                    name: package_name.to_string(),
                })?;

        let mut matching_entries: Vec<&SolvedPackage> = package_entries
            .iter()
            .filter(|candidate| {
                candidate
                    .version
                    .satisfies_constraint(&required_version, constraint_kind)
            })
            .collect();

        if matching_entries.is_empty() {
            let available_versions: Vec<PackageVersion> =
                package_entries.iter().map(|entry| entry.version).collect();
            return Err(SolverError::NoCompatibleVersion {
                name: package_name.to_string(),
                required: required_version,
                available: available_versions,
            });
        }

        matching_entries.sort_by_key(|entry| entry.version);
        let Some(winning_entry) = matching_entries.last() else {
            return Err(SolverError::NoCompatibleVersion {
                name: package_name.to_string(),
                required: required_version,
                available: Vec::new(),
            });
        };
        Ok((*winning_entry).clone())
    }

    fn resolve_by_sha256(
        &self,
        package_name: &str,
        min_version: PackageVersion,
        expected_sha256: &str,
    ) -> Result<SolvedPackage, SolverError> {
        if !expected_sha256.is_empty()
            && let Some(package_entries) = self.packages.get(package_name)
        {
            let mut matches: Vec<&SolvedPackage> = package_entries
                .iter()
                .filter(|candidate| {
                    candidate.version.is_compatible_with(&min_version)
                        && candidate
                            .program
                            .compute_sha256()
                            .eq_ignore_ascii_case(expected_sha256)
                })
                .collect();
            matches.sort_by_key(|entry| entry.version);
            if let Some(best) = matches.last() {
                return Ok((*best).clone());
            }
        }
        self.resolve_compatible(package_name, min_version)
    }

    fn list_packages(&self) -> Vec<String> {
        let mut package_names: Vec<String> = self.packages.keys().cloned().collect();
        package_names.sort();
        package_names
    }
}

/// Resolves the canonical root directory of the installed packages store.
#[must_use]
pub fn resolve_package_store_dir(override_directory: Option<&Path>) -> PathBuf {
    if let Some(custom_directory) = override_directory {
        return custom_directory.to_path_buf();
    }

    if let Ok(pkg_dir) = std::env::var("SOLIX_PKG_DIR") {
        let trimmed_pkg_dir = pkg_dir.trim();
        if !trimmed_pkg_dir.is_empty() {
            return PathBuf::from(trimmed_pkg_dir);
        }
    }

    if let Ok(home_dir) = std::env::var("SOLIX_HOME") {
        let trimmed_home_dir = home_dir.trim();
        if !trimmed_home_dir.is_empty() {
            return PathBuf::from(trimmed_home_dir).join("packages");
        }
    }

    if cfg!(windows) {
        if let Ok(user_profile) = std::env::var("USERPROFILE") {
            let trimmed_profile = user_profile.trim();
            if !trimmed_profile.is_empty() {
                return PathBuf::from(trimmed_profile)
                    .join(".solix")
                    .join("packages");
            }
        }
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            let trimmed_app_data = local_app_data.trim();
            if !trimmed_app_data.is_empty() {
                return PathBuf::from(trimmed_app_data)
                    .join("solix")
                    .join("packages");
            }
        }
    }

    if let Ok(home_dir) = std::env::var("HOME") {
        let trimmed_home = home_dir.trim();
        if !trimmed_home.is_empty() {
            return PathBuf::from(trimmed_home).join(".solix").join("packages");
        }
    }

    PathBuf::from(".solix").join("packages")
}

/// Resolves the cache directory for extracted native shared libraries.
#[must_use]
pub fn resolve_native_cache_dir(store_directory: &Path) -> PathBuf {
    store_directory
        .parent()
        .map(|parent_path| parent_path.join("cache").join("natives"))
        .unwrap_or_else(|| PathBuf::from(".solix").join("cache").join("natives"))
}

/// Concrete [`ModuleSolver`] resolving packages from the local filesystem package store.
#[derive(Debug, Clone)]
pub struct ClientModuleSolver {
    store_directory: PathBuf,
    native_cache_directory: PathBuf,
    package_cache: std::sync::Arc<dyn crate::cache::PackageCache>,
    verify_checksums: bool,
}

impl Default for ClientModuleSolver {
    fn default() -> Self {
        Self::new()
    }
}

impl ClientModuleSolver {
    /// Creates a client module solver using standard environment directories.
    #[must_use]
    pub fn new() -> Self {
        let store_directory = resolve_package_store_dir(None);
        let native_cache_directory = resolve_native_cache_dir(&store_directory);
        let cache_root = crate::cache::resolve_packages_cache_dir(None);
        Self {
            store_directory,
            native_cache_directory,
            package_cache: std::sync::Arc::new(crate::cache::FilesystemPackageCache::with_root(
                cache_root,
            )),
            verify_checksums: true,
        }
    }

    /// Creates a client module solver with explicit store and native cache directories.
    #[must_use]
    pub fn with_store_dir(store_directory: PathBuf) -> Self {
        let native_cache_directory = resolve_native_cache_dir(&store_directory);
        let cache_root = store_directory.join(".cache").join("packages");
        Self {
            store_directory,
            native_cache_directory,
            package_cache: std::sync::Arc::new(crate::cache::FilesystemPackageCache::with_root(
                cache_root,
            )),
            verify_checksums: true,
        }
    }

    /// Configures whether cryptographic checksums are verified on native shared libraries.
    #[must_use]
    pub fn with_verify_checksums(mut self, verify_checksums: bool) -> Self {
        self.verify_checksums = verify_checksums;
        self
    }

    /// Configures an explicit package extraction cache for this solver.
    #[must_use]
    pub fn with_package_cache(
        mut self,
        package_cache: std::sync::Arc<dyn crate::cache::PackageCache>,
    ) -> Self {
        self.package_cache = package_cache;
        self
    }

    /// Returns the root path of the managed package store.
    #[must_use]
    pub fn store_directory(&self) -> &std::path::Path {
        &self.store_directory
    }

    /// Returns the directory path for extracted native libraries.
    #[must_use]
    pub fn native_cache_directory(&self) -> &std::path::Path {
        &self.native_cache_directory
    }

    /// Returns a reference to the active package extraction cache.
    #[must_use]
    pub fn package_cache(&self) -> &std::sync::Arc<dyn crate::cache::PackageCache> {
        &self.package_cache
    }

    /// Scans the package store for all installed candidate entries matching both profile-aware
    /// (`<name>-<profile>@<version>`) and legacy (`<name>/<version>/`) layouts.
    fn scan_all_installed_candidates(&self) -> Vec<InstalledCandidate> {
        let mut candidates = Vec::new();
        if !self.store_directory.exists() || !self.store_directory.is_dir() {
            return candidates;
        }

        let read_dir_result = match fs::read_dir(&self.store_directory) {
            Ok(entries) => entries,
            Err(_) => return candidates,
        };

        for entry_result in read_dir_result.flatten() {
            let entry_path = entry_result.path();
            if !entry_path.is_dir() {
                continue;
            }

            let entry_name = entry_path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();

            if entry_name.starts_with('.') || entry_name == "registry.json" || entry_name == "cache"
            {
                continue;
            }

            // Case 1: Layout `<name>-<profile>@<version>` or `<name>@<version>`
            if let Some((name_part, version_str)) = entry_name.split_once('@')
                && let Ok(parsed_version) = PackageVersion::parse(version_str)
            {
                let (pkg_name, profile) = if let Some(base) = name_part.strip_suffix("-debug") {
                    (base.to_string(), "debug".to_string())
                } else if let Some(base) = name_part.strip_suffix("-release") {
                    (base.to_string(), "release".to_string())
                } else if let Some(base) = name_part.strip_suffix("-test") {
                    (base.to_string(), "test".to_string())
                } else {
                    (name_part.to_string(), "release".to_string())
                };

                if pkg_name != name_part && !pkg_name.is_empty() {
                    candidates.push(InstalledCandidate {
                        package_name: name_part.to_string(),
                        profile: "release".to_string(),
                        version: parsed_version,
                        dir_path: entry_path.clone(),
                    });
                }
                candidates.push(InstalledCandidate {
                    package_name: pkg_name,
                    profile,
                    version: parsed_version,
                    dir_path: entry_path,
                });
                continue;
            }

            // Case 2: Legacy layout `<name>/<version>/`
            if let Ok(version_dir_entries) = fs::read_dir(&entry_path) {
                for version_entry_result in version_dir_entries.flatten() {
                    let version_entry_path = version_entry_result.path();
                    if !version_entry_path.is_dir() {
                        continue;
                    }
                    let version_folder_name = version_entry_path
                        .file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_default();
                    if let Ok(parsed_version) = PackageVersion::parse(&version_folder_name) {
                        candidates.push(InstalledCandidate {
                            package_name: entry_name.clone(),
                            profile: "release".to_string(),
                            version: parsed_version,
                            dir_path: version_entry_path,
                        });
                    }
                }
            }
        }

        candidates
    }

    /// Scans the package store for all installed versions of `package_name`, applying deterministic
    /// profile fallback (`release` -> `debug` -> `test`) when no explicit profile is requested.
    fn scan_installed_versions(
        &self,
        package_name: &str,
        requested_profile: Option<&str>,
    ) -> Result<Vec<(PackageVersion, PathBuf)>, SolverError> {
        let all_candidates = self.scan_all_installed_candidates();
        let matching_pkg_candidates: Vec<InstalledCandidate> = all_candidates
            .into_iter()
            .filter(|candidate| candidate.package_name == package_name)
            .collect();

        if matching_pkg_candidates.is_empty() {
            return Err(SolverError::PackageNotFound {
                name: package_name.to_string(),
            });
        }

        if let Some(target_profile) = requested_profile {
            let profile_candidates: Vec<(PackageVersion, PathBuf)> = matching_pkg_candidates
                .into_iter()
                .filter(|candidate| candidate.profile == target_profile)
                .map(|candidate| (candidate.version, candidate.dir_path))
                .collect();
            if profile_candidates.is_empty() {
                return Err(SolverError::PackageNotFound {
                    name: format!("{package_name}-{target_profile}"),
                });
            }
            return Ok(profile_candidates);
        }

        // Profile fallback order: release -> debug -> test
        for fallback_profile in ["release", "debug", "test"] {
            let candidates_for_profile: Vec<(PackageVersion, PathBuf)> = matching_pkg_candidates
                .iter()
                .filter(|candidate| candidate.profile == fallback_profile)
                .map(|candidate| (candidate.version, candidate.dir_path.clone()))
                .collect();
            if !candidates_for_profile.is_empty() {
                return Ok(candidates_for_profile);
            }
        }

        let fallback_all: Vec<(PackageVersion, PathBuf)> = matching_pkg_candidates
            .into_iter()
            .map(|candidate| (candidate.version, candidate.dir_path))
            .collect();
        Ok(fallback_all)
    }

    /// Loads a package from its version directory containing `<name>.slxarc` or `<name>.slxb`.
    fn load_package_from_dir(
        &self,
        package_name: &str,
        version: PackageVersion,
        version_dir: &std::path::Path,
    ) -> Result<SolvedPackage, SolverError> {
        let mut archive_candidate = version_dir.join(format!("{package_name}.slxp"));
        if !archive_candidate.exists() {
            archive_candidate = version_dir.join(format!("{package_name}.slxarc"));
        }
        let mut slxb_candidate = version_dir.join(format!("{package_name}.slxb"));

        if !archive_candidate.exists()
            && !slxb_candidate.exists()
            && let Ok(dir_entries) = fs::read_dir(version_dir)
        {
            for entry_result in dir_entries.flatten() {
                let file_path = entry_result.path();
                if file_path.is_file() {
                    if file_path
                        .extension()
                        .is_some_and(|ext| ext == "slxp" || ext == "slxarc")
                    {
                        archive_candidate = file_path;
                        break;
                    } else if file_path.extension().is_some_and(|ext| ext == "slxb") {
                        slxb_candidate = file_path;
                        break;
                    }
                }
            }
        }

        if archive_candidate.exists() {
            let folder_raw = version_dir
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| format!("{package_name}-{version}"));
            let extraction_folder_name = if folder_raw.starts_with(package_name) {
                folder_raw
            } else {
                format!("{package_name}-{folder_raw}")
            };
            let extraction_target = self.native_cache_directory.join(extraction_folder_name);

            // 1. Check authenticated extraction cache first to avoid re-inflating archive
            if let Ok(Some(cached_program)) =
                self.package_cache
                    .get_cached_binary(package_name, version, &archive_candidate)
            {
                let inspection_opt = crate::project::SlxpPackage::inspect(&archive_candidate).ok();
                let manifest_opt = inspection_opt
                    .as_ref()
                    .and_then(|insp| insp.manifest.as_ref());
                let has_secondary_binaries = inspection_opt.as_ref().is_some_and(|insp| {
                    insp.file_entries.iter().any(|entry| {
                        entry.path.starts_with("lib/") && entry.path.ends_with(".slxb")
                    })
                });
                let empty_checksums = std::collections::HashMap::new();
                let manifest_checksums = manifest_opt
                    .map(|manifest| &manifest.native_library_checksums)
                    .unwrap_or(&empty_checksums);

                if !has_secondary_binaries {
                    let mut discovered_libs = Vec::new();
                    let candidate_dirs = [
                        &extraction_target,
                        &extraction_target.join("bin"),
                        &extraction_target.join("lib"),
                    ];
                    for candidate_dir in candidate_dirs {
                        if candidate_dir.exists()
                            && candidate_dir.is_dir()
                            && let Ok(entries) = std::fs::read_dir(candidate_dir)
                        {
                            for entry in entries.flatten() {
                                let entry_path = entry.path();
                                let entry_name = entry.file_name();
                                let entry_name_str = entry_name.to_string_lossy();
                                if entry_name_str.starts_with('.')
                                    || entry_name_str.ends_with(".tmp")
                                {
                                    continue;
                                }
                                if entry_path.is_file()
                                    && entry_path
                                        .extension()
                                        .and_then(|ext| ext.to_str())
                                        .is_some_and(|ext_str| {
                                            ext_str.eq_ignore_ascii_case("so")
                                                || ext_str.eq_ignore_ascii_case("dll")
                                                || ext_str.eq_ignore_ascii_case("dylib")
                                        })
                                {
                                    let is_declared =
                                        cached_program.dynamic_libraries.iter().any(|declared| {
                                            crate::project::matches_declared_dynamic_library(
                                                &entry_name_str,
                                                declared,
                                            )
                                        });
                                    if crate::project::is_solix_native_module_name(&entry_name_str)
                                        || is_declared
                                    {
                                        discovered_libs.push(entry_path);
                                    }
                                }
                            }
                        }
                    }

                    let has_program_checksum = self.verify_checksums
                        && cached_program
                            .native_library_checksums
                            .keys()
                            .any(|key| crate::project::native_checksum_key_applies_to_host(key));
                    let has_manifest_checksum = self.verify_checksums
                        && manifest_checksums
                            .keys()
                            .any(|key| crate::project::native_checksum_key_applies_to_host(key));
                    let needs_host_natives = has_program_checksum
                        || has_manifest_checksum
                        || inspection_opt
                            .as_ref()
                            .is_some_and(|insp| !insp.native_libraries.is_empty());

                    let expected_checksums_satisfied = (!has_program_checksum
                        && !has_manifest_checksum)
                        || (!discovered_libs.is_empty()
                            && discovered_libs.iter().all(|lib_path| {
                                let file_name = lib_path
                                    .file_name()
                                    .and_then(|name| name.to_str())
                                    .unwrap_or("");
                                crate::project::resolve_expected_native_checksum(
                                    manifest_checksums,
                                    file_name,
                                    None,
                                )
                                .or_else(|| {
                                    crate::project::resolve_expected_native_checksum(
                                        &cached_program.native_library_checksums,
                                        file_name,
                                        None,
                                    )
                                })
                                .is_some_and(|expected_hash| {
                                    crate::hash::sha256_file(lib_path)
                                        .is_ok_and(|actual_hash| actual_hash == expected_hash)
                                })
                            }));

                    let cache_valid = (!needs_host_natives || !discovered_libs.is_empty())
                        && expected_checksums_satisfied;

                    if cache_valid {
                        if let Some(manifest) = manifest_opt {
                            crate::project::validate_archive_host_compatibility(
                                manifest,
                                &archive_candidate.display().to_string(),
                            )
                            .map_err(|error| {
                                SolverError::ExtractionError {
                                    reason: format!(
                                        "Archive compatibility check failed for '{}': {error}",
                                        archive_candidate.display()
                                    ),
                                }
                            })?;
                        }
                        let mut solved_package =
                            SolvedPackage::new(package_name, version, cached_program);
                        for lib_path in discovered_libs {
                            solved_package = solved_package.with_native_library(lib_path);
                        }
                        return Ok(solved_package);
                    }
                }
            }

            // 2. Cache miss: extract archive from scratch
            let loaded_archive = crate::project::SlxpPackage::extract_and_load(
                &archive_candidate,
                &extraction_target,
            )
            .map_err(|error| SolverError::ExtractionError {
                reason: format!(
                    "Failed to extract '{package_name}' archive at '{}': {error}",
                    archive_candidate.display()
                ),
            })?;

            let primary_program = loaded_archive.binaries.into_iter().next().ok_or_else(|| {
                SolverError::ExtractionError {
                    reason: format!(
                        "Archive '{}' does not contain a primary binary",
                        archive_candidate.display()
                    ),
                }
            })?;

            let raw_primary_bytes = loaded_archive.raw_binary_bytes.into_iter().next();

            // 3. Populate authenticated extraction cache with verbatim raw bytes
            // so `content_sha256` matches between cache miss and subsequent cache hits.
            if let Some(primary_bytes) = raw_primary_bytes {
                let _ = self.package_cache.put_cached_binary(
                    package_name,
                    version,
                    &archive_candidate,
                    &primary_program,
                    &primary_bytes,
                );
            }

            let mut solved_package = SolvedPackage::new(package_name, version, primary_program);
            for secondary in loaded_archive.secondary_binaries {
                solved_package = solved_package.with_secondary_program(secondary);
            }
            for native_lib in loaded_archive.native_libraries {
                solved_package = solved_package.with_native_library(native_lib);
            }

            Ok(solved_package)
        } else if slxb_candidate.exists() {
            let binary_bytes =
                std::fs::read(&slxb_candidate).map_err(|error| SolverError::IoError {
                    path: slxb_candidate.clone(),
                    reason: error.to_string(),
                })?;

            let program = BinaryProgram::from_bytes(&binary_bytes).map_err(|error| {
                SolverError::ExtractionError {
                    reason: format!(
                        "Failed to deserialize binary at '{}': {error}",
                        slxb_candidate.display()
                    ),
                }
            })?;

            Ok(SolvedPackage::new(package_name, version, program))
        } else {
            Err(SolverError::IoError {
                path: version_dir.to_path_buf(),
                reason: format!(
                    "Neither '{package_name}.slxarc' nor '{package_name}.slxb' found in '{}'",
                    version_dir.display()
                ),
            })
        }
    }
}

/// Ranks installed package directories of equal version so unqualified lookups are deterministic.
///
/// Preference order: explicit profile layout (`<name>-release@` > legacy `<name>/<ver>` > `-test@` > `-debug@`).
fn installed_profile_rank(directory: &Path) -> u8 {
    let directory_name = directory
        .file_name()
        .or_else(|| directory.parent().and_then(Path::file_name))
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name_before_at = directory_name
        .split_once('@')
        .map(|(prefix, _)| prefix)
        .unwrap_or(&directory_name);
    if name_before_at.ends_with("-release") {
        3
    } else if name_before_at.ends_with("-test") {
        1
    } else if name_before_at.ends_with("-debug") {
        0
    } else {
        2
    }
}

/// Helper struct for discovered package directories in the package store.
#[derive(Debug, Clone)]
struct InstalledCandidate {
    pub package_name: String,
    pub profile: String,
    pub version: PackageVersion,
    pub dir_path: PathBuf,
}

impl ClientModuleSolver {
    fn resolve_compatible_entry(
        &self,
        package_name: &str,
        min_version: PackageVersion,
    ) -> Result<(String, PackageVersion, PathBuf), SolverError> {
        let (base_name, req_profile) = if let Some(stripped) = package_name.strip_suffix("-debug") {
            (stripped, Some("debug"))
        } else if let Some(stripped) = package_name.strip_suffix("-release") {
            (stripped, Some("release"))
        } else if let Some(stripped) = package_name.strip_suffix("-test") {
            (stripped, Some("test"))
        } else {
            (package_name, None)
        };

        let discovered_versions = self.scan_installed_versions(base_name, req_profile)?;

        let mut compatible_versions: Vec<(PackageVersion, PathBuf)> = discovered_versions
            .into_iter()
            .filter(|(version, _)| version.is_compatible_with(&min_version))
            .collect();

        if compatible_versions.is_empty() {
            let available_versions = self
                .scan_installed_versions(base_name, req_profile)?
                .into_iter()
                .map(|(version, _)| version)
                .collect();
            return Err(SolverError::NoCompatibleVersion {
                name: package_name.to_string(),
                required: min_version,
                available: available_versions,
            });
        }

        compatible_versions.sort_by(|(version_a, dir_a), (version_b, dir_b)| {
            version_a
                .cmp(version_b)
                .then_with(|| installed_profile_rank(dir_a).cmp(&installed_profile_rank(dir_b)))
                .then_with(|| dir_a.cmp(dir_b))
        });
        let Some((winning_version, winning_dir)) = compatible_versions.last() else {
            return Err(SolverError::PackageNotFound {
                name: package_name.to_string(),
            });
        };

        Ok((base_name.to_string(), *winning_version, winning_dir.clone()))
    }

    /// Resolves the `.slxarc` or `.slxb` container path for a compatible installed package.
    /// Resolves the `.slxarc` or `.slxb` container path matching `exact_version` literally,
    /// without upgrading to a higher compatible version.
    pub fn resolve_exact_container_path(
        &self,
        package_name: &str,
        exact_version: PackageVersion,
    ) -> Result<(PackageVersion, PathBuf), SolverError> {
        let (base_name, req_profile) = if let Some(stripped) = package_name.strip_suffix("-debug") {
            (stripped, Some("debug"))
        } else if let Some(stripped) = package_name.strip_suffix("-release") {
            (stripped, Some("release"))
        } else if let Some(stripped) = package_name.strip_suffix("-test") {
            (stripped, Some("test"))
        } else {
            (package_name, None)
        };
        let mut exact_dirs: Vec<PathBuf> = self
            .scan_installed_versions(base_name, req_profile)?
            .into_iter()
            .filter(|(version, _)| *version == exact_version)
            .map(|(_, dir)| dir)
            .collect();
        if exact_dirs.is_empty() {
            return Err(SolverError::NoCompatibleVersion {
                name: package_name.to_string(),
                required: exact_version,
                available: self
                    .scan_installed_versions(base_name, req_profile)?
                    .into_iter()
                    .map(|(version, _)| version)
                    .collect(),
            });
        }
        exact_dirs.sort_by(|dir_a, dir_b| {
            installed_profile_rank(dir_a)
                .cmp(&installed_profile_rank(dir_b))
                .then_with(|| dir_a.cmp(dir_b))
        });
        let Some(winning_dir) = exact_dirs.last() else {
            return Err(SolverError::PackageNotFound {
                name: package_name.to_string(),
            });
        };
        let container_path =
            Self::find_container_in_dir(base_name, winning_dir).ok_or_else(|| {
                SolverError::PackageNotFound {
                    name: package_name.to_string(),
                }
            })?;
        Ok((exact_version, container_path))
    }

    fn find_container_in_dir(base_name: &str, winning_dir: &Path) -> Option<PathBuf> {
        let exact_arc = winning_dir.join(format!("{base_name}.slxarc"));
        if exact_arc.exists() {
            return Some(exact_arc);
        }
        let exact_slxb = winning_dir.join(format!("{base_name}.slxb"));
        if exact_slxb.exists() {
            return Some(exact_slxb);
        }
        if let Ok(entries) = fs::read_dir(winning_dir) {
            for entry in entries.flatten() {
                let candidate = entry.path();
                if candidate.is_file()
                    && candidate
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .is_some_and(|ext_str| {
                            ext_str.eq_ignore_ascii_case("slxarc")
                                || ext_str.eq_ignore_ascii_case("slxb")
                        })
                {
                    return Some(candidate);
                }
            }
        }
        None
    }

    pub fn resolve_container_path(
        &self,
        package_name: &str,
        min_version: PackageVersion,
    ) -> Result<PathBuf, SolverError> {
        let (base_name, _, winning_dir) =
            self.resolve_compatible_entry(package_name, min_version)?;
        Self::find_container_in_dir(&base_name, &winning_dir).ok_or_else(|| {
            SolverError::PackageNotFound {
                name: package_name.to_string(),
            }
        })
    }
}

impl ModuleSolver for ClientModuleSolver {
    fn resolve_compatible(
        &self,
        package_name: &str,
        min_version: PackageVersion,
    ) -> Result<SolvedPackage, SolverError> {
        let (base_name, winning_version, winning_dir) =
            self.resolve_compatible_entry(package_name, min_version)?;

        self.load_package_from_dir(&base_name, winning_version, &winning_dir)
    }

    fn resolve_latest(&self, package_name: &str) -> Result<SolvedPackage, SolverError> {
        let (base_name, req_profile) = if let Some(stripped) = package_name.strip_suffix("-debug") {
            (stripped, Some("debug"))
        } else if let Some(stripped) = package_name.strip_suffix("-release") {
            (stripped, Some("release"))
        } else if let Some(stripped) = package_name.strip_suffix("-test") {
            (stripped, Some("test"))
        } else {
            (package_name, None)
        };

        let mut discovered_versions = self.scan_installed_versions(base_name, req_profile)?;
        discovered_versions.sort_by(|(version_a, dir_a), (version_b, dir_b)| {
            version_a
                .cmp(version_b)
                .then_with(|| installed_profile_rank(dir_a).cmp(&installed_profile_rank(dir_b)))
                .then_with(|| dir_a.cmp(dir_b))
        });

        let Some((winning_version, winning_dir)) = discovered_versions.last() else {
            return Err(SolverError::PackageNotFound {
                name: package_name.to_string(),
            });
        };

        self.load_package_from_dir(base_name, *winning_version, winning_dir)
    }

    fn resolve_constraint(
        &self,
        package_name: &str,
        required_version: PackageVersion,
        constraint_kind: VersionConstraintKind,
    ) -> Result<SolvedPackage, SolverError> {
        if constraint_kind == VersionConstraintKind::Any {
            return self.resolve_latest(package_name);
        }
        let (base_name, req_profile) = if let Some(stripped) = package_name.strip_suffix("-debug") {
            (stripped, Some("debug"))
        } else if let Some(stripped) = package_name.strip_suffix("-release") {
            (stripped, Some("release"))
        } else if let Some(stripped) = package_name.strip_suffix("-test") {
            (stripped, Some("test"))
        } else {
            (package_name, None)
        };

        let discovered_versions = self.scan_installed_versions(base_name, req_profile)?;
        let mut matching_versions: Vec<(PackageVersion, PathBuf)> = discovered_versions
            .iter()
            .filter(|(version, _)| version.satisfies_constraint(&required_version, constraint_kind))
            .cloned()
            .collect();

        if matching_versions.is_empty() {
            let available_versions: Vec<PackageVersion> = discovered_versions
                .into_iter()
                .map(|(ver, _)| ver)
                .collect();
            return Err(SolverError::NoCompatibleVersion {
                name: package_name.to_string(),
                required: required_version,
                available: available_versions,
            });
        }

        matching_versions.sort_by(|(version_a, dir_a), (version_b, dir_b)| {
            version_a
                .cmp(version_b)
                .then_with(|| installed_profile_rank(dir_a).cmp(&installed_profile_rank(dir_b)))
                .then_with(|| dir_a.cmp(dir_b))
        });

        let Some((winning_version, winning_dir)) = matching_versions.last() else {
            return Err(SolverError::NoCompatibleVersion {
                name: package_name.to_string(),
                required: required_version,
                available: Vec::new(),
            });
        };

        self.load_package_from_dir(base_name, *winning_version, winning_dir)
    }

    fn resolve_by_sha256(
        &self,
        package_name: &str,
        min_version: PackageVersion,
        expected_sha256: &str,
    ) -> Result<SolvedPackage, SolverError> {
        if !expected_sha256.is_empty() {
            let (base_name, req_profile) =
                if let Some(stripped) = package_name.strip_suffix("-debug") {
                    (stripped, Some("debug"))
                } else if let Some(stripped) = package_name.strip_suffix("-release") {
                    (stripped, Some("release"))
                } else if let Some(stripped) = package_name.strip_suffix("-test") {
                    (stripped, Some("test"))
                } else {
                    (package_name, None)
                };
            let mut matching_candidates: Vec<(PackageVersion, PathBuf)> = self
                .scan_all_installed_candidates()
                .into_iter()
                .filter(|candidate| {
                    candidate.package_name == base_name
                        && req_profile.is_none_or(|prof| candidate.profile == prof)
                        && candidate.version.is_compatible_with(&min_version)
                })
                .map(|candidate| (candidate.version, candidate.dir_path))
                .collect();
            matching_candidates.sort_by(|(version_a, dir_a), (version_b, dir_b)| {
                version_b
                    .cmp(version_a)
                    .then_with(|| installed_profile_rank(dir_b).cmp(&installed_profile_rank(dir_a)))
            });
            for (candidate_version, candidate_dir) in matching_candidates {
                if let Ok(candidate_pkg) =
                    self.load_package_from_dir(base_name, candidate_version, &candidate_dir)
                    && candidate_pkg
                        .program
                        .compute_sha256()
                        .eq_ignore_ascii_case(expected_sha256)
                {
                    return Ok(candidate_pkg);
                }
            }
        }
        self.resolve_compatible(package_name, min_version)
    }

    fn list_packages(&self) -> Vec<String> {
        let all_candidates = self.scan_all_installed_candidates();
        let mut package_names: Vec<String> = all_candidates
            .into_iter()
            .map(|candidate| candidate.package_name)
            .collect();
        package_names.sort();
        package_names.dedup();
        package_names
    }
}
