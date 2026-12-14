//! Build script for `solix-toolchain`.
//!
//! Stages `assets/` into the target output directory alongside the `solix` binary and generates
//! `OUT_DIR/embedded_assets.rs` so standalone release binaries remain self-contained.

#![forbid(unsafe_code)]

use std::env;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

fn copy_dir_all(source: &Path, destination: &Path) -> std::io::Result<()> {
    fs::create_dir_all(destination)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let entry_type = entry.file_type()?;
        let target_path = destination.join(entry.file_name());
        if entry_type.is_dir() {
            copy_dir_all(&entry.path(), &target_path)?;
        } else {
            fs::copy(entry.path(), target_path)?;
        }
    }
    Ok(())
}

fn escape_rust_string(raw_value: &str) -> String {
    raw_value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn find_vsix_in_dir(directory: &Path) -> Option<(String, PathBuf)> {
    if !directory.is_dir() {
        return None;
    }

    let canonical_name = "solix-language.vsix";
    let canonical_path = directory.join(canonical_name);
    if canonical_path.is_file() {
        return Some((canonical_name.to_string(), canonical_path));
    }

    let entries = fs::read_dir(directory).ok()?;
    let mut candidates: Vec<(String, PathBuf)> = Vec::new();
    for entry_result in entries.flatten() {
        let entry_path = entry_result.path();
        if entry_path.is_file()
            && entry_path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension_str| extension_str.eq_ignore_ascii_case("vsix"))
        {
            let file_name = entry_result.file_name().to_string_lossy().to_string();
            candidates.push((file_name, entry_path));
        }
    }
    candidates.sort_by(|left, right| left.0.cmp(&right.0));
    candidates.pop()
}

fn collect_wiki_docs_recursive(
    base_dir: &Path,
    current_dir: &Path,
    collected: &mut Vec<(String, PathBuf)>,
) {
    let Ok(entries) = fs::read_dir(current_dir) else {
        return;
    };

    for entry_result in entries.flatten() {
        let entry_path = entry_result.path();
        if entry_path.is_dir() {
            println!("cargo:rerun-if-changed={}", entry_path.display());
            collect_wiki_docs_recursive(base_dir, &entry_path, collected);
        } else if entry_path.is_file()
            && let Ok(relative) = entry_path.strip_prefix(base_dir)
        {
            println!("cargo:rerun-if-changed={}", entry_path.display());
            let rel_posix = relative
                .components()
                .filter_map(|component| match component {
                    std::path::Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
                    _ => None,
                })
                .collect::<Vec<String>>()
                .join("/");
            if !rel_posix.is_empty() {
                collected.push((rel_posix, entry_path));
            }
        }
    }
}

fn collect_wiki_docs(docs_dir: &Path) -> Vec<(String, PathBuf)> {
    let mut wiki_docs: Vec<(String, PathBuf)> = Vec::new();
    if !docs_dir.is_dir() {
        return wiki_docs;
    }
    println!("cargo:rerun-if-changed={}", docs_dir.display());
    collect_wiki_docs_recursive(docs_dir, docs_dir, &mut wiki_docs);
    wiki_docs.sort_by(|left, right| left.0.cmp(&right.0));
    wiki_docs
}

fn write_zip_blob(out_path: &Path, entries: &[(String, Vec<u8>)]) {
    let mut compressed: Vec<u8> = Vec::new();
    if !entries.is_empty() {
        let mut out_buf = std::io::Cursor::new(&mut compressed);
        let mut zip_out = zip::ZipWriter::new(&mut out_buf);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .compression_level(Some(9))
            .last_modified_time(zip::DateTime::default());
        for (rel_path, payload) in entries {
            if zip_out.start_file(rel_path, options).is_ok() {
                let _ = zip_out.write_all(payload);
            }
        }
        let _ = zip_out.finish();
    }
    let unchanged = fs::read(out_path).ok().as_deref() == Some(compressed.as_slice());
    if !unchanged && let Ok(mut file) = File::create(out_path) {
        let _ = file.write_all(&compressed);
    }
}

fn generate_embedded_assets(manifest_dir: &Path, out_dir: &Path) {
    let source_assets = manifest_dir.join("assets");
    let vscode_dir = source_assets.join("vscode");
    let wiki_docs_dir = source_assets.join("docs");

    if vscode_dir.exists() {
        println!("cargo:rerun-if-changed={}", vscode_dir.display());
    }

    let wiki_docs = collect_wiki_docs(&wiki_docs_dir);

    let mut packed_wiki: Vec<(String, Vec<u8>)> = Vec::with_capacity(wiki_docs.len());
    for (rel_path, doc_file_path) in &wiki_docs {
        if let Ok(raw_bytes) = fs::read(doc_file_path) {
            packed_wiki.push((rel_path.clone(), raw_bytes));
        }
    }
    let wiki_pack_path = out_dir.join("embedded_wiki.pack");
    write_zip_blob(&wiki_pack_path, &packed_wiki);

    let fallback_editors_vscode = manifest_dir
        .join("..")
        .join("..")
        .join("editors")
        .join("vscode");
    let fallback_editors_vscode_build = fallback_editors_vscode.join("build");
    let discovered_vsix = find_vsix_in_dir(&vscode_dir)
        .or_else(|| find_vsix_in_dir(&fallback_editors_vscode_build))
        .or_else(|| find_vsix_in_dir(&fallback_editors_vscode));
    if let Some((_, ref vsix_path)) = discovered_vsix {
        println!("cargo:rerun-if-changed={}", vsix_path.display());
    }

    let mut generated = String::new();
    generated.push_str("// @generated by crates/solix-toolchain/build.rs\n\n");

    generated.push_str(
        "/// Compile-time embedded Solix VS Code extension archive as `(filename, bytes)`.\n",
    );
    if let Some((vsix_name, vsix_path)) = discovered_vsix {
        let escaped_name = escape_rust_string(&vsix_name);
        let escaped_vsix = escape_rust_string(&vsix_path.to_string_lossy());
        let _ = writeln!(
            generated,
            "pub const EMBEDDED_VSCODE_VSIX: Option<(&str, &[u8])> = Some((\"{escaped_name}\", include_bytes!(\"{escaped_vsix}\")));"
        );
    } else {
        generated.push_str("pub const EMBEDDED_VSCODE_VSIX: Option<(&str, &[u8])> = None;\n");
    }

    let escaped_wiki_pack = escape_rust_string(&wiki_pack_path.to_string_lossy());
    generated
        .push_str("\n/// Compile-time packed binary blob of offline documentation portal files.\n");
    let _ = writeln!(
        generated,
        "pub const EMBEDDED_WIKI_DOCS_PACK: &[u8] = include_bytes!(\"{escaped_wiki_pack}\");"
    );

    let generated_file_path = out_dir.join("embedded_assets.rs");
    let needs_write = fs::read_to_string(&generated_file_path).ok().as_deref() != Some(&generated);
    if needs_write {
        let _ = fs::write(&generated_file_path, generated);
    }
}

fn emit_ffi_git_tag() {
    println!("cargo:rerun-if-env-changed=SOLIX_RELEASE_CHANNEL");
    println!("cargo:rerun-if-env-changed=SOLIX_FFI_GIT_TAG");
    let explicit_tag = env::var("SOLIX_FFI_GIT_TAG")
        .ok()
        .filter(|val| !val.trim().is_empty());
    let release_channel = env::var("SOLIX_RELEASE_CHANNEL").unwrap_or_default();
    let resolved_tag = if let Some(custom_tag) = explicit_tag {
        custom_tag
    } else if release_channel.eq_ignore_ascii_case("release") {
        let pkg_version = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.1.0".to_string());
        format!("v{pkg_version}")
    } else {
        "dev".to_string()
    };
    println!("cargo:rustc-env=SOLIX_FFI_GIT_TAG={resolved_tag}");
}

fn main() {
    println!("cargo:rerun-if-changed=assets");
    println!("cargo:rerun-if-changed=assets/vscode");
    println!("cargo:rerun-if-changed=assets/vscode/solix-language.vsix");
    println!("cargo:rerun-if-changed=assets/docs");
    emit_ffi_git_tag();

    let out_dir = match env::var("OUT_DIR") {
        Ok(dir) => PathBuf::from(dir),
        Err(_) => return,
    };

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".into()));
    generate_embedded_assets(&manifest_dir, &out_dir);

    // OUT_DIR is target/<profile>/build/.../out
    // Locating the 'build' directory ancestor and taking its parent yields target/<profile>
    let target_dir = match out_dir
        .ancestors()
        .find(|ancestor| ancestor.file_name().is_some_and(|name| name == "build"))
        .and_then(|build_ancestor| build_ancestor.parent())
    {
        Some(dir) => dir,
        None => return,
    };

    let source_assets = manifest_dir.join("assets");
    if source_assets.exists() {
        let target_assets = target_dir.join("assets");
        let _ = copy_dir_all(&source_assets, &target_assets);
    }
}
