//! Pure-Rust offline HTML documentation portal generator for `--pkg` targets and transitive `public` dependencies.

#![forbid(unsafe_code)]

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
    excerpt: String,
    pkg_name: String,
    pkg_version: String,
    is_dep: bool,
}

/// Builds (or reuses from cache) a unified offline HTML portal for `--pkg <TARGET>`
/// and its transitive `visibility: public` dependencies (or all dependencies when `include_private`).
///
/// # Errors
/// Returns an error if the target cannot be resolved, contains unsafe archive entries, or fails to write output.
pub fn build_package_wiki_portal(
    target: &str,
    pkg_dir_override: Option<&Path>,
    include_private: bool,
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
        include_private,
        true,
        &mut visited,
        &mut packages,
    )?;

    if packages.is_empty() {
        bail!("No package could be resolved for '--pkg {target}'.");
    }

    let root_pkg = &packages[0];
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
    fs::write(assets_dir.join("style.css"), PORTAL_CSS)?;
    fs::write(assets_dir.join("app.js"), PORTAL_JS)?;

    let mut all_pages: Vec<RenderedDocPage> = Vec::new();
    for package in &packages {
        let pkg_pages = render_single_package_docs(package, &portal_dir)?;
        all_pages.extend(pkg_pages);
    }

    let search_index_js = build_search_index_js(&all_pages);
    fs::write(assets_dir.join("search_index.js"), search_index_js)?;

    let index_html = build_portal_index_html(root_pkg, &packages, &all_pages);
    let index_path = portal_dir.join("index.html");
    fs::write(&index_path, index_html)?;

    Ok(index_path)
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
    include_private: bool,
    is_root: bool,
    visited: &mut BTreeSet<String>,
    out_packages: &mut Vec<ResolvedDocPackage>,
) -> Result<()> {
    let candidate_path = Path::new(target);
    if candidate_path.is_dir() {
        let canonical_dir = fs::canonicalize(candidate_path)
            .unwrap_or_else(|_| candidate_path.to_path_buf());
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
            include_private,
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
            include_private,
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
        include_private,
        is_root,
        visited,
        out_packages,
    )
}

fn collect_archive_and_deps(
    archive_path: &Path,
    store_dir: &Path,
    staging_root: &Path,
    include_private: bool,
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
        let mut entry = zip_reader.by_index(index)?;
        let entry_name = entry.name()?.replace('\\', "/");
        if entry_name == "manifest.yaml" || entry_name == "manifest.yml" {
            let mut text = String::new();
            entry.read_to_string(&mut text)?;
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
        include_private,
        visited,
        out_packages,
    )
}

fn collect_manifest_deps(
    base_dir: &Path,
    manifest: &ProjectManifest,
    store_dir: &Path,
    staging_root: &Path,
    include_private: bool,
    visited: &mut BTreeSet<String>,
    out_packages: &mut Vec<ResolvedDocPackage>,
) -> Result<()> {
    let mut deps_by_name: BTreeMap<String, (Option<String>, String, Option<String>)> =
        BTreeMap::new();
    for profile in manifest.profiles.values() {
        for (dep_name, dep_spec) in &profile.dependencies {
            let is_public = dep_spec.visibility == DependencyVisibility::Public;
            if !is_public && !include_private {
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
            deps_by_name.entry(dep_name.clone()).or_insert((
                dep_spec.path.clone(),
                spec,
                dep_spec.github.clone(),
            ));
        }
    }

    for (dep_path, dep_spec, _github) in deps_by_name.values() {
        if let Some(rel_path) = dep_path {
            let resolved_dir = base_dir.join(rel_path);
            if resolved_dir.is_dir() {
                if let Some(target_str) = resolved_dir.to_str() {
                    let _ = collect_target_and_deps(
                        target_str,
                        store_dir,
                        staging_root,
                        include_private,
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
                include_private,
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

fn extract_docs_from_zip(
    zip_reader: &mut ZipArchive<fs::File>,
    dest_docs_dir: &Path,
) -> Result<()> {
    for index in 0..zip_reader.len() {
        let mut entry = zip_reader.by_index(index)?;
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
        let out_path = dest_docs_dir.join(rel_path);
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut buffer = Vec::new();
        entry.read_to_end(&mut buffer)?;
        fs::write(&out_path, buffer)?;
    }
    Ok(())
}

fn resolve_project_docs_dir(project_root: &Path, manifest: &ProjectManifest) -> PathBuf {
    match &manifest.configuration.docs {
        Some(DocsConfig::Enabled(false)) => project_root.join(".solix_docs_disabled"),
        Some(DocsConfig::Path(custom)) if !custom.trim().is_empty() => {
            project_root.join(custom.trim())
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
    if cleaned.is_empty() {
        "package".to_string()
    } else {
        cleaned
    }
}

fn render_single_package_docs(
    package: &ResolvedDocPackage,
    portal_dir: &Path,
) -> Result<Vec<RenderedDocPage>> {
    let pkg_slug = format!(
        "{}-{}",
        sanitize_segment(&package.name),
        sanitize_segment(&package.version)
    );
    let pkg_out_dir = portal_dir.join("pkgs").join(&pkg_slug);
    fs::create_dir_all(&pkg_out_dir)?;

    let mut md_files: Vec<(PathBuf, PathBuf)> = Vec::new();
    if package.docs_dir.is_dir() {
        collect_doc_files(
            &package.docs_dir,
            &package.docs_dir,
            &mut md_files,
            &pkg_out_dir,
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
        let rel_html = rel_md.with_extension("html");
        let rel_html_str = format!(
            "pkgs/{}/{}",
            pkg_slug,
            rel_html.to_string_lossy().replace('\\', "/")
        );
        let depth = rel_html_str.matches('/').count();
        let root_prefix = "../".repeat(depth);
        let title = extract_markdown_title(&markdown_text, &rel_md);
        let nav_title = shorten_nav_title(&title);
        let body_html = render_markdown_to_html(&markdown_text);
        let excerpt = extract_plain_excerpt(&markdown_text);

        let page_html = format!(
            "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n\
<title>{esc_title} — {esc_pkg} v{esc_ver}</title>\n\
<link rel=\"stylesheet\" href=\"{root_prefix}assets/style.css\">\n\
</head>\n<body>\n\
<header class=\"topbar\"><a class=\"brand\" href=\"{root_prefix}index.html\">\
<span class=\"badge\">{esc_pkg}</span> v{esc_ver} Docs</a>\
<input id=\"search\" type=\"search\" placeholder=\"Search docs...\"></header>\n\
<div class=\"layout\"><nav id=\"sidebar\" class=\"sidebar\"></nav>\n\
<main class=\"content\">{body_html}</main></div>\n\
<script>window.SOLIX_ROOT_PREFIX=\"{root_prefix}\";window.SOLIX_CURRENT_PATH=\"{rel_html_str}\";</script>\n\
<script src=\"{root_prefix}assets/search_index.js\"></script>\n\
<script src=\"{root_prefix}assets/app.js\"></script>\n\
</body>\n</html>\n",
            esc_title = escape_html(&title),
            esc_pkg = escape_html(&package.name),
            esc_ver = escape_html(&package.version),
            root_prefix = root_prefix,
            body_html = body_html,
            rel_html_str = escape_html(&rel_html_str),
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
            excerpt,
            pkg_name: package.name.clone(),
            pkg_version: package.version.clone(),
            is_dep: !package.is_root,
        });
    }

    Ok(rendered_pages)
}

fn collect_doc_files(
    root_dir: &Path,
    current_dir: &Path,
    out_markdown: &mut Vec<(PathBuf, PathBuf)>,
    pkg_out_dir: &Path,
) -> Result<()> {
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
            collect_doc_files(root_dir, &path, out_markdown, pkg_out_dir)?;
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
                let asset_dst = pkg_out_dir.join(rel);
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
    for suffix in [
        " Specification",
        " Specifications",
        " Reference",
        " Workflow",
        " Architecture",
        " Modifier",
        " Primitive",
        " Guide",
        " Index",
    ] {
        if let Some(stripped) = cleaned.strip_suffix(suffix)
            && stripped.trim().len() > 2
        {
            cleaned = stripped.trim().to_string();
        }
    }
    cleaned
        .trim_end_matches([' ', ':', '-', '–', '—'])
        .to_string()
}

fn extract_plain_excerpt(markdown: &str) -> String {
    let mut excerpt = String::new();
    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('#')
            || trimmed.starts_with("```")
            || trimmed.starts_with('|')
        {
            continue;
        }
        if !excerpt.is_empty() {
            excerpt.push(' ');
        }
        excerpt.push_str(trimmed);
        if excerpt.len() >= 180 {
            excerpt.truncate(180);
            break;
        }
    }
    excerpt
}

fn build_search_index_js(pages: &[RenderedDocPage]) -> String {
    let mut out = String::from("window.SOLIX_DOCS_INDEX = [\n");
    for page in pages {
        let _ = writeln!(
            out,
            "  {{\"title\":{},\"navTitle\":{},\"path\":{},\"pkg\":{},\"version\":{},\"isDep\":{},\"excerpt\":{}}},",
            json_quote(&page.title),
            json_quote(&page.nav_title),
            json_quote(&page.rel_html_path),
            json_quote(&page.pkg_name),
            json_quote(&page.pkg_version),
            if page.is_dep { "true" } else { "false" },
            json_quote(&page.excerpt),
        );
    }
    out.push_str("];\n");
    out
}

fn build_portal_index_html(
    root_pkg: &ResolvedDocPackage,
    packages: &[ResolvedDocPackage],
    pages: &[RenderedDocPage],
) -> String {
    let mut pkg_rows = String::new();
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
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n\
<title>{esc_name} v{esc_ver} — Solix Package Docs</title>\n\
<link rel=\"stylesheet\" href=\"assets/style.css\">\n\
</head>\n<body>\n\
<header class=\"topbar\"><a class=\"brand\" href=\"index.html\">\
<span class=\"badge\">{esc_name}</span> v{esc_ver} Docs</a>\
<input id=\"search\" type=\"search\" placeholder=\"Search docs...\"></header>\n\
<div class=\"layout\"><nav id=\"sidebar\" class=\"sidebar\"></nav>\n\
<main class=\"content\"><h1>{esc_name} v{esc_ver}</h1>\
<p>Offline documentation portal generated from bundled package Markdown docs and transitive <code>visibility: public</code> dependencies.</p>\
<table><thead><tr><th>Package</th><th>Version</th><th>Role</th><th>Docs</th></tr></thead>\
<tbody>{pkg_rows}</tbody></table></main></div>\n\
<script>window.SOLIX_ROOT_PREFIX=\"\";window.SOLIX_CURRENT_PATH=\"index.html\";</script>\n\
<script src=\"assets/search_index.js\"></script>\n\
<script src=\"assets/app.js\"></script>\n\
</body>\n</html>\n",
        esc_name = escape_html(&root_pkg.name),
        esc_ver = escape_html(&root_pkg.version),
        pkg_rows = pkg_rows,
    )
}

fn render_markdown_to_html(markdown: &str) -> String {
    let mut out = String::new();
    let mut in_code = false;
    let mut in_list = false;
    let mut in_table = false;

    for raw_line in markdown.lines() {
        let trimmed = raw_line.trim();
        if let Some(fence) = trimmed.strip_prefix("```") {
            if in_code {
                out.push_str("</code></pre>\n");
                in_code = false;
            } else {
                if in_list {
                    out.push_str("</ul>\n");
                    in_list = false;
                }
                if in_table {
                    out.push_str("</tbody></table>\n");
                    in_table = false;
                }
                let code_lang = fence.trim();
                let _ = writeln!(out, "<pre><code class=\"lang-{}\">", escape_html(code_lang));
                in_code = true;
            }
            continue;
        }
        if in_code {
            out.push_str(&escape_html(raw_line));
            out.push('\n');
            continue;
        }
        if trimmed.is_empty() {
            if in_list {
                out.push_str("</ul>\n");
                in_list = false;
            }
            if in_table {
                out.push_str("</tbody></table>\n");
                in_table = false;
            }
            continue;
        }
        if trimmed.starts_with('|') && trimmed.ends_with('|') {
            if trimmed
                .chars()
                .all(|ch| matches!(ch, '|' | '-' | ':' | ' '))
            {
                continue;
            }
            let cells: Vec<&str> = trimmed
                .trim_matches('|')
                .split('|')
                .map(str::trim)
                .collect();
            if !in_table {
                out.push_str("<table><tbody>\n");
                in_table = true;
            }
            out.push_str("<tr>");
            for cell in cells {
                let _ = write!(out, "<td>{}</td>", render_inline(cell));
            }
            out.push_str("</tr>\n");
            continue;
        }
        if in_table {
            out.push_str("</tbody></table>\n");
            in_table = false;
        }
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
        if let Some(heading) = trimmed.strip_prefix("### ") {
            let _ = writeln!(out, "<h3>{}</h3>", render_inline(heading));
        } else if let Some(heading) = trimmed.strip_prefix("## ") {
            let _ = writeln!(out, "<h2>{}</h2>", render_inline(heading));
        } else if let Some(heading) = trimmed.strip_prefix("# ") {
            let _ = writeln!(out, "<h1>{}</h1>", render_inline(heading));
        } else if let Some(quote) = trimmed.strip_prefix("> ") {
            let _ = writeln!(out, "<blockquote>{}</blockquote>", render_inline(quote));
        } else {
            let _ = writeln!(out, "<p>{}</p>", render_inline(trimmed));
        }
    }

    if in_code {
        out.push_str("</code></pre>\n");
    }
    if in_list {
        out.push_str("</ul>\n");
    }
    if in_table {
        out.push_str("</tbody></table>\n");
    }
    out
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
                escape_html(label)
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
                escape_html(&after_star[..end_idx])
            );
            rest = &after_star[end_idx + 2..];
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
    if href.starts_with("http://") || href.starts_with("https://") || href.starts_with('#') {
        return href.to_string();
    }
    if let Some((path_part, frag)) = href.split_once('#') {
        if let Some(stem) = path_part.strip_suffix(".md") {
            return format!("{stem}.html#{frag}");
        }
        return href.to_string();
    }
    if let Some(stem) = href.strip_suffix(".md") {
        return format!("{stem}.html");
    }
    href.to_string()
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

const PORTAL_CSS: &str = r#":root{--bg:#0d1117;--surface:#161b22;--alt:#21262d;--border:#30363d;--text:#e6edf3;--muted:#8b949e;--accent:#58a6ff}
*{box-sizing:border-box}body{margin:0;font-family:ui-sans-serif,system-ui,sans-serif;background:var(--bg);color:var(--text)}
.topbar{display:flex;align-items:center;gap:16px;padding:12px 20px;background:var(--surface);border-bottom:1px solid var(--border);position:sticky;top:0;z-index:10}
.brand{color:var(--text);text-decoration:none;font-weight:600;display:flex;align-items:center;gap:8px}
.badge{background:var(--accent);color:#0d1117;padding:2px 8px;border-radius:6px;font-size:12px;font-weight:700}
#search{flex:1;max-width:420px;padding:6px 12px;border-radius:6px;border:1px solid var(--border);background:var(--bg);color:var(--text)}
.layout{display:grid;grid-template-columns:280px 1fr;min-height:calc(100vh - 53px)}
.sidebar{background:var(--surface);border-right:1px solid var(--border);padding:14px 10px;overflow-y:auto;max-height:calc(100vh - 53px);position:sticky;top:53px}
.sidebar h4{margin:14px 8px 6px;font-size:11px;text-transform:uppercase;letter-spacing:.05em;color:var(--muted)}
.nav-link{display:block;padding:4px 8px;border-radius:5px;color:var(--muted);text-decoration:none;font-size:13px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.nav-link:hover{background:var(--alt);color:var(--text)}.nav-link.active{background:rgba(88,166,255,.15);color:var(--accent);font-weight:600}
.content{padding:28px 42px;max-width:920px;line-height:1.65}
.content a{color:var(--accent)}.content pre{background:var(--surface);border:1px solid var(--border);border-radius:8px;padding:14px;overflow-x:auto}
.content code{font-family:ui-monospace,monospace;font-size:.9em}
.content table{border-collapse:collapse;width:100%;margin:16px 0}.content th,.content td{border:1px solid var(--border);padding:8px 12px;text-align:left}
.content blockquote{margin:14px 0;padding:8px 16px;border-left:3px solid var(--accent);background:var(--surface);color:var(--muted)}
"#;

const PORTAL_JS: &str = r#"(function(){
var root=window.SOLIX_ROOT_PREFIX||"";
var cur=window.SOLIX_CURRENT_PATH||"index.html";
var items=window.SOLIX_DOCS_INDEX||[];
var sidebar=document.getElementById("sidebar");
var search=document.getElementById("search");
function esc(s){return String(s).replace(/&/g,"&amp;").replace(/</g,"&lt;").replace(/>/g,"&gt;").replace(/"/g,"&quot;");}
function render(q){
  if(!sidebar)return;
  var query=(q||"").trim().toLowerCase();
  var groups={};
  items.forEach(function(it){
    if(query&&(it.title+" "+it.excerpt+" "+it.pkg).toLowerCase().indexOf(query)===-1)return;
    var key=(it.isDep?"dep:":"root:")+it.pkg+" v"+it.version;
    if(!groups[key])groups[key]=[];
    groups[key].push(it);
  });
  var html=['<a class="nav-link'+(cur==="index.html"?" active":"")+'" href="'+esc(root+"index.html")+'">Overview</a>'];
  Object.keys(groups).forEach(function(k){
    var label=k.replace(/^root:/,"").replace(/^dep:/,"Dep: ");
    html.push("<h4>"+esc(label)+"</h4>");
    groups[k].forEach(function(it){
      var cls=it.path===cur?"nav-link active":"nav-link";
      html.push('<a class="'+cls+'" title="'+esc(it.title)+'" href="'+esc(root+it.path)+'">'+esc(it.navTitle||it.title)+"</a>");
    });
  });
  sidebar.innerHTML=html.join("");
}
render("");
if(search){search.addEventListener("input",function(){render(search.value);});}
})();
"#;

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
        stage_project_docs(root, &sample_config("demo", None), &stage).expect("stage docs");
        assert!(stage.join("docs/guide.md").is_file());
        assert!(stage.join("docs/README.md").is_file());
        assert!(!stage.join("docs/.hidden.md").exists());
        assert!(!stage.join("docs/ignore.rs").exists());

        let disabled_stage = root.join("stage_disabled");
        stage_project_docs(
            root,
            &sample_config("demo", Some(DocsConfig::Enabled(false))),
            &disabled_stage,
        )
        .expect("stage disabled");
        assert!(!disabled_stage.join("docs").exists());

        let bad_stage = root.join("stage_bad");
        assert!(
            stage_project_docs(
                root,
                &sample_config("demo", Some(DocsConfig::Path("../escape".to_string()))),
                &bad_stage,
            )
            .is_err()
        );
    }

    #[test]
    fn portal_includes_transitive_public_deps_and_hides_private_by_default() {
        let tmp = TempDir::new().expect("tempdir");
        let root_a = tmp.path().join("pkg_a");
        let root_b = tmp.path().join("pkg_b");
        let root_c = tmp.path().join("pkg_c");
        for dir in [&root_a, &root_b, &root_c] {
            fs::create_dir_all(dir.join("docs")).expect("mkdir");
        }
        fs::write(root_a.join("docs/README.md"), "# Alpha\nRoot doc.\n").expect("write a");
        fs::write(root_b.join("docs/README.md"), "# Beta\nPublic dep doc.\n").expect("write b");
        fs::write(root_c.join("docs/README.md"), "# Gamma\nPrivate dep doc.\n").expect("write c");

        fs::write(
            root_c.join("manifest.yaml"),
            "configuration:\n  name: pkg_c\n  version: \"1.0.0\"\nprofiles:\n  release:\n    kind: library\n",
        )
        .expect("manifest c");
        fs::write(
            root_b.join("manifest.yaml"),
            "configuration:\n  name: pkg_b\n  version: \"1.0.0\"\nprofiles:\n  release:\n    kind: library\n    dependencies:\n      pkg_a:\n        version: \"1.0.0\"\n        path: \"../pkg_a\"\n        visibility: public\n",
        )
        .expect("manifest b cycle");
        fs::write(
            root_a.join("manifest.yaml"),
            "configuration:\n  name: pkg_a\n  version: \"1.0.0\"\nprofiles:\n  release:\n    kind: library\n    dependencies:\n      pkg_b:\n        version: \"1.0.0\"\n        path: \"../pkg_b\"\n        visibility: public\n      pkg_c:\n        version: \"1.0.0\"\n        path: \"../pkg_c\"\n        visibility: private\n",
        )
        .expect("manifest a");

        let out_public = tmp.path().join("out_public");
        let idx_pub = build_package_wiki_portal(
            root_a.to_str().expect("utf8 path"),
            Some(&tmp.path().join("store")),
            false,
            Some(&out_public),
        )
        .expect("build public portal");
        let pub_index = fs::read_to_string(&idx_pub).expect("read index");
        assert!(pub_index.contains("pkg_a"));
        assert!(pub_index.contains("pkg_b"));
        assert!(!pub_index.contains("pkg_c"));

        let out_all = tmp.path().join("out_all");
        let idx_all = build_package_wiki_portal(
            root_a.to_str().expect("utf8 path"),
            Some(&tmp.path().join("store")),
            true,
            Some(&out_all),
        )
        .expect("build all portal");
        let all_index = fs::read_to_string(&idx_all).expect("read all index");
        assert!(all_index.contains("pkg_a"));
        assert!(all_index.contains("pkg_b"));
        assert!(all_index.contains("pkg_c"));
    }
}
