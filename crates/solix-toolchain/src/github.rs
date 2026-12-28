//! GitHub-native package resolution, release artifact download, and source-build fallback.

#![forbid(unsafe_code)]

use crate::cli::BuildArgs;
use crate::commands::build::execute_build;
use crate::commands::pkg::{install_package_artifact_with_options, validate_safe_store_segment};
use crate::process::create_process_command;
use crate::registry::PackageRecord;
use anyhow::{Context, Result, bail};
use solix_common::project::{ProjectManifest, SlxpPackage, find_manifest_path};
use solix_common::solver::{DependencyRequirement, PackageVersion};
use std::fs;
use std::path::{Path, PathBuf};

/// Parsed `github:<owner>/<repo>[@<version>]` install specification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitHubInstallSpec {
    /// Repository owner or organization.
    pub owner: String,
    /// Repository name.
    pub repo: String,
    /// Optional requested version string (without leading `v`).
    pub version: Option<String>,
}

/// Validates a `<owner>/<repo>` GitHub repository identifier.
///
/// # Errors
/// Returns an error if the identifier is malformed or contains unsafe path segments.
pub fn parse_owner_repo(repo_spec: &str) -> Result<(&str, &str)> {
    let trimmed = repo_spec.trim();
    let Some((owner, repo)) = trimmed.split_once('/') else {
        bail!("Invalid GitHub repository '{repo_spec}': expected '<owner>/<repo>'");
    };
    if repo.contains('/') {
        bail!("Invalid GitHub repository '{repo_spec}': expected '<owner>/<repo>'");
    }
    for (label, segment) in [("owner", owner), ("repo", repo)] {
        if segment.is_empty()
            || segment == "."
            || segment == ".."
            || !segment
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.')
        {
            bail!("Invalid GitHub {label} segment '{segment}' in '{repo_spec}'");
        }
    }
    Ok((owner, repo))
}

/// Parses a `github:<owner>/<repo>[@<version>]` package specification.
///
/// # Errors
/// Returns an error if the prefix, repository identifier, or version is invalid.
pub fn parse_github_install_spec(raw: &str) -> Result<GitHubInstallSpec> {
    let Some(rest) = raw.strip_prefix("github:") else {
        bail!("Not a GitHub package specification: '{raw}'");
    };
    let (repo_part, version_part) = match rest.split_once('@') {
        Some((repo_str, ver_str)) => {
            let trimmed_ver = ver_str.trim().trim_start_matches('v');
            if trimmed_ver.is_empty() {
                bail!("Empty version after '@' in '{raw}'");
            }
            (repo_str, Some(trimmed_ver.to_string()))
        }
        None => (rest, None),
    };
    let (owner, repo) = parse_owner_repo(repo_part)?;
    Ok(GitHubInstallSpec {
        owner: owner.to_string(),
        repo: repo.to_string(),
        version: version_part,
    })
}

fn resolve_src_cache_dir(pkg_dir: Option<&Path>) -> PathBuf {
    if let Some(dir) = pkg_dir {
        return dir.parent().unwrap_or(dir).join("cache").join("src");
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".solix").join("cache").join("src")
}

fn github_base_url() -> String {
    std::env::var("SOLIX_GITHUB_BASE_URL")
        .ok()
        .map(|val| val.trim_end_matches('/').to_string())
        .filter(|val| !val.is_empty())
        .unwrap_or_else(|| "https://github.com".to_string())
}

fn github_api_base_url() -> String {
    if let Ok(api_url) = std::env::var("SOLIX_GITHUB_API_BASE_URL") {
        let trimmed = api_url.trim_end_matches('/').to_string();
        if !trimmed.is_empty() {
            return trimmed;
        }
    }
    let base = github_base_url();
    if base.starts_with("file://") {
        return base;
    }
    "https://api.github.com".to_string()
}

fn file_url_to_path(url: &str) -> Option<PathBuf> {
    let raw = url.strip_prefix("file://")?;
    let decoded = percent_decode_path(raw);
    let normalized =
        if cfg!(windows) && decoded.starts_with('/') && decoded.as_bytes().get(2) == Some(&b':') {
            &decoded[1..]
        } else {
            decoded.as_str()
        };
    Some(PathBuf::from(normalized))
}

fn percent_decode_path(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut idx = 0;
    while idx < bytes.len() {
        if bytes[idx] == b'%'
            && idx + 2 < bytes.len()
            && let (Some(high), Some(low)) = (hex_val(bytes[idx + 1]), hex_val(bytes[idx + 2]))
        {
            out.push((high << 4) | low);
            idx += 3;
            continue;
        }
        out.push(bytes[idx]);
        idx += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn download_url_bytes(url: &str) -> Result<Vec<u8>> {
    if let Some(path) = file_url_to_path(url) {
        return fs::read(&path)
            .with_context(|| format!("Failed to read local mock URL '{}'", path.display()));
    }
    let mut cmd = create_process_command(Path::new("curl"));
    cmd.arg("-fsSL")
        .arg("--proto")
        .arg("=https,http")
        .arg("--proto-redir")
        .arg("=https,http")
        .arg("--max-filesize")
        .arg("16777216")
        .arg("--")
        .arg(url);
    let output = cmd
        .output()
        .with_context(|| format!("Failed to invoke curl for '{url}'"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("Download failed for '{url}': {stderr}");
    }
    Ok(output.stdout)
}

fn download_url_to_file(url: &str, dest_path: &Path) -> Result<()> {
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent)?;
    }
    if let Some(src) = file_url_to_path(url) {
        fs::copy(&src, dest_path).with_context(|| {
            format!(
                "Failed to copy local mock asset '{}' to '{}'",
                src.display(),
                dest_path.display()
            )
        })?;
        return Ok(());
    }
    let mut cmd = create_process_command(Path::new("curl"));
    cmd.arg("-fsSL")
        .arg("--proto")
        .arg("=https,http")
        .arg("--proto-redir")
        .arg("=https,http")
        .arg("--max-filesize")
        .arg("268435456")
        .arg("-o")
        .arg(dest_path)
        .arg("--")
        .arg(url);
    let output = cmd
        .output()
        .with_context(|| format!("Failed to invoke curl for '{url}'"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("Download failed for '{url}': {stderr}");
    }
    Ok(())
}

/// Resolves a concrete semantic version string for `owner/repo` given `version_req`.
///
/// Exact versions (e.g. `"1.2.0"` or `"v1.2.0"`) resolve directly without an API call.
/// Wildcards (`"*"`) or range constraints query GitHub's `releases/latest` endpoint.
///
/// # Errors
/// Returns an error if the release metadata cannot be fetched, parsed, or fails `version_req`.
pub fn resolve_github_version(owner: &str, repo: &str, version_req: &str) -> Result<String> {
    let trimmed = version_req.trim();
    if !trimmed.is_empty() && trimmed != "*" {
        let normalized = trimmed.trim_start_matches('v');
        if let Ok(parsed) = PackageVersion::parse(normalized) {
            return Ok(parsed.to_string());
        }
    }

    let api_base = github_api_base_url();
    let candidate_urls = if api_base.starts_with("file://") {
        vec![
            format!("{api_base}/repos/{owner}/{repo}/releases/latest.json"),
            format!("{api_base}/repos/{owner}/{repo}/releases/latest"),
        ]
    } else {
        vec![format!("{api_base}/repos/{owner}/{repo}/releases/latest")]
    };

    let mut raw_json = None;
    let mut last_err = None;
    for url in &candidate_urls {
        match download_url_bytes(url) {
            Ok(bytes) => {
                raw_json = Some(bytes);
                break;
            }
            Err(err) => last_err = Some(err),
        }
    }
    let bytes = raw_json.ok_or_else(|| {
        last_err.unwrap_or_else(|| {
            anyhow::anyhow!("Failed to query latest release for '{owner}/{repo}'")
        })
    })?;

    let payload: serde_json::Value = serde_json::from_slice(&bytes).with_context(|| {
        format!("Invalid JSON returned by GitHub releases API for '{owner}/{repo}'")
    })?;
    let tag_name = payload
        .get("tag_name")
        .and_then(|val| val.as_str())
        .ok_or_else(|| {
            anyhow::anyhow!("GitHub release metadata for '{owner}/{repo}' missing 'tag_name'")
        })?;
    let resolved_str = tag_name.trim().trim_start_matches('v');
    let parsed_ver = PackageVersion::parse(resolved_str).with_context(|| {
        format!("Invalid semantic version tag '{tag_name}' on GitHub release for '{owner}/{repo}'")
    })?;

    if !trimmed.is_empty() && trimmed != "*" {
        let req = DependencyRequirement::parse(&format!("{repo}@{trimmed}")).map_err(|err| {
            anyhow::anyhow!("Invalid version constraint '{trimmed}' for '{owner}/{repo}': {err}")
        })?;
        if !parsed_ver.is_compatible_with(&req.version) {
            bail!(
                "Latest GitHub release '{parsed_ver}' for '{owner}/{repo}' does not satisfy '{trimmed}'"
            );
        }
    }

    Ok(parsed_ver.to_string())
}

fn verify_archive_package_name(
    archive_path: &Path,
    expected_name: Option<&str>,
    owner: &str,
    repo: &str,
) -> Result<()> {
    let Some(expected) = expected_name else {
        return Ok(());
    };
    let temp_dir = tempfile::Builder::new()
        .prefix("solix_gh_verify_")
        .tempdir()
        .context("Failed to create temp directory for GitHub archive verification")?;
    let loaded = SlxpPackage::extract_and_load(archive_path, temp_dir.path())
        .map_err(|err| anyhow::anyhow!("Failed to inspect downloaded archive: {err}"))?;
    let manifest = loaded.manifest.ok_or_else(|| {
        anyhow::anyhow!(
            "Downloaded GitHub archive '{}' is missing manifest.yaml",
            archive_path.display()
        )
    })?;
    let actual = manifest.configuration.name.as_str();
    if actual != expected {
        bail!(
            "GitHub package '{owner}/{repo}' declares configuration.name '{actual}', expected '{expected}'"
        );
    }
    Ok(())
}

fn find_extracted_project_root(extract_dir: &Path) -> Result<PathBuf> {
    if find_manifest_path(extract_dir).is_some() {
        return Ok(extract_dir.to_path_buf());
    }
    let mut subdirs = Vec::new();
    for entry in fs::read_dir(extract_dir)? {
        let entry = entry?;
        let path = entry.path();
        if fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_dir()) {
            subdirs.push(path);
        }
    }
    for subdir in &subdirs {
        if find_manifest_path(subdir).is_some() {
            return Ok(subdir.clone());
        }
    }
    bail!(
        "No manifest.yaml or manifest.toml found in extracted GitHub source archive '{}'",
        extract_dir.display()
    );
}

/// Installs a package from GitHub, trying prebuilt `.slxp`/`.slxarc` release assets first
/// and falling back to downloading the source tarball, building locally, and installing.
///
/// # Errors
/// Returns an error if downloading, verification, building, or installation fails.
pub fn install_from_github(
    owner: &str,
    repo: &str,
    version_req: &str,
    profile: &str,
    expected_package_name: Option<&str>,
    force: bool,
    pkg_dir: Option<&Path>,
) -> Result<PackageRecord> {
    validate_safe_store_segment(owner, "owner")?;
    validate_safe_store_segment(repo, "repo")?;
    let version = resolve_github_version(owner, repo, version_req)?;
    let base_url = github_base_url();
    let pkg_hint = expected_package_name.unwrap_or(repo);
    validate_safe_store_segment(pkg_hint, "package")?;
    validate_safe_store_segment(profile, "profile")?;
    validate_safe_store_segment(&version, "version")?;

    println!("  [github] Resolving {owner}/{repo}@{version} (profile: {profile})...");

    let staging_temp = tempfile::Builder::new()
        .prefix("solix_gh_dl_")
        .tempdir()
        .context("Failed to create temporary directory for GitHub download")?;

    let candidate_assets = [
        format!("{pkg_hint}-{version}-{profile}.slxp"),
        format!("{pkg_hint}-{version}-{profile}.slxarc"),
        format!("{pkg_hint}-{version}.slxp"),
    ];

    for asset_name in &candidate_assets {
        let asset_url =
            format!("{base_url}/{owner}/{repo}/releases/download/v{version}/{asset_name}");
        let dest_asset = staging_temp.path().join(asset_name);
        if download_url_to_file(&asset_url, &dest_asset).is_ok() {
            verify_archive_package_name(&dest_asset, expected_package_name, owner, repo)?;
            return install_package_artifact_with_options(
                &dest_asset,
                None,
                force,
                Some(profile),
                pkg_dir,
                false,
            );
        }
    }

    // Fallback: download source tarball into ~/.solix/cache/src/, build, and install.
    println!("  [github] No prebuilt release asset found; building from source tarball...");
    let tarball_url = format!("{base_url}/{owner}/{repo}/archive/refs/tags/v{version}.tar.gz");
    let src_cache_dir = resolve_src_cache_dir(pkg_dir);
    let tarball_path = src_cache_dir.join(format!("{owner}_{repo}-{version}.tar.gz"));
    if !tarball_path.exists() || force {
        if let Some(parent) = tarball_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let temp_tarball_guard = tempfile::Builder::new()
            .prefix(&format!(".{owner}_{repo}-{version}."))
            .suffix(".tar.gz.part")
            .tempfile_in(&src_cache_dir)
            .with_context(|| {
                format!(
                    "Failed to create staging file inside '{}'",
                    src_cache_dir.display()
                )
            })?;
        let temp_tarball = temp_tarball_guard.path().to_path_buf();
        download_url_to_file(&tarball_url, &temp_tarball).with_context(|| {
            format!("Failed to download GitHub source tarball from '{tarball_url}'")
        })?;
        temp_tarball_guard.persist(&tarball_path).map_err(|err| {
            anyhow::anyhow!(
                "Failed to atomically move downloaded tarball to '{}': {}",
                tarball_path.display(),
                err.error
            )
        })?;
    }

    let extract_dir = staging_temp.path().join("src");
    fs::create_dir_all(&extract_dir)?;
    let mut tar_cmd = create_process_command(Path::new("tar"));
    tar_cmd
        .arg("-xzf")
        .arg(&tarball_path)
        .arg("-C")
        .arg(&extract_dir);
    let tar_output = tar_cmd
        .output()
        .context("Failed to invoke 'tar' to extract GitHub source archive")?;
    if !tar_output.status.success() {
        let stderr = String::from_utf8_lossy(&tar_output.stderr);
        bail!(
            "Failed to extract GitHub source tarball '{}': {stderr}",
            tarball_path.display()
        );
    }

    let source_root = find_extracted_project_root(&extract_dir)?;
    let manifest_path = find_manifest_path(&source_root)
        .ok_or_else(|| anyhow::anyhow!("Manifest not found in '{}'", source_root.display()))?;
    let manifest =
        ProjectManifest::from_file(&manifest_path).map_err(|err| anyhow::anyhow!("{err}"))?;
    if let Some(expected) = expected_package_name
        && manifest.configuration.name != expected
    {
        bail!(
            "GitHub package '{owner}/{repo}' declares configuration.name '{}', expected '{expected}'",
            manifest.configuration.name
        );
    }

    execute_build(BuildArgs {
        path: source_root.clone(),
        platform: None,
        profile: Some(profile.to_string()),
        debug: false,
        release: false,
        test: false,
        pkg_dir: pkg_dir.map(Path::to_path_buf),
        install: false,
        force: true,
        check_env: false,
        target: None,
        jit: None,
        kind: None,
        embed_ast: false,
        no_embed_ast: false,
        strip_dead_code: false,
        no_strip_dead_code: false,
        docs: false,
        no_docs: false,
        thread_mode: None,
        heap_size: None,
        rate_limit: None,
        disasm: false,
        log_level: None,
        log_file: None,
        log_format: None,
        deny_warnings: false,
        flags: Vec::new(),
    })?;

    let built_name = &manifest.configuration.name;
    let built_slxp = source_root
        .join("build")
        .join(profile)
        .join(format!("{built_name}.slxp"));
    let built_slxarc = source_root
        .join("build")
        .join(profile)
        .join(format!("{built_name}.slxarc"));
    let artifact = if built_slxp.exists() {
        built_slxp
    } else if built_slxarc.exists() {
        built_slxarc
    } else {
        bail!(
            "Source build of '{owner}/{repo}' succeeded but expected package archive was not found at '{}'",
            built_slxp.display()
        );
    };

    install_package_artifact_with_options(
        &artifact,
        Some(source_root),
        force,
        Some(profile),
        pkg_dir,
        false,
    )
}
