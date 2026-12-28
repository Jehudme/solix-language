//! Cross-platform package registry descriptor and manifest (`registry.json`).

#![forbid(unsafe_code)]

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use solix_common::bytecode::BinaryProgram;
use solix_common::hash::{sha256_file, sha256_hex};
use solix_common::solver::PackageVersion;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

fn default_schema_version() -> u32 {
    1
}

/// Metadata record for an installed package registered in `$SOLIX_PKG_DIR/registry.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageRecord {
    /// Canonical package name.
    pub name: String,
    /// Semantic version string (e.g. "2.0.0").
    pub version: String,
    /// Container format kind ("slxb" or "slxarc").
    pub kind: String,
    /// Compilation target kind ("executable" or "library").
    #[serde(default)]
    pub target_kind: solix_common::TargetKind,
    /// Recorded build profile ("debug", "release", or "test").
    pub build_profile: String,
    /// Cryptographic SHA-256 digest of the installed binary or archive artifact.
    pub sha256: String,
    /// File size in bytes of the installed package artifact.
    pub size_bytes: u64,
    /// Installation Unix epoch timestamp in seconds.
    pub installed_at_unix_secs: u64,
    /// Human-readable ISO 8601 UTC timestamp string.
    pub installed_at_iso8601: String,
    /// Optional filesystem path to the original source project directory for rebuilding.
    #[serde(default, alias = "source_project_dir")]
    pub source: Option<PathBuf>,
    /// Filesystem path to the installed package artifact in the store.
    pub artifact_path: PathBuf,
    /// Cryptographic SHA-256 digests of bundled native shared libraries.
    #[serde(default)]
    pub native_libraries: HashMap<String, String>,
    /// Package description summary.
    #[serde(default)]
    pub description: String,
    /// SPDX license identifier.
    #[serde(default)]
    pub license: String,
    /// Author / maintainer names.
    #[serde(default)]
    pub authors: Vec<String>,
    /// Target platforms supported by this package container (e.g. "universal" or canonical platform IDs).
    #[serde(default)]
    pub platforms: Vec<String>,
}

/// Package registry container representing `$SOLIX_PKG_DIR/registry.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageRegistry {
    /// Registry schema format version.
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    /// Registered package entries.
    #[serde(default)]
    pub packages: Vec<PackageRecord>,
    /// Absolute filesystem path to the managed `registry.json` file.
    #[serde(skip)]
    registry_file_path: PathBuf,
}

impl Default for PackageRegistry {
    fn default() -> Self {
        Self {
            schema_version: default_schema_version(),
            packages: Vec::new(),
            registry_file_path: PathBuf::new(),
        }
    }
}

impl PackageRegistry {
    /// Constructs a clean, empty package registry targeting the specified package store directory.
    pub fn new_empty(store_directory: &Path) -> Self {
        Self {
            schema_version: default_schema_version(),
            packages: Vec::new(),
            registry_file_path: store_directory.join("registry.json"),
        }
    }

    /// Loads `$SOLIX_PKG_DIR/registry.json` or creates a new one, self-healing by
    /// backfilling any installed packages present on disk but missing from the manifest.
    pub fn load_or_sync(store_directory: &Path) -> Result<Self> {
        let registry_path = store_directory.join("registry.json");
        let mut registry = if registry_path.exists() {
            let manifest_content = fs::read_to_string(&registry_path).with_context(|| {
                format!(
                    "Failed to read package registry at '{}'",
                    registry_path.display()
                )
            })?;
            let mut parsed_registry: PackageRegistry = serde_json::from_str(&manifest_content)
                .with_context(|| {
                    format!(
                        "Failed to parse package registry JSON at '{}'",
                        registry_path.display()
                    )
                })?;
            parsed_registry.registry_file_path = registry_path.clone();

            for package_record in &mut parsed_registry.packages {
                if package_record.platforms.is_empty() {
                    if package_record.native_libraries.is_empty() {
                        package_record.platforms = vec!["universal".to_string()];
                    } else {
                        let mut extracted_targets: Vec<String> = Vec::new();
                        for library_key in package_record.native_libraries.keys() {
                            let clean_key = library_key.trim_start_matches('/');
                            let stripped_prefix = clean_key
                                .strip_prefix("bin/")
                                .or_else(|| clean_key.strip_prefix("lib/"));
                            if let Some(tail_path) = stripped_prefix
                                && let Some((target_segment, _)) = tail_path.split_once('/')
                            {
                                let normalized_target =
                                    solix_common::project::normalize_platform_token(target_segment);
                                if !normalized_target.is_empty()
                                    && !extracted_targets.contains(&normalized_target)
                                {
                                    extracted_targets.push(normalized_target);
                                }
                            }
                        }
                        if extracted_targets.is_empty() {
                            package_record.platforms = vec!["universal".to_string()];
                        } else {
                            extracted_targets.sort();
                            package_record.platforms = extracted_targets;
                        }
                    }
                }
            }

            parsed_registry
        } else {
            Self {
                schema_version: default_schema_version(),
                packages: Vec::new(),
                registry_file_path: registry_path.clone(),
            }
        };

        // Automatic self-healing: prune missing entries and scan store directory for unlisted packages
        let mut modified = false;
        let prev_len = registry.packages.len();
        registry
            .packages
            .retain(|record| record.artifact_path.exists());
        if registry.packages.len() != prev_len {
            modified = true;
        }
        if store_directory.exists()
            && store_directory.is_dir()
            && let Ok(store_entries) = fs::read_dir(store_directory)
        {
            for entry_result in store_entries.flatten() {
                let entry_path = entry_result.path();
                if !entry_path.is_dir() {
                    continue;
                }
                let entry_name = entry_result.file_name().to_string_lossy().to_string();
                if entry_name.starts_with('.')
                    || entry_name == "registry.json"
                    || entry_name == "cache"
                {
                    continue;
                }

                // Case 1: Folder name `<name>-<profile>@<version>` or `<name>@<version>`
                if let Some((name_part, version_string)) = entry_name.split_once('@')
                    && PackageVersion::parse(version_string).is_ok()
                {
                    let (package_name, profile_string) =
                        if let Some(base) = name_part.strip_suffix("-debug") {
                            (base.to_string(), "debug".to_string())
                        } else if let Some(base) = name_part.strip_suffix("-release") {
                            (base.to_string(), "release".to_string())
                        } else if let Some(base) = name_part.strip_suffix("-test") {
                            (base.to_string(), "test".to_string())
                        } else {
                            (name_part.to_string(), "release".to_string())
                        };

                    let already_registered = registry.packages.iter().any(|existing| {
                        existing.name == package_name
                            && existing.build_profile == profile_string
                            && existing.version == version_string
                    });

                    if !already_registered
                        && let Some(backfilled_record) = backfill_package_from_dir(
                            &package_name,
                            &profile_string,
                            version_string,
                            &entry_path,
                        )
                    {
                        registry.packages.push(backfilled_record);
                        modified = true;
                    }
                    continue;
                }

                // Case 2: Legacy layout `<name>/<version>/`
                if let Ok(version_dir_entries) = fs::read_dir(&entry_path) {
                    for version_entry_result in version_dir_entries.flatten() {
                        let version_dir = version_entry_result.path();
                        if !version_dir.is_dir() {
                            continue;
                        }
                        let version_string = version_entry_result
                            .file_name()
                            .to_string_lossy()
                            .to_string();
                        if PackageVersion::parse(&version_string).is_err() {
                            continue;
                        }

                        let already_registered = registry.packages.iter().any(|existing| {
                            existing.name == entry_name && existing.version == version_string
                        });

                        if !already_registered
                            && let Some(backfilled_record) = backfill_package_from_dir(
                                &entry_name,
                                "release",
                                &version_string,
                                &version_dir,
                            )
                        {
                            registry.packages.push(backfilled_record);
                            modified = true;
                        }
                    }
                }
            }
        }

        if modified || !registry_path.exists() {
            registry.save()?;
        }

        Ok(registry)
    }

    /// Atomically writes the package registry manifest to disk.
    pub fn save(&self) -> Result<()> {
        if self.registry_file_path.as_os_str().is_empty() {
            return Ok(());
        }

        if let Some(parent_directory) = self.registry_file_path.parent() {
            fs::create_dir_all(parent_directory).with_context(|| {
                format!(
                    "Failed to create registry directory '{}'",
                    parent_directory.display()
                )
            })?;
        }

        let json_string =
            serde_json::to_string_pretty(self).context("Failed to serialize registry manifest")?;

        static TEMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let temp_id = TEMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let temporary_path = self.registry_file_path.with_extension(format!(
            "json.tmp.{}.{}",
            std::process::id(),
            temp_id
        ));

        let write_result = (|| -> Result<()> {
            let mut file_handle = File::create(&temporary_path).with_context(|| {
                format!(
                    "Failed to create temporary registry file at '{}'",
                    temporary_path.display()
                )
            })?;
            file_handle
                .write_all(json_string.as_bytes())
                .context("Failed to write registry content")?;
            file_handle
                .flush()
                .context("Failed to flush registry file")?;
            Ok(())
        })();
        if let Err(err) = write_result {
            let _ = fs::remove_file(&temporary_path);
            return Err(err);
        }

        if let Err(rename_err) = fs::rename(&temporary_path, &self.registry_file_path) {
            let _ = fs::remove_file(&temporary_path);
            return Err(rename_err).with_context(|| {
                format!(
                    "Failed to rename temporary registry file to '{}'",
                    self.registry_file_path.display()
                )
            });
        }

        Ok(())
    }

    /// Finds a registered package record by exact name, optional profile, and optional version.
    /// When profile is omitted, prefers "release", falling back to "debug", then "test".
    /// When version is omitted, finds the highest SemVer version.
    #[must_use]
    pub fn get(
        &self,
        package_spec: &str,
        requested_version: Option<&str>,
    ) -> Option<&PackageRecord> {
        let (package_name, spec_profile, spec_version) = parse_package_spec(package_spec);
        let target_version_ref = requested_version.or(spec_version.as_deref());

        let mut matching_records: Vec<&PackageRecord> = self
            .packages
            .iter()
            .filter(|record| record.name == package_name)
            .collect();

        if let Some(ref profile) = spec_profile {
            matching_records.retain(|record| &record.build_profile == profile);
        } else {
            // Apply profile fallback: release -> debug -> test
            let has_release = matching_records
                .iter()
                .any(|record| record.build_profile == "release");
            let has_debug = matching_records
                .iter()
                .any(|record| record.build_profile == "debug");
            if has_release {
                matching_records.retain(|record| record.build_profile == "release");
            } else if has_debug {
                matching_records.retain(|record| record.build_profile == "debug");
            }
        }

        if let Some(target_version) = target_version_ref {
            matching_records
                .into_iter()
                .find(|record| record.version == target_version)
        } else {
            matching_records.sort_by(|record_alpha, record_beta| {
                let parsed_alpha = PackageVersion::parse(&record_alpha.version).ok();
                let parsed_beta = PackageVersion::parse(&record_beta.version).ok();
                parsed_alpha.cmp(&parsed_beta)
            });
            matching_records.last().copied()
        }
    }

    /// Returns all registered package records matching `package_name`.
    #[must_use]
    pub fn find_all(&self, package_name: &str) -> Vec<&PackageRecord> {
        self.packages
            .iter()
            .filter(|record| record.name == package_name)
            .collect()
    }

    /// Registers or updates a package record and persists changes to disk.
    pub fn register(&mut self, record: PackageRecord) -> Result<()> {
        if let Some(existing_index) = self.packages.iter().position(|existing| {
            existing.name == record.name
                && existing.build_profile == record.build_profile
                && existing.version == record.version
        }) {
            self.packages[existing_index] = record;
        } else {
            self.packages.push(record);
        }
        self.save()
    }

    /// Removes matching package records from the registry and persists changes to disk.
    pub fn unregister(
        &mut self,
        package_name: &str,
        package_version: Option<&str>,
        profile: Option<&str>,
    ) -> Result<Vec<PackageRecord>> {
        self.unregister_matching(package_name, package_version, profile, None)
    }

    /// Removes matching package records filtered by kind from the registry and persists changes to disk.
    pub fn unregister_matching(
        &mut self,
        package_name: &str,
        package_version: Option<&str>,
        profile: Option<&str>,
        kind_filter: Option<&str>,
    ) -> Result<Vec<PackageRecord>> {
        let mut removed_records = Vec::new();
        self.packages.retain(|existing| {
            let name_matches = existing.name == package_name;
            let version_matches = package_version.is_none_or(|version| existing.version == version);
            let profile_matches =
                profile.is_none_or(|profile_target| existing.build_profile == profile_target);
            let kind_matches = match kind_filter {
                Some("package") => {
                    existing.kind == "package"
                        || existing.kind == "slxp"
                        || existing.kind == "slxarc"
                }
                Some("binaries") => existing.kind == "binaries" || existing.kind == "slxb",
                Some(other) => existing.kind.eq_ignore_ascii_case(other),
                None => true,
            };

            if name_matches && version_matches && profile_matches && kind_matches {
                removed_records.push(existing.clone());
                false
            } else {
                true
            }
        });

        if !removed_records.is_empty() {
            self.save()?;
        }
        Ok(removed_records)
    }
}

/// Helper function to construct a backfilled `PackageRecord` from an unlisted directory.
fn backfill_package_from_dir(
    package_name: &str,
    build_profile: &str,
    version_string: &str,
    version_dir: &Path,
) -> Option<PackageRecord> {
    let mut slxp_candidate = version_dir.join(format!("{package_name}.slxp"));
    if !slxp_candidate.exists() {
        slxp_candidate = version_dir.join(format!("{package_name}.slxarc"));
    }
    let mut slxb_candidate = version_dir.join(format!("{package_name}.slxb"));

    if !slxp_candidate.exists()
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
                    slxp_candidate = file_path;
                    break;
                } else if file_path.extension().is_some_and(|ext| ext == "slxb") {
                    slxb_candidate = file_path;
                    break;
                }
            }
        }
    }

    let current_timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    let iso8601_string = format_iso8601_timestamp(current_timestamp);

    if slxp_candidate.exists() {
        let is_slxp = slxp_candidate
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext_str| ext_str.eq_ignore_ascii_case("slxp"));
        let file_metadata = fs::metadata(&slxp_candidate).ok()?;
        let computed_sha256 = sha256_file(&slxp_candidate).ok()?;
        let inspection = solix_common::project::SlxpPackage::inspect(&slxp_candidate).ok()?;

        let description = inspection
            .manifest
            .as_ref()
            .and_then(|manifest| manifest.configuration.description.clone())
            .unwrap_or_default();
        let license = inspection
            .manifest
            .as_ref()
            .and_then(|manifest| manifest.configuration.license.clone())
            .unwrap_or_default();
        let authors = inspection
            .manifest
            .as_ref()
            .map(|manifest| manifest.configuration.authors.clone())
            .unwrap_or_default();
        let native_libraries = inspection
            .manifest
            .as_ref()
            .map(|manifest| manifest.native_library_checksums.clone())
            .unwrap_or_default();
        let supported_platforms = inspection
            .manifest
            .as_ref()
            .map(|manifest| {
                if !manifest.supported_platforms.is_empty() {
                    manifest.supported_platforms.clone()
                } else if !native_libraries.is_empty() {
                    let mut extracted_targets: Vec<String> = Vec::new();
                    for library_key in native_libraries.keys() {
                        let clean_key = library_key.trim_start_matches('/');
                        let stripped_prefix = clean_key
                            .strip_prefix("bin/")
                            .or_else(|| clean_key.strip_prefix("lib/"));
                        if let Some(tail_path) = stripped_prefix
                            && let Some((target_segment, _)) = tail_path.split_once('/')
                        {
                            let normalized_target =
                                solix_common::project::normalize_platform_token(target_segment);
                            if !normalized_target.is_empty()
                                && !extracted_targets.contains(&normalized_target)
                            {
                                extracted_targets.push(normalized_target);
                            }
                        }
                    }
                    if extracted_targets.is_empty() {
                        vec!["universal".to_string()]
                    } else {
                        extracted_targets.sort();
                        extracted_targets
                    }
                } else {
                    vec!["universal".to_string()]
                }
            })
            .unwrap_or_else(|| vec!["universal".to_string()]);

        let target_kind = inspection
            .binaries
            .first()
            .map(|(_, binary)| binary.target_kind())
            .or_else(|| {
                inspection
                    .manifest
                    .as_ref()
                    .and_then(|manifest| manifest.resolve_profile(build_profile).ok())
                    .map(|resolved| resolved.kind)
            })
            .unwrap_or_default();

        Some(PackageRecord {
            name: package_name.to_string(),
            version: version_string.to_string(),
            kind: if is_slxp {
                "slxp".to_string()
            } else {
                "slxarc".to_string()
            },
            target_kind,
            build_profile: build_profile.to_string(),
            sha256: computed_sha256,
            size_bytes: file_metadata.len(),
            installed_at_unix_secs: current_timestamp,
            installed_at_iso8601: iso8601_string,
            source: None,
            artifact_path: slxp_candidate,
            native_libraries,
            description,
            license,
            authors,
            platforms: supported_platforms,
        })
    } else if slxb_candidate.exists() {
        let file_metadata = fs::metadata(&slxb_candidate).ok()?;
        let file_bytes = fs::read(&slxb_candidate).ok()?;
        let computed_sha256 = sha256_hex(&file_bytes);
        let program = BinaryProgram::from_bytes(&file_bytes).ok()?;

        let effective_profile = if !program.build_profile.is_empty() {
            program.build_profile.clone()
        } else {
            build_profile.to_string()
        };

        Some(PackageRecord {
            name: package_name.to_string(),
            version: version_string.to_string(),
            kind: "slxb".to_string(),
            target_kind: program.target_kind(),
            build_profile: effective_profile,
            sha256: computed_sha256,
            size_bytes: file_metadata.len(),
            installed_at_unix_secs: current_timestamp,
            installed_at_iso8601: iso8601_string,
            source: None,
            artifact_path: slxb_candidate,
            native_libraries: program.native_library_checksums.clone(),
            description: program.package_description.clone(),
            license: String::new(),
            authors: Vec::new(),
            platforms: vec!["universal".to_string()],
        })
    } else {
        None
    }
}

/// Formats a Unix timestamp into an approximate ISO 8601 UTC string (`YYYY-MM-DDTHH:MM:SSZ`).
#[must_use]
pub fn format_iso8601_timestamp(unix_seconds: u64) -> String {
    let seconds_per_day = 86400u64;
    let days_since_epoch = unix_seconds / seconds_per_day;
    let seconds_in_day = unix_seconds % seconds_per_day;

    let hour = seconds_in_day / 3600;
    let minute = (seconds_in_day % 3600) / 60;
    let second = seconds_in_day % 60;

    // Civil day calculation
    let shifted_days = days_since_epoch + 719468;
    let era = shifted_days / 146097;
    let day_of_era = shifted_days - era * 146097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_internal = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_internal + 2) / 5 + 1;
    let month = if month_internal < 10 {
        month_internal + 3
    } else {
        month_internal - 9
    };
    let adjusted_year = if month <= 2 { year + 1 } else { year };

    format!("{adjusted_year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Parses a package specification string into `(package_name, profile_filter, version_filter)`.
///
/// Supported formats:
/// - `<name>:<profile>@<version>`
/// - `<name>@<version>:<profile>`
/// - `<name>:<profile>`
/// - `<name>@<version>`
/// - `<name>`
/// - Legacy fallback: `<name>-<profile>@<version>` where profile is `release`, `debug`, or `test`.
#[must_use]
pub fn parse_package_spec(specification: &str) -> (String, Option<String>, Option<String>) {
    let mut trimmed_spec = specification.trim();
    if let Some((prefix, suffix)) = trimmed_spec.rsplit_once(':')
        && solix_common::DependencyVisibility::parse_str(suffix).is_some()
    {
        trimmed_spec = prefix.trim();
    }

    // Check if colon (':') separates profile
    if let Some((before_colon, after_colon)) = trimmed_spec.split_once(':') {
        let non_empty_profile = {
            let trimmed_prof = after_colon.trim();
            (!trimmed_prof.is_empty()).then(|| trimmed_prof.to_string())
        };
        if let Some((left_part, right_version)) = before_colon.split_once('@') {
            // Case: name@version:profile
            let package_name = left_part.trim().to_string();
            let version_filter = Some(right_version.trim().to_string());
            return (package_name, non_empty_profile, version_filter);
        }

        if let Some((profile_part, right_version)) = after_colon.split_once('@') {
            // Case: name:profile@version
            let package_name = before_colon.trim().to_string();
            let prof_trimmed = profile_part.trim();
            let profile_filter = (!prof_trimmed.is_empty()).then(|| prof_trimmed.to_string());
            let version_filter = Some(right_version.trim().to_string());
            return (package_name, profile_filter, version_filter);
        }

        // Case: name:profile
        let package_name = before_colon.trim().to_string();
        return (package_name, non_empty_profile, None);
    }

    // No colon present: check for '@' (version delimiter)
    if let Some((left_part, right_part)) = trimmed_spec.split_once('@') {
        let left_trimmed = left_part.trim();
        let version = Some(right_part.trim().to_string());
        for profile in ["debug", "release", "test"] {
            if let Some(base) = left_trimmed.strip_suffix(&format!("-{profile}"))
                && !base.is_empty()
            {
                return (base.to_string(), Some(profile.to_string()), version);
            }
        }
        (left_trimmed.to_string(), None, version)
    } else {
        (trimmed_spec.to_string(), None, None)
    }
}
