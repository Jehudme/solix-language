//! Pure-Rust offline HTML documentation portal generator for `--pkg` targets and transitive `public` dependencies.
//! Reuses the exact `solix wiki` stylesheet, navigation tree script, TOC panel, alerts, syntax highlighting, and search UI.

#![forbid(unsafe_code)]

use crate::assets::resolve_wiki_docs_dir;
use crate::commands::build::is_allowed_doc_asset;
use anyhow::{Context, Result, bail};
use solix_common::hash::Sha256Hasher;
use solix_common::project::{DocsConfig, ProjectManifest, find_manifest_path};
use solix_common::solver::DependencyVisibility;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};
use zip::ZipArchive;

/// Resolved package node included in a rendered documentation portal.
#[derive(Debug, Clone)]
pub struct ResolvedDocPackage {
    /// Canonical package name.
    pub name: String,
    /// Package semantic version.
    pub version: String,
    /// Lowercase 64-character SHA-256 digest (or synthetic source digest for local folders).
    pub sha256: String,
    /// Directory containing extracted or local Markdown docs and safe assets.
    pub docs_dir: PathBuf,
    /// Optional fallback README when `docs/README.md` is missing.
    pub root_readme: Option<PathBuf>,
    /// True for the requested root package; false for transitive dependencies.
    pub is_root: bool,
}

/// Rendered HTML page record used to assemble the portal sidebar and search index.
#[derive(Debug, Clone)]
struct RenderedDocPage {
    title: String,
    nav_title: String,
    rel_html_path: String,
    section: String,
    section_label: String,
    headings: Vec<String>,
    excerpt: String,
    pkg_name: String,
    pkg_version: String,
}

/// Heading entry collected while rendering Markdown for the right-hand TOC panel.
#[derive(Debug, Clone)]
struct TocEntry {
    level: u8,
    slug: String,
    label: String,
}

/// Returns `true` when `path` ends with a `.zip` extension (case-insensitive).
#[must_use]
pub fn is_zip_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
}

/// Exports package docs as an HTML portal directory, raw Markdown directory, or `.zip` archive.
///
/// # Errors
/// Returns an error if the target cannot be resolved, contains unsafe archive entries, or fails to write output.
pub fn export_package_docs(
    target: &str,
    pkg_dir_override: Option<&Path>,
    output_path: Option<&Path>,
    raw: bool,
) -> Result<PathBuf> {
    let want_zip = output_path.is_some_and(is_zip_path);
    if raw {
        return export_raw_package_docs(target, pkg_dir_override, output_path, want_zip);
    }
    if want_zip {
        let Some(zip_dest) = output_path else {
            bail!("Missing output path for .zip export");
        };
        let store_dir = resolve_wiki_store_dir(pkg_dir_override);
        let temp_root = resolve_docs_cache_root(&store_dir).join("zip_staging");
        fs::create_dir_all(&temp_root)?;
        let temp_dir = tempfile::Builder::new()
            .prefix("html-")
            .tempdir_in(&temp_root)?;
        build_package_wiki_portal(target, pkg_dir_override, Some(temp_dir.path()))?;
        zip_directory_to_file(temp_dir.path(), zip_dest)?;
        return Ok(zip_dest.to_path_buf());
    }
    build_package_wiki_portal(target, pkg_dir_override, output_path)
}

fn export_raw_package_docs(
    target: &str,
    pkg_dir_override: Option<&Path>,
    output_path: Option<&Path>,
    want_zip: bool,
) -> Result<PathBuf> {
    let store_dir = resolve_wiki_store_dir(pkg_dir_override);
    let docs_cache_root = resolve_docs_cache_root(&store_dir);
    let staging_root = docs_cache_root.join("staging");
    fs::create_dir_all(&staging_root)?;

    let mut visited: BTreeSet<String> = BTreeSet::new();
    let mut packages: Vec<ResolvedDocPackage> = Vec::new();
    collect_target_and_deps(
        target,
        &store_dir,
        &staging_root,
        true,
        &mut visited,
        &mut packages,
    )?;
    if packages.is_empty() {
        bail!("No package could be resolved for '--pkg {target}'.");
    }

    let root_pkg = &packages[0];
    let graph_hash16 = compute_graph_hash16(&packages);
    let out_dir = match output_path {
        Some(explicit) if !want_zip => explicit.to_path_buf(),
        _ => docs_cache_root.join("raw").join(format!(
            "{}-{}-{}",
            sanitize_segment(&root_pkg.name),
            sanitize_segment(&root_pkg.version),
            graph_hash16
        )),
    };
    if out_dir.exists() && want_zip {
        let _ = fs::remove_dir_all(&out_dir);
    }
    fs::create_dir_all(&out_dir)?;

    let mut dep_name_counts: BTreeMap<String, usize> = BTreeMap::new();
    for package in &packages {
        if !package.is_root {
            *dep_name_counts.entry(package.name.clone()).or_insert(0) += 1;
        }
    }

    for package in &packages {
        if !package.docs_dir.is_dir() {
            continue;
        }
        let target_dir = if package.is_root {
            out_dir.clone()
        } else {
            let multi_version = dep_name_counts.get(&package.name).copied().unwrap_or(0) > 1;
            let folder = if multi_version {
                format!(
                    "{}@{}",
                    sanitize_segment(&package.name),
                    sanitize_segment(&package.version)
                )
            } else {
                sanitize_segment(&package.name)
            };
            out_dir.join("dependencies").join(folder)
        };
        copy_raw_docs_dir(&package.docs_dir, &target_dir, 0)?;
    }

    if want_zip {
        let Some(zip_dest) = output_path else {
            bail!("Missing output path for .zip export");
        };
        let zip_result = zip_directory_to_file(&out_dir, zip_dest);
        let _ = fs::remove_dir_all(&out_dir);
        zip_result?;
        return Ok(zip_dest.to_path_buf());
    }
    Ok(out_dir)
}

fn copy_raw_docs_dir(src_dir: &Path, dst_dir: &Path, depth: usize) -> Result<()> {
    if depth > MAX_WIKI_COPY_DEPTH {
        bail!(
            "Raw docs/ exceeds maximum directory nesting depth ({MAX_WIKI_COPY_DEPTH}) at '{}'",
            src_dir.display()
        );
    }
    fs::create_dir_all(dst_dir)?;
    for entry in fs::read_dir(src_dir)? {
        let entry = entry?;
        let src_path = entry.path();
        let meta = fs::symlink_metadata(&src_path)?;
        if meta.file_type().is_symlink() {
            continue;
        }
        let dst_path = dst_dir.join(entry.file_name());
        if meta.is_dir() {
            copy_raw_docs_dir(&src_path, &dst_path, depth + 1)?;
        } else if meta.is_file() && is_allowed_doc_asset(&src_path) {
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

fn zip_directory_to_file(src_dir: &Path, zip_path: &Path) -> Result<()> {
    use zip::write::SimpleFileOptions;

    if let Some(parent) = zip_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let out_file = fs::File::create(zip_path)
        .with_context(|| format!("Failed to create zip archive '{}'", zip_path.display()))?;
    let mut writer = zip::ZipWriter::new(out_file);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    append_dir_to_zip(&mut writer, src_dir, src_dir, options, 0)?;
    writer.finish()?;
    Ok(())
}

fn append_dir_to_zip(
    writer: &mut zip::ZipWriter<fs::File>,
    root_dir: &Path,
    current_dir: &Path,
    options: zip::write::SimpleFileOptions,
    depth: usize,
) -> Result<()> {
    use std::io::Write as _;

    if depth > MAX_WIKI_COPY_DEPTH {
        bail!(
            "Zip export exceeds maximum directory nesting depth ({MAX_WIKI_COPY_DEPTH}) at '{}'",
            current_dir.display()
        );
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(current_dir)?
        .filter_map(|entry| entry.ok().map(|item| item.path()))
        .collect();
    entries.sort();
    for path in entries {
        let meta = fs::symlink_metadata(&path)?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            append_dir_to_zip(writer, root_dir, &path, options, depth + 1)?;
        } else if meta.is_file() {
            let rel = path
                .strip_prefix(root_dir)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            writer.start_file(&rel, options)?;
            let data = fs::read(&path)?;
            writer.write_all(&data)?;
        }
    }
    Ok(())
}

/// Builds (or reuses from cache) a unified offline HTML portal for `--pkg <TARGET>`,
/// including all direct dependencies of the root package and transitive `visibility: public`
/// dependencies under `dependencies/<name>/`, using the exact same UI theme as `solix wiki`.
///
/// # Errors
/// Returns an error if the target cannot be resolved, contains unsafe archive entries, or fails to write output.
pub fn build_package_wiki_portal(
    target: &str,
    pkg_dir_override: Option<&Path>,
    export_dir: Option<&Path>,
) -> Result<PathBuf> {
    let store_dir = resolve_wiki_store_dir(pkg_dir_override);
    let docs_cache_root = resolve_docs_cache_root(&store_dir);
    let staging_root = docs_cache_root.join("staging");
    fs::create_dir_all(&staging_root)?;

    let mut visited: BTreeSet<String> = BTreeSet::new();
    let mut packages: Vec<ResolvedDocPackage> = Vec::new();
    collect_target_and_deps(
        target,
        &store_dir,
        &staging_root,
        true,
        &mut visited,
        &mut packages,
    )?;

    if packages.is_empty() {
        bail!("No package could be resolved for '--pkg {target}'.");
    }

    let root_pkg = packages[0].clone();
    let graph_hash16 = compute_graph_hash16(&packages);
    let portal_dir = if let Some(explicit_dir) = export_dir {
        explicit_dir.to_path_buf()
    } else {
        docs_cache_root.join("portals").join(format!(
            "{}-{}-{}",
            sanitize_segment(&root_pkg.name),
            sanitize_segment(&root_pkg.version),
            graph_hash16
        ))
    };

    let assets_dir = portal_dir.join("assets");
    fs::create_dir_all(&assets_dir)?;
    install_portal_theme_assets(&assets_dir)?;

    let mut dep_name_counts: BTreeMap<String, usize> = BTreeMap::new();
    for package in &packages {
        if !package.is_root {
            *dep_name_counts.entry(package.name.clone()).or_insert(0) += 1;
        }
    }

    let mut all_pages: Vec<RenderedDocPage> = Vec::new();
    for package in &packages {
        let multi_version = dep_name_counts.get(&package.name).copied().unwrap_or(0) > 1;
        let pkg_pages = render_single_package_docs(package, &root_pkg, multi_version, &portal_dir)?;
        all_pages.extend(pkg_pages);
    }

    let mut extra_wiki_entries: Vec<String> = Vec::new();
    let language_wiki_count = merge_solix_language_wiki(&portal_dir, &mut extra_wiki_entries)?;

    let index_path = portal_dir.join("index.html");
    let has_root_index = all_pages
        .iter()
        .any(|page| page.rel_html_path == "index.html");
    if !has_root_index {
        let index_html =
            build_portal_index_html(&root_pkg, &packages, &all_pages, language_wiki_count);
        fs::write(&index_path, index_html)?;
        all_pages.push(RenderedDocPage {
            title: format!("{} v{}", root_pkg.name, root_pkg.version),
            nav_title: "Documentation Home".to_string(),
            rel_html_path: "index.html".to_string(),
            section: "home".to_string(),
            section_label: "Home".to_string(),
            headings: Vec::new(),
            excerpt: format!(
                "Offline documentation portal for {} v{}",
                root_pkg.name, root_pkg.version
            ),
            pkg_name: root_pkg.name.clone(),
            pkg_version: root_pkg.version.clone(),
        });
    } else {
        // Append dependency summary card to root index if there are transitive dependencies
        if packages.len() > 1
            && let Ok(existing_html) = fs::read_to_string(&index_path)
        {
            let dep_section = build_dependency_table_html(&packages);
            let patched =
                existing_html.replace("</article>", &format!("{dep_section}\n</article>"));
            fs::write(&index_path, patched)?;
        }
    }

    let search_index_js = build_search_index_js(&extra_wiki_entries, &all_pages);
    fs::write(assets_dir.join("search_index.js"), search_index_js)?;

    Ok(index_path)
}

/// Copies the bundled `solix-language` wiki under `solix_language/` so it appears as its own
/// top-level sidebar section without colliding with the project's own docs.
fn merge_solix_language_wiki(portal_dir: &Path, out_entries: &mut Vec<String>) -> Result<usize> {
    let Ok(wiki_dir) = resolve_wiki_docs_dir() else {
        return Ok(0);
    };

    let lang_root = portal_dir.join("solix_language");
    fs::create_dir_all(&lang_root)?;

    let mut copied_pages: usize = 0;
    let wiki_index = wiki_dir.join("index.html");
    if wiki_index.is_file()
        && copy_and_rewrite_wiki_html(&wiki_index, &lang_root.join("index.html"))?
    {
        copied_pages += 1;
    }

    for section_name in ["guide", "architecture", "spec"] {
        let src_dir = wiki_dir.join(section_name);
        if src_dir.is_dir() {
            let dst_dir = lang_root.join(section_name);
            copied_pages += copy_wiki_section_rewritten(&src_dir, &dst_dir, 0)?;
        }
    }

    let index_js_path = wiki_dir.join("assets").join("search_index.js");
    if index_js_path.is_file()
        && let Ok(raw_js) = fs::read_to_string(&index_js_path)
        && let Some(json_slice) = raw_js
            .trim()
            .strip_prefix("window.SOLIX_DOCS_INDEX = ")
            .and_then(|rest| rest.strip_suffix(';'))
        && let Ok(serde_json::Value::Array(items)) = serde_json::from_str(json_slice)
    {
        for mut item in items {
            let Some(item_path) = item
                .get("path")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
            else {
                continue;
            };
            if item_path.is_empty() {
                continue;
            }
            let prefixed_path = format!("solix_language/{item_path}");
            if !portal_dir.join(&prefixed_path).is_file() {
                continue;
            }
            if let Some(obj) = item.as_object_mut() {
                obj.insert("path".to_string(), serde_json::Value::String(prefixed_path));
                if item_path == "index.html" {
                    obj.insert(
                        "navTitle".to_string(),
                        serde_json::Value::String("Overview".to_string()),
                    );
                }
            }
            if let Ok(serialized) = serde_json::to_string(&item) {
                out_entries.push(serialized);
            }
        }
    }

    Ok(copied_pages)
}

fn copy_wiki_section_rewritten(src_dir: &Path, dst_dir: &Path, depth: usize) -> Result<usize> {
    if depth > MAX_WIKI_COPY_DEPTH {
        bail!(
            "Bundled wiki exceeds maximum directory nesting depth ({MAX_WIKI_COPY_DEPTH}) at '{}'",
            src_dir.display()
        );
    }
    fs::create_dir_all(dst_dir)?;
    let mut html_count: usize = 0;
    for entry in fs::read_dir(src_dir)? {
        let entry = entry?;
        let src_path = entry.path();
        let meta = fs::symlink_metadata(&src_path)?;
        if meta.file_type().is_symlink() {
            continue;
        }
        let dst_path = dst_dir.join(entry.file_name());
        if meta.is_dir() {
            html_count += copy_wiki_section_rewritten(&src_path, &dst_path, depth + 1)?;
        } else if meta.is_file() {
            if src_path.extension().and_then(|ext| ext.to_str()) == Some("html") {
                if copy_and_rewrite_wiki_html(&src_path, &dst_path)? {
                    html_count += 1;
                }
            } else {
                fs::copy(&src_path, &dst_path)?;
            }
        }
    }
    Ok(html_count)
}

fn copy_and_rewrite_wiki_html(src_path: &Path, dst_path: &Path) -> Result<bool> {
    let raw_html = fs::read_to_string(src_path)?;
    let rewritten = rewrite_solix_language_html(&raw_html);
    fs::write(dst_path, rewritten)?;
    Ok(true)
}

fn rewrite_solix_language_html(raw_html: &str) -> String {
    let mut out = String::with_capacity(raw_html.len() + 64);
    let mut cursor = raw_html;
    while let Some((idx, needle)) = find_next_wiki_attr(cursor) {
        out.push_str(&cursor[..idx]);
        match needle {
            "data-root-prefix=\"" => {
                out.push_str("data-root-prefix=\"../");
            }
            "data-current-path=\"" => {
                out.push_str("data-current-path=\"solix_language/");
            }
            "href=\"" | "src=\"" => {
                out.push_str(needle);
                let after = &cursor[idx + needle.len()..];
                if should_prefix_asset_attr(after) {
                    out.push_str("../");
                }
            }
            _ => {
                out.push_str(needle);
            }
        }
        cursor = &cursor[idx + needle.len()..];
    }
    out.push_str(cursor);
    out
}

fn find_next_wiki_attr(haystack: &str) -> Option<(usize, &'static str)> {
    const NEEDLES: [&str; 4] = [
        "data-root-prefix=\"",
        "data-current-path=\"",
        "href=\"",
        "src=\"",
    ];
    let mut best: Option<(usize, &'static str)> = None;
    for needle in NEEDLES {
        if let Some(pos) = haystack.find(needle) {
            match best {
                Some((best_pos, _)) if pos >= best_pos => {}
                _ => best = Some((pos, needle)),
            }
        }
    }
    best
}

fn should_prefix_asset_attr(after_quote: &str) -> bool {
    let mut trimmed = after_quote;
    while let Some(rest) = trimmed.strip_prefix("../") {
        trimmed = rest;
    }
    trimmed.starts_with("assets/")
}

/// Copies the exact `style.css` and `app.js` from the bundled `solix wiki` assets so the UI matches identically.
fn install_portal_theme_assets(dest_assets_dir: &Path) -> Result<()> {
    if let Ok(wiki_dir) = resolve_wiki_docs_dir() {
        let wiki_assets = wiki_dir.join("assets");
        let css_src = wiki_assets.join("style.css");
        let js_src = wiki_assets.join("app.js");
        if css_src.is_file() && js_src.is_file() {
            fs::copy(&css_src, dest_assets_dir.join("style.css"))?;
            fs::copy(&js_src, dest_assets_dir.join("app.js"))?;
            return Ok(());
        }
    }
    fs::write(dest_assets_dir.join("style.css"), FALLBACK_CSS)?;
    fs::write(dest_assets_dir.join("app.js"), FALLBACK_JS)?;
    Ok(())
}

fn resolve_wiki_store_dir(pkg_dir_override: Option<&Path>) -> PathBuf {
    if let Some(custom_dir) = pkg_dir_override {
        return custom_dir.to_path_buf();
    }
    if let Some(solix_home) = std::env::var_os("SOLIX_HOME") {
        return PathBuf::from(solix_home).join("packages");
    }
    if let Some(home_dir) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        return PathBuf::from(home_dir).join(".solix").join("packages");
    }
    PathBuf::from(".solix").join("packages")
}

fn resolve_docs_cache_root(store_dir: &Path) -> PathBuf {
    let parent = store_dir.parent().unwrap_or(store_dir);
    parent.join("cache").join("docs")
}

fn collect_target_and_deps(
    target: &str,
    store_dir: &Path,
    staging_root: &Path,
    is_root: bool,
    visited: &mut BTreeSet<String>,
    out_packages: &mut Vec<ResolvedDocPackage>,
) -> Result<()> {
    let candidate_path = Path::new(target);
    if candidate_path.is_dir() {
        let canonical_dir =
            fs::canonicalize(candidate_path).unwrap_or_else(|_| candidate_path.to_path_buf());
        let manifest_path = find_manifest_path(&canonical_dir).with_context(|| {
            format!(
                "Directory '{}' does not contain a manifest.yaml / manifest.yml / manifest.toml.",
                canonical_dir.display()
            )
        })?;
        let manifest = ProjectManifest::from_file(&manifest_path)?;
        let docs_dir = resolve_project_docs_dir(&canonical_dir, &manifest);
        let root_readme = {
            let readme_path = canonical_dir.join("README.md");
            if readme_path.is_file() {
                Some(readme_path)
            } else {
                None
            }
        };
        let digest = compute_dir_manifest_hash(&manifest_path, &docs_dir);
        let visit_key = format!(
            "{}@{}:{}",
            manifest.configuration.name, manifest.configuration.version, digest
        );
        if !visited.insert(visit_key) {
            return Ok(());
        }
        out_packages.push(ResolvedDocPackage {
            name: manifest.configuration.name.clone(),
            version: manifest.configuration.version.clone(),
            sha256: digest,
            docs_dir,
            root_readme,
            is_root,
        });
        collect_manifest_deps(
            &canonical_dir,
            &manifest,
            store_dir,
            staging_root,
            is_root,
            visited,
            out_packages,
        )?;
        return Ok(());
    }

    if candidate_path.is_file() {
        return collect_archive_and_deps(
            candidate_path,
            store_dir,
            staging_root,
            is_root,
            visited,
            out_packages,
        );
    }

    let archive_path = resolve_installed_package_archive(target, store_dir)?;
    collect_archive_and_deps(
        &archive_path,
        store_dir,
        staging_root,
        is_root,
        visited,
        out_packages,
    )
}

fn collect_archive_and_deps(
    archive_path: &Path,
    store_dir: &Path,
    staging_root: &Path,
    is_root: bool,
    visited: &mut BTreeSet<String>,
    out_packages: &mut Vec<ResolvedDocPackage>,
) -> Result<()> {
    let file_bytes = fs::read(archive_path).with_context(|| {
        format!(
            "Failed to read package archive '{}'",
            archive_path.display()
        )
    })?;
    let mut hasher = Sha256Hasher::new();
    hasher.update(&file_bytes);
    let sha256 = hasher.finalize_hex();
    let hash16 = &sha256[..sha256.len().min(16)];

    let file_handle = fs::File::open(archive_path)?;
    let mut zip_reader = ZipArchive::new(file_handle)
        .with_context(|| format!("Invalid .slxp/.slxarc archive '{}'", archive_path.display()))?;

    let mut manifest_yaml: Option<String> = None;
    for index in 0..zip_reader.len() {
        let entry = zip_reader.by_index(index)?;
        let entry_name = entry.name()?.replace('\\', "/");
        if entry_name == "manifest.yaml" || entry_name == "manifest.yml" {
            const MAX_PACKAGED_MANIFEST_BYTES: u64 = 16 * 1024 * 1024;
            let mut manifest_bytes = Vec::new();
            entry
                .take(MAX_PACKAGED_MANIFEST_BYTES + 1)
                .read_to_end(&mut manifest_bytes)?;
            if manifest_bytes.len() as u64 > MAX_PACKAGED_MANIFEST_BYTES {
                bail!(
                    "Packaged manifest '{entry_name}' exceeds maximum size ({MAX_PACKAGED_MANIFEST_BYTES} bytes)"
                );
            }
            let text = String::from_utf8(manifest_bytes).with_context(|| {
                format!("Packaged manifest '{entry_name}' is not valid UTF-8")
            })?;
            manifest_yaml = Some(text);
            break;
        }
    }

    let manifest = if let Some(yaml_text) = manifest_yaml {
        ProjectManifest::from_packaged_yaml_str(&yaml_text)?
    } else {
        bail!(
            "Package archive '{}' is missing manifest.yaml.",
            archive_path.display()
        );
    };

    let visit_key = format!(
        "{}@{}:{}",
        manifest.configuration.name, manifest.configuration.version, sha256
    );
    if !visited.insert(visit_key) {
        return Ok(());
    }

    let extract_dir = staging_root.join(format!(
        "{}-{}-{}",
        sanitize_segment(&manifest.configuration.name),
        sanitize_segment(&manifest.configuration.version),
        hash16
    ));
    let docs_dir = extract_dir.join("docs");
    extract_docs_from_zip(&mut zip_reader, &docs_dir)?;

    out_packages.push(ResolvedDocPackage {
        name: manifest.configuration.name.clone(),
        version: manifest.configuration.version.clone(),
        sha256,
        docs_dir,
        root_readme: None,
        is_root,
    });

    let base_dir = archive_path.parent().unwrap_or(store_dir);
    collect_manifest_deps(
        base_dir,
        &manifest,
        store_dir,
        staging_root,
        is_root,
        visited,
        out_packages,
    )
}

fn collect_manifest_deps(
    base_dir: &Path,
    manifest: &ProjectManifest,
    store_dir: &Path,
    staging_root: &Path,
    is_root: bool,
    visited: &mut BTreeSet<String>,
    out_packages: &mut Vec<ResolvedDocPackage>,
) -> Result<()> {
    let mut deps_by_name: BTreeMap<String, (Option<String>, String)> = BTreeMap::new();
    for profile in manifest.profiles.values() {
        for (dep_name, dep_spec) in &profile.dependencies {
            let is_public = dep_spec.visibility == DependencyVisibility::Public;
            // Root project can use all direct dependencies; transitive deps expose only `public` ones.
            if !is_root && !is_public {
                continue;
            }
            let version = if dep_spec.version.trim().is_empty() {
                "*".to_string()
            } else {
                dep_spec.version.clone()
            };
            let spec = if version == "*" {
                dep_name.clone()
            } else {
                format!("{dep_name}@{version}")
            };
            deps_by_name
                .entry(dep_name.clone())
                .or_insert((dep_spec.path.clone(), spec));
        }
    }

    for (dep_path, dep_spec) in deps_by_name.values() {
        if let Some(rel_path) = dep_path {
            let resolved_dir = base_dir.join(rel_path);
            if resolved_dir.is_dir() {
                if let Some(target_str) = resolved_dir.to_str() {
                    let _ = collect_target_and_deps(
                        target_str,
                        store_dir,
                        staging_root,
                        false,
                        visited,
                        out_packages,
                    );
                }
                continue;
            }
        }
        if let Ok(installed_archive) = resolve_installed_package_archive(dep_spec, store_dir)
            && let Some(archive_str) = installed_archive.to_str()
        {
            let _ = collect_target_and_deps(
                archive_str,
                store_dir,
                staging_root,
                false,
                visited,
                out_packages,
            );
        }
    }
    Ok(())
}

fn resolve_installed_package_archive(spec: &str, store_dir: &Path) -> Result<PathBuf> {
    let (wanted_name, wanted_ver) = if let Some((name, ver)) = spec.split_once('@') {
        (name.trim(), Some(ver.trim()))
    } else {
        (spec.trim(), None)
    };
    if !store_dir.is_dir() {
        bail!(
            "Package store '{}' does not exist while resolving '{spec}'.",
            store_dir.display()
        );
    }

    let mut candidates: Vec<(String, PathBuf)> = Vec::new();
    for entry_result in fs::read_dir(store_dir)? {
        let entry = entry_result?;
        let dir_path = entry.path();
        if !dir_path.is_dir() {
            continue;
        }
        let Some(folder_name) = dir_path.file_name().and_then(|val| val.to_str()) else {
            continue;
        };
        let Some((name_part, ver_part)) = folder_name.rsplit_once('@') else {
            continue;
        };
        let pkg_name = name_part
            .strip_suffix("-release")
            .or_else(|| name_part.strip_suffix("-debug"))
            .or_else(|| name_part.strip_suffix("-test"))
            .unwrap_or(name_part);
        if pkg_name != wanted_name {
            continue;
        }
        if let Some(req_ver) = wanted_ver
            && ver_part != req_ver
            && !ver_part.starts_with(req_ver)
        {
            continue;
        }
        for file_result in fs::read_dir(&dir_path)? {
            let file_path = file_result?.path();
            if file_path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext == "slxp" || ext == "slxarc")
            {
                candidates.push((ver_part.to_string(), file_path));
                break;
            }
        }
    }

    candidates.sort_by(|left, right| right.0.cmp(&left.0));
    candidates
        .into_iter()
        .next()
        .map(|(_, path)| path)
        .with_context(|| {
            format!(
                "Installed package '{spec}' not found in '{}'.",
                store_dir.display()
            )
        })
}

const MAX_PACKAGED_DOCS_EXTRACT_BYTES: u64 = 16 * 1024 * 1024;
const MAX_WIKI_COPY_DEPTH: usize = 32;

fn extract_docs_from_zip(
    zip_reader: &mut ZipArchive<fs::File>,
    dest_docs_dir: &Path,
) -> Result<()> {
    let mut total_bytes: u64 = 0;
    for index in 0..zip_reader.len() {
        let entry = zip_reader.by_index(index)?;
        if entry.is_dir() {
            continue;
        }
        let normalized = entry.name()?.replace('\\', "/");
        let Some(rel_str) = normalized.strip_prefix("docs/") else {
            continue;
        };
        if rel_str.is_empty() {
            continue;
        }
        let rel_path = Path::new(rel_str);
        if rel_path.is_absolute()
            || rel_path
                .components()
                .any(|part| matches!(part, Component::ParentDir))
            || !is_allowed_doc_asset(rel_path)
        {
            continue;
        }
        let remaining = MAX_PACKAGED_DOCS_EXTRACT_BYTES.saturating_sub(total_bytes);
        if remaining == 0 {
            bail!(
                "Extracted package docs/ exceed the {} MiB limit",
                MAX_PACKAGED_DOCS_EXTRACT_BYTES / (1024 * 1024)
            );
        }
        let mut buffer = Vec::new();
        entry
            .take(remaining.saturating_add(1))
            .read_to_end(&mut buffer)?;
        let read_len = buffer.len() as u64;
        if read_len > remaining {
            bail!(
                "Extracted package docs/ exceed the {} MiB limit at '{normalized}'",
                MAX_PACKAGED_DOCS_EXTRACT_BYTES / (1024 * 1024)
            );
        }
        total_bytes = total_bytes.saturating_add(read_len);
        let out_path = dest_docs_dir.join(rel_path);
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&out_path, buffer)?;
    }
    Ok(())
}

fn resolve_project_docs_dir(project_root: &Path, manifest: &ProjectManifest) -> PathBuf {
    match &manifest.configuration.docs {
        Some(DocsConfig::Enabled(false)) => project_root.join(".solix_docs_disabled"),
        Some(DocsConfig::Path(custom)) if !custom.trim().is_empty() => {
            let trimmed = custom.trim();
            let rel_path = Path::new(trimmed);
            if rel_path.is_absolute()
                || trimmed.starts_with('/')
                || trimmed.starts_with('\\')
                || rel_path.components().any(|part| {
                    matches!(
                        part,
                        Component::ParentDir | Component::RootDir | Component::Prefix(_)
                    )
                })
            {
                project_root.join(".solix_docs_disabled")
            } else {
                project_root.join(rel_path)
            }
        }
        _ => project_root.join("docs"),
    }
}

fn compute_dir_manifest_hash(manifest_path: &Path, docs_dir: &Path) -> String {
    let mut hasher = Sha256Hasher::new();
    if let Ok(bytes) = fs::read(manifest_path) {
        hasher.update(&bytes);
    }
    hasher.update(docs_dir.to_string_lossy().as_bytes());
    hasher.finalize_hex()
}

fn compute_graph_hash16(packages: &[ResolvedDocPackage]) -> String {
    let mut entries: Vec<String> = packages
        .iter()
        .map(|pkg| format!("{}@{}:{}", pkg.name, pkg.version, pkg.sha256))
        .collect();
    entries.sort();
    let mut hasher = Sha256Hasher::new();
    for entry in entries {
        hasher.update(entry.as_bytes());
        hasher.update(b"\n");
    }
    let hex = hasher.finalize_hex();
    hex[..hex.len().min(16)].to_string()
}

fn sanitize_segment(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        "package".to_string()
    } else {
        cleaned
    }
}

fn section_label_for(section_key: &str) -> String {
    match section_key {
        "guide" => "User Guides".to_string(),
        "architecture" => "Architectures".to_string(),
        "spec" => "Specifications".to_string(),
        "api" => "API Reference".to_string(),
        "guidelines" => "Guidelines".to_string(),
        "home" => "Home".to_string(),
        other => other
            .replace('_', " ")
            .split_whitespace()
            .map(|word| {
                let mut chars = word.chars();
                match chars.next() {
                    Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

fn render_single_package_docs(
    package: &ResolvedDocPackage,
    root_pkg: &ResolvedDocPackage,
    multi_version: bool,
    portal_dir: &Path,
) -> Result<Vec<RenderedDocPage>> {
    let dep_prefix = if package.is_root {
        String::new()
    } else if multi_version {
        format!(
            "dependencies/{}@{}/",
            sanitize_segment(&package.name),
            sanitize_segment(&package.version)
        )
    } else {
        format!("dependencies/{}/", sanitize_segment(&package.name))
    };
    let asset_copy_root = if package.is_root {
        portal_dir.to_path_buf()
    } else {
        portal_dir.join(dep_prefix.trim_end_matches('/'))
    };
    fs::create_dir_all(&asset_copy_root)?;

    let mut md_files: Vec<(PathBuf, PathBuf)> = Vec::new();
    if package.docs_dir.is_dir() {
        collect_doc_files(
            &package.docs_dir,
            &package.docs_dir,
            &mut md_files,
            &asset_copy_root,
            0,
        )?;
    }

    let has_readme = md_files
        .iter()
        .any(|(rel, _)| rel.to_string_lossy().eq_ignore_ascii_case("README.md"));
    if !has_readme && let Some(root_readme) = &package.root_readme {
        md_files.push((PathBuf::from("README.md"), root_readme.clone()));
    }

    md_files.sort_by(|left, right| left.0.cmp(&right.0));
    let mut rendered_pages: Vec<RenderedDocPage> = Vec::new();
    for (rel_md, abs_md) in md_files {
        let Ok(markdown_text) = fs::read_to_string(&abs_md) else {
            continue;
        };
        let is_readme = rel_md
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case("README.md"));
        let rel_html = if is_readme {
            rel_md.with_file_name("index.html")
        } else {
            rel_md.with_extension("html")
        };
        let rel_html_str = format!(
            "{}{}",
            dep_prefix,
            rel_html.to_string_lossy().replace('\\', "/")
        );
        let depth = rel_html_str.matches('/').count();
        let root_prefix = "../".repeat(depth);

        let top_seg = rel_html_str.split('/').next().unwrap_or("home").to_string();
        let (section, section_label) = if package.is_root {
            if rel_html_str == "index.html" {
                ("home".to_string(), "Home".to_string())
            } else {
                (top_seg.clone(), section_label_for(&top_seg))
            }
        } else {
            (
                format!("dep-{}", sanitize_segment(&package.name)),
                format!("{} v{}", package.name, package.version),
            )
        };

        let title = extract_markdown_title(&markdown_text, &rel_md);
        let nav_title = shorten_nav_title(&title);
        let (article_html, toc_entries) = render_markdown_to_html(&markdown_text);
        let headings = toc_entries
            .iter()
            .map(|entry| entry.label.clone())
            .collect::<Vec<_>>();
        let excerpt = extract_plain_excerpt(&markdown_text);

        let toc_html = if toc_entries.is_empty() {
            String::new()
        } else {
            let mut items = String::new();
            for entry in &toc_entries {
                let _ = write!(
                    items,
                    "<li class=\"toc-lvl-{}\"><a href=\"#{}\">{}</a></li>",
                    entry.level,
                    escape_html(&entry.slug),
                    escape_html(&entry.label)
                );
            }
            format!(
                "<aside class=\"toc-panel\"><div class=\"toc-title\">On This Page</div><ul>{items}</ul></aside>"
            )
        };

        let root_href = format!("{root_prefix}index.html");
        let source_display = format!("{}/{}", package.name, rel_md.to_string_lossy());
        let page_html = format!(
            "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n  <meta charset=\"UTF-8\">\n  \
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">\n  \
<title>{esc_title} — {esc_root_name} v{esc_root_ver} Docs</title>\n  \
<link rel=\"stylesheet\" href=\"{root_prefix}assets/style.css\">\n</head>\n\
<body data-root-prefix=\"{esc_prefix}\" data-current-path=\"{esc_path}\" data-current-section=\"{esc_section}\">\n  \
<header class=\"topbar\">\n    <div class=\"topbar-left\">\n      \
<button type=\"button\" class=\"menu-toggle\" onclick=\"toggleSidebar()\" aria-label=\"Toggle navigation\">&#9776;</button>\n      \
<a class=\"brand\" href=\"{esc_root_href}\">\n        \
<span class=\"brand-badge\">{esc_root_name}</span>\n        \
<span class=\"brand-title\">Documentation</span>\n      </a>\n      \
<span class=\"version-pill\">v{esc_root_ver}</span>\n    </div>\n    \
<div class=\"search-wrap\">\n      \
<input id=\"wiki-search-input\" type=\"search\" placeholder=\"Search docs, keywords, errors (press /)...\" autocomplete=\"off\" aria-label=\"Search documentation\">\n      \
<div id=\"wiki-search-results\" class=\"search-results\" hidden></div>\n    </div>\n    \
<div class=\"topbar-actions\">\n      \
<button type=\"button\" id=\"theme-toggle\" class=\"theme-btn\" onclick=\"toggleTheme()\" title=\"Toggle theme\">Theme</button>\n    </div>\n  \
</header>\n  <div class=\"layout\">\n    \
<nav id=\"sidebar\" class=\"sidebar\" aria-label=\"Documentation Navigation\">\n      \
<noscript><a class=\"nav-link\" href=\"{esc_root_href}\">Documentation Home</a></noscript>\n    </nav>\n    \
<main class=\"main-content\">\n      <div class=\"breadcrumb\">\n        \
<a href=\"{esc_root_href}\">{esc_root_name} v{esc_root_ver}</a>\n        <span>/</span>\n        \
<span>{esc_section_label}</span>\n        <span>/</span>\n        <span>{esc_title}</span>\n      </div>\n      \
<article class=\"doc-article\">\n{article_html}\n      </article>\n      \
<footer class=\"doc-footer\">\n        \
<span>Offline package docs rendered by <strong>solix wiki --pkg</strong></span>\n        \
<span>Source: <code>{esc_source}</code></span>\n      </footer>\n    </main>\n    {toc_html}\n  </div>\n  \
<script src=\"{root_prefix}assets/search_index.js\"></script>\n  \
<script src=\"{root_prefix}assets/app.js\"></script>\n</body>\n</html>\n",
            esc_title = escape_html(&title),
            esc_root_name = escape_html(&root_pkg.name),
            esc_root_ver = escape_html(&root_pkg.version),
            root_prefix = root_prefix,
            esc_prefix = escape_html(&root_prefix),
            esc_path = escape_html(&rel_html_str),
            esc_section = escape_html(&section),
            esc_section_label = escape_html(&section_label),
            esc_root_href = escape_html(&root_href),
            esc_source = escape_html(&source_display),
            article_html = article_html,
            toc_html = toc_html,
        );

        let out_file = portal_dir.join(&rel_html_str);
        if let Some(parent) = out_file.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&out_file, page_html)?;

        rendered_pages.push(RenderedDocPage {
            title,
            nav_title,
            rel_html_path: rel_html_str,
            section,
            section_label,
            headings,
            excerpt,
            pkg_name: package.name.clone(),
            pkg_version: package.version.clone(),
        });
    }

    Ok(rendered_pages)
}

fn collect_doc_files(
    root_dir: &Path,
    current_dir: &Path,
    out_markdown: &mut Vec<(PathBuf, PathBuf)>,
    asset_copy_root: &Path,
    depth: usize,
) -> Result<()> {
    if depth > MAX_WIKI_COPY_DEPTH {
        bail!(
            "Documentation directory exceeds maximum nesting depth ({MAX_WIKI_COPY_DEPTH}) at '{}'",
            current_dir.display()
        );
    }
    for entry_result in fs::read_dir(current_dir)? {
        let entry = entry_result?;
        let path = entry.path();
        let Some(name_str) = path.file_name().and_then(|val| val.to_str()) else {
            continue;
        };
        if name_str.starts_with('.') {
            continue;
        }
        let meta = fs::symlink_metadata(&path)?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_doc_files(root_dir, &path, out_markdown, asset_copy_root, depth + 1)?;
        } else if meta.is_file() {
            let Ok(rel) = path.strip_prefix(root_dir) else {
                continue;
            };
            let ext = path
                .extension()
                .and_then(|val| val.to_str())
                .map(|val| val.to_ascii_lowercase())
                .unwrap_or_default();
            if ext == "md" {
                out_markdown.push((rel.to_path_buf(), path));
            } else if is_allowed_doc_asset(&path) {
                let asset_dst = asset_copy_root.join(rel);
                if let Some(parent) = asset_dst.parent() {
                    fs::create_dir_all(parent)?;
                }
                let _ = fs::copy(&path, &asset_dst);
            }
        }
    }
    Ok(())
}

fn extract_markdown_title(markdown: &str, rel_path: &Path) -> String {
    for line in markdown.lines() {
        let trimmed = line.trim();
        if let Some(heading) = trimmed.strip_prefix("# ") {
            let title = heading.trim();
            if !title.is_empty() {
                return title.to_string();
            }
        }
    }
    rel_path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("Document")
        .replace('_', " ")
}

fn shorten_nav_title(raw_title: &str) -> String {
    let mut cleaned = raw_title.replace('`', "").trim().to_string();
    if let Some(idx) = cleaned.rfind('(')
        && cleaned.ends_with(')')
        && idx > 1
    {
        cleaned = cleaned[..idx].trim().to_string();
    }
    if let Some(stripped) = cleaned.strip_prefix("Solix ")
        && stripped.len() > 4
    {
        cleaned = stripped.trim().to_string();
    }
    for suffix in [
        " Specification",
        " Specifications",
        " Reference",
        " Workflow",
        " Architecture",
        " Subcommand",
        " Subscriber",
        " Diagnostics",
        " Verifiers",
        " Verifier",
        " Modifier",
        " Primitive",
        " Guide",
        " Index",
    ] {
        if let Some(stripped) = cleaned.strip_suffix(suffix)
            && stripped.trim().len() > 1
        {
            cleaned = stripped.trim().to_string();
        }
    }
    for prefix in ["Modifier: ", "Primitive: ", "Primitive Type: "] {
        if let Some(stripped) = cleaned.strip_prefix(prefix)
            && stripped.trim().len() > 1
        {
            cleaned = stripped.trim().to_string();
        }
    }
    cleaned
        .trim_end_matches([' ', ':', '-', '–', '—'])
        .to_string()
}

fn slugify_heading(raw: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in raw.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            out.push(lower);
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

fn extract_plain_excerpt(markdown: &str) -> String {
    let mut excerpt = String::new();
    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('#')
            || trimmed.starts_with("```")
            || trimmed.starts_with('|')
            || trimmed.starts_with('>')
        {
            continue;
        }
        if !excerpt.is_empty() {
            excerpt.push(' ');
        }
        excerpt.push_str(trimmed);
        if excerpt.len() >= 180 {
            excerpt = excerpt.chars().take(180).collect();
            break;
        }
    }
    excerpt
}

fn build_search_index_js(extra_entries: &[String], pages: &[RenderedDocPage]) -> String {
    let mut out = String::from("window.SOLIX_DOCS_INDEX = [\n");
    for raw_entry in extra_entries {
        let _ = writeln!(out, "  {raw_entry},");
    }
    for page in pages {
        let headings_json = page
            .headings
            .iter()
            .map(|heading| json_quote(heading))
            .collect::<Vec<_>>()
            .join(",");
        let _ = writeln!(
            out,
            "  {{\"title\":{},\"navTitle\":{},\"path\":{},\"section\":{},\"sectionLabel\":{},\"headings\":[{}],\"excerpt\":{}}},",
            json_quote(&page.title),
            json_quote(&page.nav_title),
            json_quote(&page.rel_html_path),
            json_quote(&page.section),
            json_quote(&page.section_label),
            headings_json,
            json_quote(&page.excerpt),
        );
    }
    out.push_str("];\n");
    out
}

fn build_dependency_table_html(packages: &[ResolvedDocPackage]) -> String {
    let mut rows = String::new();
    for pkg in packages {
        let role = if pkg.is_root {
            "Root Package"
        } else {
            "Public Dependency"
        };
        let _ = writeln!(
            rows,
            "<tr><td><strong>{}</strong></td><td>v{}</td><td>{}</td></tr>",
            escape_html(&pkg.name),
            escape_html(&pkg.version),
            role
        );
    }
    format!(
        "<h2>Included Packages</h2><table><thead><tr><th>Package</th><th>Version</th><th>Role</th></tr></thead><tbody>{rows}</tbody></table>"
    )
}

fn build_portal_index_html(
    root_pkg: &ResolvedDocPackage,
    packages: &[ResolvedDocPackage],
    pages: &[RenderedDocPage],
    language_wiki_count: usize,
) -> String {
    let mut pkg_rows = String::new();
    if language_wiki_count > 0 {
        let _ = writeln!(
            pkg_rows,
            "<tr><td><strong>solix-language</strong></td><td>v{}</td><td>Language Docs</td><td>{} page(s)</td></tr>",
            env!("CARGO_PKG_VERSION"),
            language_wiki_count
        );
    }
    for pkg in packages {
        let kind = if pkg.is_root {
            "Root Package"
        } else {
            "Public Dependency"
        };
        let count = pages
            .iter()
            .filter(|page| page.pkg_name == pkg.name && page.pkg_version == pkg.version)
            .count();
        let _ = writeln!(
            pkg_rows,
            "<tr><td><strong>{}</strong></td><td>v{}</td><td>{}</td><td>{} page(s)</td></tr>",
            escape_html(&pkg.name),
            escape_html(&pkg.version),
            kind,
            count
        );
    }
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n  <meta charset=\"UTF-8\">\n  \
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">\n  \
<title>{esc_name} v{esc_ver} — Documentation</title>\n  \
<link rel=\"stylesheet\" href=\"assets/style.css\">\n</head>\n\
<body data-root-prefix=\"\" data-current-path=\"index.html\" data-current-section=\"home\">\n  \
<header class=\"topbar\">\n    <div class=\"topbar-left\">\n      \
<button type=\"button\" class=\"menu-toggle\" onclick=\"toggleSidebar()\" aria-label=\"Toggle navigation\">&#9776;</button>\n      \
<a class=\"brand\" href=\"index.html\"><span class=\"brand-badge\">{esc_name}</span><span class=\"brand-title\">Documentation</span></a>\n      \
<span class=\"version-pill\">v{esc_ver}</span>\n    </div>\n    \
<div class=\"search-wrap\">\n      \
<input id=\"wiki-search-input\" type=\"search\" placeholder=\"Search docs, keywords, errors (press /)...\" autocomplete=\"off\" aria-label=\"Search documentation\">\n      \
<div id=\"wiki-search-results\" class=\"search-results\" hidden></div>\n    </div>\n    \
<div class=\"topbar-actions\"><button type=\"button\" id=\"theme-toggle\" class=\"theme-btn\" onclick=\"toggleTheme()\" title=\"Toggle theme\">Theme</button></div>\n  \
</header>\n  <div class=\"layout\">\n    \
<nav id=\"sidebar\" class=\"sidebar\" aria-label=\"Documentation Navigation\"></nav>\n    \
<main class=\"main-content\">\n      <article class=\"doc-article\">\n        \
<h1>{esc_name} v{esc_ver}</h1>\n        \
<p>Offline documentation portal generated from bundled package Markdown docs, all direct dependencies, and transitive <code>visibility: public</code> dependencies.</p>\n        \
<table><thead><tr><th>Package</th><th>Version</th><th>Role</th><th>Docs</th></tr></thead><tbody>{pkg_rows}</tbody></table>\n      \
</article>\n      <footer class=\"doc-footer\"><span>Offline package docs rendered by <strong>solix wiki --pkg</strong></span></footer>\n    \
</main>\n  </div>\n  <script src=\"assets/search_index.js\"></script>\n  <script src=\"assets/app.js\"></script>\n</body>\n</html>\n",
        esc_name = escape_html(&root_pkg.name),
        esc_ver = escape_html(&root_pkg.version),
        pkg_rows = pkg_rows,
    )
}

fn render_markdown_to_html(markdown: &str) -> (String, Vec<TocEntry>) {
    let mut out = String::new();
    let mut toc: Vec<TocEntry> = Vec::new();
    let mut slug_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut in_code = false;
    let mut code_lang = String::new();
    let mut code_buf = String::new();
    let mut in_list = false;
    let mut active_callout: Option<String> = None;
    let mut table_rows: Vec<Vec<String>> = Vec::new();

    let flush_table = |out_buf: &mut String, rows: &mut Vec<Vec<String>>| {
        if rows.is_empty() {
            return;
        }
        out_buf.push_str("<div class=\"table-wrap\"><table>\n<thead><tr>");
        for cell in &rows[0] {
            let _ = write!(out_buf, "<th>{}</th>", render_inline(cell));
        }
        out_buf.push_str("</tr></thead>\n<tbody>\n");
        for row in rows.iter().skip(1) {
            out_buf.push_str("<tr>");
            for cell in row {
                let _ = write!(out_buf, "<td>{}</td>", render_inline(cell));
            }
            out_buf.push_str("</tr>\n");
        }
        out_buf.push_str("</tbody></table></div>\n");
        rows.clear();
    };

    for raw_line in markdown.lines() {
        let trimmed = raw_line.trim();
        if let Some(fence) = trimmed.strip_prefix("```") {
            if in_code {
                if code_lang == "mermaid" {
                    let esc_src = escape_html(&code_buf);
                    let _ = writeln!(
                        out,
                        "<div class=\"code-card mermaid-card\"><div class=\"code-header\"><span>mermaid diagram</span></div><pre class=\"mermaid\"><code>{esc_src}</code></pre></div>"
                    );
                } else {
                    let label = if code_lang.is_empty() {
                        "text"
                    } else {
                        code_lang.as_str()
                    };
                    let highlighted = highlight_code_simple(&code_buf, &code_lang);
                    let _ = writeln!(
                        out,
                        "<div class=\"code-card\"><div class=\"code-header\"><span>{}</span><button type=\"button\" class=\"copy-btn\" onclick=\"copyCodeBlock(this)\">Copy</button></div><pre><code>{highlighted}</code></pre></div>",
                        escape_html(label)
                    );
                }
                code_buf.clear();
                code_lang.clear();
                in_code = false;
            } else {
                if in_list {
                    out.push_str("</ul>\n");
                    in_list = false;
                }
                flush_table(&mut out, &mut table_rows);
                code_lang = fence
                    .trim()
                    .split(',')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase();
                in_code = true;
            }
            continue;
        }
        if in_code {
            code_buf.push_str(raw_line);
            code_buf.push('\n');
            continue;
        }
        if trimmed.is_empty() {
            if in_list {
                out.push_str("</ul>\n");
                in_list = false;
            }
            if active_callout.take().is_some() {
                out.push_str("</div>\n");
            }
            flush_table(&mut out, &mut table_rows);
            continue;
        }
        if trimmed.starts_with("---") && trimmed.chars().all(|ch| ch == '-' || ch == ' ') {
            if in_list {
                out.push_str("</ul>\n");
                in_list = false;
            }
            flush_table(&mut out, &mut table_rows);
            out.push_str("<hr>\n");
            continue;
        }
        if trimmed.starts_with('|') && trimmed.ends_with('|') {
            if trimmed
                .chars()
                .all(|ch| matches!(ch, '|' | '-' | ':' | ' '))
            {
                continue;
            }
            let cells: Vec<String> = trimmed
                .trim_matches('|')
                .split('|')
                .map(|cell| cell.trim().to_string())
                .collect();
            table_rows.push(cells);
            continue;
        }
        flush_table(&mut out, &mut table_rows);

        if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            if !in_list {
                out.push_str("<ul>\n");
                in_list = true;
            }
            let _ = writeln!(out, "<li>{}</li>", render_inline(rest));
            continue;
        }
        if in_list {
            out.push_str("</ul>\n");
            in_list = false;
        }

        if let Some((level, heading_text)) = parse_heading_line(trimmed) {
            let plain = heading_text.replace('`', "");
            let base_slug = slugify_heading(&plain);
            let count = slug_counts.entry(base_slug.clone()).or_insert(0);
            let slug = if *count == 0 {
                base_slug.clone()
            } else {
                format!("{base_slug}-{count}")
            };
            *count += 1;
            if (2..=3).contains(&level) {
                toc.push(TocEntry {
                    level,
                    slug: slug.clone(),
                    label: plain,
                });
            }
            let _ = writeln!(
                out,
                "<h{level} id=\"{}\">{}</h{level}>",
                escape_html(&slug),
                render_inline(heading_text)
            );
            continue;
        }

        if let Some(quote) = trimmed.strip_prefix('>') {
            let quote_body = quote.trim();
            if let Some(alert_kind) = parse_alert_marker(quote_body) {
                if active_callout.take().is_some() {
                    out.push_str("</div>\n");
                }
                let _ = writeln!(
                    out,
                    "<div class=\"callout callout-{alert_kind}\"><div class=\"callout-title\">{}</div>",
                    alert_kind.to_ascii_uppercase()
                );
                active_callout = Some(alert_kind.to_string());
            } else if active_callout.is_some() {
                if !quote_body.is_empty() {
                    let _ = writeln!(out, "<p>{}</p>", render_inline(quote_body));
                }
            } else {
                let _ = writeln!(
                    out,
                    "<blockquote>{}</blockquote>",
                    render_inline(quote_body)
                );
            }
            continue;
        }
        if active_callout.take().is_some() {
            out.push_str("</div>\n");
        }

        let _ = writeln!(out, "<p>{}</p>", render_inline(trimmed));
    }

    if in_code {
        let _ = writeln!(
            out,
            "<div class=\"code-card\"><pre><code>{}</code></pre></div>",
            escape_html(&code_buf)
        );
    }
    if in_list {
        out.push_str("</ul>\n");
    }
    if active_callout.take().is_some() {
        out.push_str("</div>\n");
    }
    flush_table(&mut out, &mut table_rows);
    (out, toc)
}

fn parse_heading_line(trimmed: &str) -> Option<(u8, &str)> {
    let hashes = trimmed.bytes().take_while(|byte| *byte == b'#').count();
    if (1..=6).contains(&hashes) && trimmed.as_bytes().get(hashes) == Some(&b' ') {
        return Some((hashes as u8, trimmed[hashes + 1..].trim()));
    }
    None
}

fn parse_alert_marker(text: &str) -> Option<&'static str> {
    match text.trim() {
        "[!NOTE]" => Some("note"),
        "[!TIP]" => Some("tip"),
        "[!IMPORTANT]" => Some("important"),
        "[!WARNING]" => Some("warning"),
        "[!CAUTION]" => Some("caution"),
        _ => None,
    }
}

fn highlight_code_simple(code: &str, lang: &str) -> String {
    if !matches!(
        lang,
        "solix" | "rust" | "c" | "cpp" | "bash" | "sh" | "yaml" | "toml" | "json"
    ) {
        return escape_html(code);
    }
    let mut out = String::with_capacity(code.len());
    for line in code.lines() {
        let trimmed = line.trim_start();
        if (matches!(lang, "solix" | "rust" | "c" | "cpp") && trimmed.starts_with("//"))
            || (matches!(lang, "bash" | "sh" | "yaml" | "toml") && trimmed.starts_with('#'))
        {
            let _ = writeln!(out, "<span class=\"tok-com\">{}</span>", escape_html(line));
            continue;
        }
        let mut cursor = 0usize;
        let chars: Vec<(usize, char)> = line.char_indices().collect();
        while cursor < chars.len() {
            let (byte_pos, ch) = chars[cursor];
            if ch == '"' || ch == '\'' {
                let mut end = cursor + 1;
                while end < chars.len() {
                    if chars[end].1 == '\\' {
                        end += 2;
                        continue;
                    }
                    if chars[end].1 == ch {
                        end += 1;
                        break;
                    }
                    end += 1;
                }
                let end_byte = if end < chars.len() {
                    chars[end].0
                } else {
                    line.len()
                };
                let _ = write!(
                    out,
                    "<span class=\"tok-str\">{}</span>",
                    escape_html(&line[byte_pos..end_byte])
                );
                cursor = end;
                continue;
            }
            if ch.is_ascii_alphabetic() || ch == '_' {
                let mut end = cursor + 1;
                while end < chars.len()
                    && (chars[end].1.is_ascii_alphanumeric() || chars[end].1 == '_')
                {
                    end += 1;
                }
                let end_byte = if end < chars.len() {
                    chars[end].0
                } else {
                    line.len()
                };
                let word = &line[byte_pos..end_byte];
                if is_keyword_token(word) {
                    let _ = write!(out, "<span class=\"tok-kw\">{word}</span>");
                } else if is_type_token(word) {
                    let _ = write!(out, "<span class=\"tok-ty\">{word}</span>");
                } else {
                    out.push_str(word);
                }
                cursor = end;
                continue;
            }
            if ch.is_ascii_digit() {
                let mut end = cursor + 1;
                while end < chars.len()
                    && (chars[end].1.is_ascii_alphanumeric()
                        || chars[end].1 == '.'
                        || chars[end].1 == '_')
                {
                    end += 1;
                }
                let end_byte = if end < chars.len() {
                    chars[end].0
                } else {
                    line.len()
                };
                let _ = write!(
                    out,
                    "<span class=\"tok-num\">{}</span>",
                    &line[byte_pos..end_byte]
                );
                cursor = end;
                continue;
            }
            match ch {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                _ => out.push(ch),
            }
            cursor += 1;
        }
        out.push('\n');
    }
    out
}

fn is_keyword_token(word: &str) -> bool {
    matches!(
        word,
        "package"
            | "import"
            | "public"
            | "private"
            | "protected"
            | "internal"
            | "class"
            | "interface"
            | "enum"
            | "extends"
            | "implements"
            | "static"
            | "final"
            | "abstract"
            | "virtual"
            | "override"
            | "const"
            | "weak"
            | "native"
            | "extern"
            | "inline"
            | "return"
            | "if"
            | "else"
            | "switch"
            | "case"
            | "default"
            | "for"
            | "while"
            | "do"
            | "break"
            | "continue"
            | "try"
            | "catch"
            | "finally"
            | "throw"
            | "new"
            | "this"
            | "super"
            | "true"
            | "false"
            | "null"
            | "fn"
            | "let"
            | "mut"
            | "pub"
            | "struct"
            | "use"
    )
}

fn is_type_token(word: &str) -> bool {
    matches!(
        word,
        "void"
            | "bool"
            | "char"
            | "string"
            | "int8"
            | "int16"
            | "int32"
            | "int64"
            | "uint8"
            | "uint16"
            | "uint32"
            | "uint64"
            | "float32"
            | "float64"
            | "tuple"
            | "i32"
            | "i64"
            | "u32"
            | "u64"
            | "f32"
            | "f64"
    )
}

fn render_inline(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(after_tick) = rest.strip_prefix('`')
            && let Some(end_idx) = after_tick.find('`')
        {
            let _ = write!(out, "<code>{}</code>", escape_html(&after_tick[..end_idx]));
            rest = &after_tick[end_idx + 1..];
            continue;
        }
        if let Some(after_open) = rest.strip_prefix('[')
            && let Some(mid_idx) = after_open.find("](")
            && let Some(end_idx) = after_open[mid_idx + 2..].find(')')
        {
            let label = &after_open[..mid_idx];
            let raw_href = &after_open[mid_idx + 2..mid_idx + 2 + end_idx];
            let rewritten = rewrite_doc_href(raw_href);
            let _ = write!(
                out,
                "<a href=\"{}\">{}</a>",
                escape_html(&rewritten),
                render_inline(label)
            );
            rest = &after_open[mid_idx + 2 + end_idx + 1..];
            continue;
        }
        if let Some(after_star) = rest.strip_prefix("**")
            && let Some(end_idx) = after_star.find("**")
        {
            let _ = write!(
                out,
                "<strong>{}</strong>",
                render_inline(&after_star[..end_idx])
            );
            rest = &after_star[end_idx + 2..];
            continue;
        }
        if let Some(after_em) = rest.strip_prefix('*')
            && let Some(end_idx) = after_em.find('*')
            && end_idx > 0
        {
            let _ = write!(out, "<em>{}</em>", escape_html(&after_em[..end_idx]));
            rest = &after_em[end_idx + 1..];
            continue;
        }
        if let Some(ch) = rest.chars().next() {
            match ch {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                _ => out.push(ch),
            }
            rest = &rest[ch.len_utf8()..];
        }
    }
    out
}

fn rewrite_doc_href(href: &str) -> String {
    let trimmed = href.trim();
    if is_unsafe_url_scheme(trimmed) {
        return "#".to_string();
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") || trimmed.starts_with('#')
    {
        return trimmed.to_string();
    }
    let (path_part, frag) = match trimmed.split_once('#') {
        Some((left, right)) => (left, Some(right)),
        None => (trimmed, None),
    };
    let mapped = if let Some(prefix) = path_part.strip_suffix("README.md") {
        format!("{prefix}index.html")
    } else if let Some(stem) = path_part.strip_suffix(".md") {
        format!("{stem}.html")
    } else {
        path_part.to_string()
    };
    match frag {
        Some(anchor) => format!("{mapped}#{anchor}"),
        None => mapped,
    }
}

fn is_unsafe_url_scheme(href: &str) -> bool {
    let compact: String = href
        .chars()
        .filter(|ch| !ch.is_control() && !ch.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    compact.starts_with("javascript:")
        || compact.starts_with("vbscript:")
        || compact.starts_with("data:")
        || compact.starts_with("file:")
}

fn escape_html(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn json_quote(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 2);
    out.push('"');
    for ch in raw.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if control.is_control() => {
                let _ = write!(out, "\\u{:04x}", control as u32);
            }
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

const FALLBACK_CSS: &str = r#":root{--bg:#0d1117;--surface:#161b22;--surface-alt:#21262d;--border:#30363d;--text:#e6edf3;--muted:#8b949e;--accent:#58a6ff;--accent-soft:rgba(88,166,255,.15)}
*{box-sizing:border-box}body{margin:0;font-family:ui-sans-serif,system-ui,sans-serif;background:var(--bg);color:var(--text)}
.topbar{display:flex;align-items:center;justify-content:space-between;padding:12px 20px;background:var(--surface);border-bottom:1px solid var(--border)}
.brand-badge{background:var(--accent);color:#0d1117;padding:2px 8px;border-radius:6px;font-weight:700}
.layout{display:grid;grid-template-columns:280px 1fr 220px;min-height:calc(100vh - 53px)}
.sidebar{background:var(--surface);border-right:1px solid var(--border);padding:12px}
.nav-link{display:block;padding:4px 8px;color:var(--muted);text-decoration:none;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.main-content{padding:28px 42px;max-width:920px;line-height:1.65}
"#;

const FALLBACK_JS: &str = "(function(){})();\n";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::build::stage_project_docs;
    use solix_common::project::ProjectConfiguration;
    use tempfile::TempDir;

    fn sample_config(name: &str, docs: Option<DocsConfig>) -> ProjectConfiguration {
        ProjectConfiguration {
            name: name.to_string(),
            version: "1.0.0".to_string(),
            description: None,
            license: None,
            authors: Vec::new(),
            docs,
            entrypoint: None,
        }
    }

    #[test]
    fn allowed_doc_asset_filters_extensions() {
        assert!(is_allowed_doc_asset(Path::new("guide.md")));
        assert!(is_allowed_doc_asset(Path::new("diagram.SVG")));
        assert!(is_allowed_doc_asset(Path::new("shot.png")));
        assert!(!is_allowed_doc_asset(Path::new("secret.rs")));
        assert!(!is_allowed_doc_asset(Path::new("bin.slxb")));
        assert!(!is_allowed_doc_asset(Path::new("script.sh")));
    }

    #[test]
    fn stage_project_docs_respects_allowlist_and_readme_fallback() {
        let tmp = TempDir::new().expect("tempdir");
        let root = tmp.path();
        fs::create_dir_all(root.join("docs")).expect("mkdir docs");
        fs::write(root.join("README.md"), "# Root Readme\n").expect("write readme");
        fs::write(root.join("docs/guide.md"), "# Guide\n").expect("write guide");
        fs::write(root.join("docs/.hidden.md"), "# Hidden\n").expect("write hidden");
        fs::write(root.join("docs/ignore.rs"), "fn main() {}").expect("write ignore");

        let stage = root.join("stage");
        stage_project_docs(root, &sample_config("demo", None), false, &stage)
            .expect("skip docs when profile disables");
        assert!(!stage.join("docs").exists());

        stage_project_docs(root, &sample_config("demo", None), true, &stage).expect("stage docs");
        assert!(stage.join("docs/guide.md").is_file());
        assert!(stage.join("docs/README.md").is_file());
        assert!(!stage.join("docs/.hidden.md").exists());
        assert!(!stage.join("docs/ignore.rs").exists());

        let disabled_stage = root.join("stage_disabled");
        stage_project_docs(
            root,
            &sample_config("demo", Some(DocsConfig::Enabled(false))),
            true,
            &disabled_stage,
        )
        .expect("stage disabled");
        assert!(!disabled_stage.join("docs").exists());

        let bad_stage = root.join("stage_bad");
        assert!(
            stage_project_docs(
                root,
                &sample_config("demo", Some(DocsConfig::Path("../escape".to_string()))),
                true,
                &bad_stage,
            )
            .is_err()
        );
    }

    #[test]
    fn portal_includes_direct_deps_and_only_transitive_public_deps() {
        let tmp = TempDir::new().expect("tempdir");
        let root_a = tmp.path().join("pkg_a");
        let root_b = tmp.path().join("pkg_b");
        let root_c = tmp.path().join("pkg_c");
        let root_d = tmp.path().join("pkg_d");
        for dir in [&root_a, &root_b, &root_c, &root_d] {
            fs::create_dir_all(dir.join("docs")).expect("mkdir");
        }
        fs::write(root_a.join("docs/README.md"), "# Alpha\nRoot doc.\n").expect("write a");
        fs::write(
            root_b.join("docs/README.md"),
            "# Beta\nDirect public dep.\n",
        )
        .expect("write b");
        fs::write(
            root_c.join("docs/README.md"),
            "# Gamma\nDirect private dep.\n",
        )
        .expect("write c");
        fs::write(
            root_d.join("docs/README.md"),
            "# Delta\nTransitive private dep.\n",
        )
        .expect("write d");

        fs::write(
            root_d.join("manifest.yaml"),
            "configuration:\n  name: pkg_d\n  version: \"1.0.0\"\nprofiles:\n  release:\n    kind: library\n",
        )
        .expect("manifest d");
        fs::write(
            root_c.join("manifest.yaml"),
            "configuration:\n  name: pkg_c\n  version: \"1.0.0\"\nprofiles:\n  release:\n    kind: library\n",
        )
        .expect("manifest c");
        fs::write(
            root_b.join("manifest.yaml"),
            "configuration:\n  name: pkg_b\n  version: \"1.0.0\"\nprofiles:\n  release:\n    kind: library\n    dependencies:\n      pkg_a:\n        version: \"1.0.0\"\n        path: \"../pkg_a\"\n        visibility: public\n      pkg_d:\n        version: \"1.0.0\"\n        path: \"../pkg_d\"\n        visibility: private\n",
        )
        .expect("manifest b cycle");
        fs::write(
            root_a.join("manifest.yaml"),
            "configuration:\n  name: pkg_a\n  version: \"1.0.0\"\nprofiles:\n  release:\n    kind: library\n    dependencies:\n      pkg_b:\n        version: \"1.0.0\"\n        path: \"../pkg_b\"\n        visibility: public\n      pkg_c:\n        version: \"1.0.0\"\n        path: \"../pkg_c\"\n        visibility: private\n",
        )
        .expect("manifest a");

        let out_dir = tmp.path().join("out_portal");
        let idx_path = build_package_wiki_portal(
            root_a.to_str().expect("utf8 path"),
            Some(&tmp.path().join("store")),
            Some(&out_dir),
        )
        .expect("build portal");
        let idx_html = fs::read_to_string(&idx_path).expect("read index");
        assert!(idx_html.contains("pkg_a"));
        assert!(idx_html.contains("pkg_b"));
        assert!(idx_html.contains("pkg_c"));
        assert!(!idx_html.contains("pkg_d"));
        assert!(out_dir.join("dependencies/pkg_b/index.html").is_file());
        assert!(out_dir.join("dependencies/pkg_c/index.html").is_file());
        assert!(!out_dir.join("dependencies/pkg_d/index.html").exists());
    }

    #[test]
    fn rewrite_doc_href_blocks_unsafe_schemes_and_rewrites_trailing_readme() {
        assert_eq!(rewrite_doc_href("javascript:alert(1)"), "#");
        assert_eq!(rewrite_doc_href("  JaVa\tScRiPt:alert(1)"), "#");
        assert_eq!(rewrite_doc_href("data:text/html,<script>"), "#");
        assert_eq!(rewrite_doc_href("vbscript:msgbox(1)"), "#");
        assert_eq!(rewrite_doc_href("file:///etc/passwd"), "#");
        assert_eq!(
            rewrite_doc_href("README.md/sub/README.md#top"),
            "README.md/sub/index.html#top"
        );
        assert_eq!(rewrite_doc_href("guide/intro.md#s1"), "guide/intro.html#s1");
    }

    #[test]
    fn resolve_project_docs_dir_rejects_traversal_and_absolute_paths() {
        let tmp = TempDir::new().expect("tempdir");
        let root = tmp.path();
        let make_manifest = |docs_yaml: &str| {
            let yaml = format!(
                "configuration:\n  name: demo\n  version: \"0.1.0\"\n  {docs_yaml}\nprofiles:\n  release:\n    optimization_level: 3\n"
            );
            ProjectManifest::from_yaml_str(&yaml).expect("parse manifest")
        };
        assert_eq!(
            resolve_project_docs_dir(root, &make_manifest("docs: \"../etc\"")),
            root.join(".solix_docs_disabled")
        );
        assert_eq!(
            resolve_project_docs_dir(root, &make_manifest("docs: \"/etc/passwd\"")),
            root.join(".solix_docs_disabled")
        );
        assert_eq!(
            resolve_project_docs_dir(root, &make_manifest("docs: \"handbook\"")),
            root.join("handbook")
        );
    }

    #[test]
    fn export_package_docs_supports_raw_and_html_zip() {
        let tmp = TempDir::new().expect("tempdir");
        let root = tmp.path().join("demo");
        fs::create_dir_all(root.join("docs/guide")).expect("mkdir docs");
        fs::write(root.join("docs/README.md"), "# Demo\nHello.\n").expect("write readme");
        fs::write(root.join("docs/guide/intro.md"), "# Intro\n").expect("write intro");
        fs::write(
            root.join("manifest.yaml"),
            "configuration:\n  name: demo\n  version: \"1.0.0\"\nprofiles:\n  release:\n    optimization_level: 3\n    docs: true\n",
        )
        .expect("write manifest");

        let raw_zip = tmp.path().join("demo-md.zip");
        let out_raw = export_package_docs(
            root.to_str().expect("utf8 path"),
            Some(&tmp.path().join("store")),
            Some(&raw_zip),
            true,
        )
        .expect("export raw zip");
        assert_eq!(out_raw, raw_zip);
        assert!(raw_zip.is_file());
        let raw_file = fs::File::open(&raw_zip).expect("open raw zip");
        let mut raw_archive = ZipArchive::new(raw_file).expect("read raw zip");
        let mut raw_names = Vec::new();
        for idx in 0..raw_archive.len() {
            let entry = raw_archive.by_index(idx).expect("raw entry");
            raw_names.push(entry.name().expect("entry name").to_string());
        }
        assert!(raw_names.contains(&"README.md".to_string()));
        assert!(raw_names.contains(&"guide/intro.md".to_string()));

        let html_zip = tmp.path().join("demo-html.zip");
        let out_html = export_package_docs(
            root.to_str().expect("utf8 path"),
            Some(&tmp.path().join("store")),
            Some(&html_zip),
            false,
        )
        .expect("export html zip");
        assert_eq!(out_html, html_zip);
        assert!(html_zip.is_file());
        let html_file = fs::File::open(&html_zip).expect("open html zip");
        let mut html_archive = ZipArchive::new(html_file).expect("read html zip");
        let mut html_names = Vec::new();
        for idx in 0..html_archive.len() {
            let entry = html_archive.by_index(idx).expect("html entry");
            html_names.push(entry.name().expect("entry name").to_string());
        }
        assert!(html_names.contains(&"index.html".to_string()));
        assert!(html_names.contains(&"guide/intro.html".to_string()));
    }
}
