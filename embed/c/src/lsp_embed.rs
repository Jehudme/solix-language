//! Headless C-ABI IntelliSense bridge wrapping `solix-lsp` for embedded editors.

use crate::{STATUS_ERR_INVALID_ARG, STATUS_ERR_PANIC, STATUS_OK, SolixCompiler, c_str_to_str};
use solix_common::bytecode::BinaryProgram;
use solix_lsp::WorkspaceManager;
use std::collections::HashSet;
use std::ffi::c_char;
use std::fmt::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};

fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ctrl if (ctrl as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", ctrl as u32);
            }
            other => out.push(other),
        }
    }
    out
}

fn write_json_out(json: String, out_json: *mut *mut u8, out_len: *mut usize) {
    let mut boxed = json.into_bytes().into_boxed_slice();
    let len = boxed.len();
    let raw = boxed.as_mut_ptr();
    std::mem::forget(boxed);
    // SAFETY: Caller guarantees `out_json` and `out_len` are valid non-null pointers.
    unsafe {
        *out_json = raw;
        *out_len = len;
    }
}

fn make_uri(source_name: &str) -> Option<tower_lsp::lsp_types::Url> {
    let safe = source_name.trim().replace('\\', "/");
    let file = if safe.is_empty() { "main.slx" } else { &safe };
    if file.starts_with('/') {
        tower_lsp::lsp_types::Url::from_file_path(file).ok()
    } else {
        let mut encoded = String::with_capacity(file.len());
        for byte in file.bytes() {
            match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                    encoded.push(byte as char);
                }
                _ => {
                    encoded.push_str(&format!("%{byte:02X}"));
                }
            }
        }
        tower_lsp::lsp_types::Url::parse(&format!("file:///solix-embed/{encoded}")).ok()
    }
}

fn line_prefix_at(source: &str, line: u32, col: u32) -> String {
    let target_utf16 = col as usize;
    for (cur_line, text) in source.split('\n').enumerate() {
        if cur_line == line as usize {
            let trimmed = text.trim_end_matches('\r');
            let mut prefix = String::new();
            let mut utf16_units = 0usize;
            for ch in trimmed.chars() {
                let width = ch.len_utf16();
                if utf16_units + width > target_utf16 {
                    break;
                }
                prefix.push(ch);
                utf16_units += width;
            }
            return prefix;
        }
    }
    String::new()
}

fn collect_dep_completions(
    deps: &[BinaryProgram],
    line_prefix: &str,
    seen: &mut HashSet<String>,
    items: &mut Vec<(String, &'static str, String, String)>,
) {
    // Detect `Receiver::partial` pattern for addon/disc static completions.
    let tail: String = line_prefix
        .chars()
        .rev()
        .take_while(|ch| ch.is_alphanumeric() || *ch == '_' || *ch == ':')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();

    if let Some((receiver, partial)) = tail.rsplit_once("::") {
        let lower_part = partial.to_ascii_lowercase();
        for prog in deps {
            for func in &prog.functions {
                let base = func.symbol.split('(').next().unwrap_or(&func.symbol);
                let Some(idx) = base.rfind("::") else {
                    continue;
                };
                let owner = &base[..idx];
                let member = &base[idx + 2..];
                let short_owner = owner.rsplit("::").next().unwrap_or(owner);
                if (owner == receiver || short_owner == receiver)
                    && !member.starts_with('@')
                    && !member.starts_with("__")
                    && member.to_ascii_lowercase().starts_with(&lower_part)
                    && seen.insert(member.to_string())
                {
                    let detail = func.symbol.clone();
                    items.push((member.to_string(), "fn", detail, member.to_string()));
                }
            }
        }
    } else {
        let lower = tail.to_ascii_lowercase();
        for prog in deps {
            for cls in &prog.classes {
                let short = cls.symbol.rsplit("::").next().unwrap_or(&cls.symbol);
                if !short.starts_with('@')
                    && (lower.is_empty() || short.to_ascii_lowercase().starts_with(&lower))
                    && seen.insert(short.to_string())
                {
                    items.push((
                        short.to_string(),
                        "cls",
                        cls.symbol.clone(),
                        short.to_string(),
                    ));
                }
            }
        }
    }
}

/// Runs headless compiler-accurate diagnostics on `source_code` using `compiler`'s
/// registered header-only addon & disc dependencies.
///
/// # Safety
/// All non-null pointers must be valid for the duration of the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_lsp_diagnostics(
    compiler: *const SolixCompiler,
    source_name: *const c_char,
    source_code: *const c_char,
    out_json: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if out_json.is_null() || out_len.is_null() {
            return STATUS_ERR_INVALID_ARG;
        }
        // SAFETY: Checked non-null above.
        unsafe {
            *out_json = std::ptr::null_mut();
            *out_len = 0;
        }
        let Some(name_str) = c_str_to_str(source_name) else {
            return STATUS_ERR_INVALID_ARG;
        };
        let Some(code_str) = c_str_to_str(source_code) else {
            return STATUS_ERR_INVALID_ARG;
        };

        let mut comp_options = solix_compilation::CompilationOptions::new()
            .with_profile(solix_compilation::BuildProfile::Debug)
            .with_target_kind(solix_common::TargetKind::Library)
            .with_strip_dead_code(false)
            .with_source(name_str, code_str);
        if !compiler.is_null() {
            // SAFETY: `compiler` was checked non-null.
            let comp_ref = unsafe { &*compiler };
            comp_options.dependency_binaries = comp_ref.dependencies.clone();
        }
        let mut context =
            solix_compilation::CompilationContext::CompilationContext::new(comp_options);
        let mut pipeline = solix_compilation::CompilationPipeline::standard();
        let diags = match pipeline.execute(&mut context) {
            Ok(()) => Vec::new(),
            Err(errs) => errs,
        };

        let mut json = String::from("[");
        let mut first = true;
        for diag in diags {
            let lsp_diag = solix_lsp::diagnostics::compilation_diagnostic_to_lsp(code_str, &diag);
            if !first {
                json.push(',');
            }
            first = false;
            let sev = match lsp_diag.severity {
                Some(tower_lsp::lsp_types::DiagnosticSeverity::ERROR) => 1,
                Some(tower_lsp::lsp_types::DiagnosticSeverity::WARNING) => 2,
                _ => 3,
            };
            let _ = write!(
                json,
                "{{\"startLine\":{},\"startCol\":{},\"endLine\":{},\"endCol\":{},\"severity\":{},\"message\":\"{}\"}}",
                lsp_diag.range.start.line,
                lsp_diag.range.start.character,
                lsp_diag.range.end.line,
                lsp_diag.range.end.character,
                sev,
                json_escape(&lsp_diag.message)
            );
        }
        json.push(']');
        write_json_out(json, out_json, out_len);
        STATUS_OK
    }))
    .unwrap_or(STATUS_ERR_PANIC)
}

/// Returns context-aware completions as a JSON array at `(line, col)` (0-based).
///
/// # Safety
/// All non-null pointers must be valid for the duration of the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_lsp_complete(
    compiler: *const SolixCompiler,
    source_name: *const c_char,
    source_code: *const c_char,
    line: u32,
    col: u32,
    out_json: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if out_json.is_null() || out_len.is_null() {
            return STATUS_ERR_INVALID_ARG;
        }
        // SAFETY: Checked non-null above.
        unsafe {
            *out_json = std::ptr::null_mut();
            *out_len = 0;
        }
        let Some(name_str) = c_str_to_str(source_name) else {
            return STATUS_ERR_INVALID_ARG;
        };
        let Some(code_str) = c_str_to_str(source_code) else {
            return STATUS_ERR_INVALID_ARG;
        };
        let Some(uri) = make_uri(name_str) else {
            return STATUS_ERR_INVALID_ARG;
        };

        let workspace = WorkspaceManager::new(None, None);
        let snapshot = workspace.did_open(uri.clone(), 1, code_str.to_string());
        let params = tower_lsp::lsp_types::CompletionParams {
            text_document_position: tower_lsp::lsp_types::TextDocumentPositionParams {
                text_document: tower_lsp::lsp_types::TextDocumentIdentifier { uri },
                position: tower_lsp::lsp_types::Position {
                    line,
                    character: col,
                },
            },
            work_done_progress_params: tower_lsp::lsp_types::WorkDoneProgressParams::default(),
            partial_result_params: tower_lsp::lsp_types::PartialResultParams::default(),
            context: None,
        };

        let mut seen = HashSet::new();
        let mut entries: Vec<(String, &'static str, String, String)> = Vec::new();

        // Add header-only addon & disc dependency completions first so `McCommand::`, `Console::`, `Fs::` show at top!
        if !compiler.is_null() {
            // SAFETY: `compiler` was checked non-null.
            let comp_ref = unsafe { &*compiler };
            let prefix = line_prefix_at(code_str, line, col);
            collect_dep_completions(&comp_ref.dependencies, &prefix, &mut seen, &mut entries);
        }

        let list = solix_lsp::completion::completions(&workspace, &snapshot, &params);
        for item in list.items {
            if seen.insert(item.label.clone()) {
                let kind = match item.kind {
                    Some(tower_lsp::lsp_types::CompletionItemKind::METHOD)
                    | Some(tower_lsp::lsp_types::CompletionItemKind::FUNCTION) => "fn",
                    Some(tower_lsp::lsp_types::CompletionItemKind::CLASS)
                    | Some(tower_lsp::lsp_types::CompletionItemKind::STRUCT)
                    | Some(tower_lsp::lsp_types::CompletionItemKind::INTERFACE) => "cls",
                    Some(tower_lsp::lsp_types::CompletionItemKind::KEYWORD) => "kw",
                    Some(tower_lsp::lsp_types::CompletionItemKind::VARIABLE)
                    | Some(tower_lsp::lsp_types::CompletionItemKind::FIELD) => "var",
                    _ => "sym",
                };
                let detail = item.detail.unwrap_or_default();
                let insert_text = item.insert_text.unwrap_or_else(|| item.label.clone());
                entries.push((item.label, kind, detail, insert_text));
            }
        }

        let mut json = String::from("[");
        for (idx, (label, kind, detail, insert_text)) in entries.into_iter().take(48).enumerate() {
            if idx > 0 {
                json.push(',');
            }
            let _ = write!(
                json,
                "{{\"label\":\"{}\",\"kind\":\"{}\",\"detail\":\"{}\",\"insertText\":\"{}\"}}",
                json_escape(&label),
                kind,
                json_escape(&detail),
                json_escape(&insert_text)
            );
        }
        json.push(']');
        write_json_out(json, out_json, out_len);
        STATUS_OK
    }))
    .unwrap_or(STATUS_ERR_PANIC)
}

/// Returns hover signature/documentation text as JSON `{"text":"..."}` at `(line, col)`.
///
/// # Safety
/// All non-null pointers must be valid for the duration of the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_lsp_hover(
    _compiler: *const SolixCompiler,
    source_name: *const c_char,
    source_code: *const c_char,
    line: u32,
    col: u32,
    out_json: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if out_json.is_null() || out_len.is_null() {
            return STATUS_ERR_INVALID_ARG;
        }
        // SAFETY: Checked non-null above.
        unsafe {
            *out_json = std::ptr::null_mut();
            *out_len = 0;
        }
        let Some(name_str) = c_str_to_str(source_name) else {
            return STATUS_ERR_INVALID_ARG;
        };
        let Some(code_str) = c_str_to_str(source_code) else {
            return STATUS_ERR_INVALID_ARG;
        };
        let Some(uri) = make_uri(name_str) else {
            return STATUS_ERR_INVALID_ARG;
        };
        let workspace = WorkspaceManager::new(None, None);
        let snapshot = workspace.did_open(uri, 1, code_str.to_string());
        let text = solix_lsp::hover::hover(
            &snapshot,
            tower_lsp::lsp_types::Position {
                line,
                character: col,
            },
        )
        .map(|hover| match hover.contents {
            tower_lsp::lsp_types::HoverContents::Markup(markup) => markup.value,
            tower_lsp::lsp_types::HoverContents::Scalar(scalar) => match scalar {
                tower_lsp::lsp_types::MarkedString::String(text) => text,
                tower_lsp::lsp_types::MarkedString::LanguageString(ls) => ls.value,
            },
            tower_lsp::lsp_types::HoverContents::Array(arr) => arr
                .into_iter()
                .map(|entry| match entry {
                    tower_lsp::lsp_types::MarkedString::String(text) => text,
                    tower_lsp::lsp_types::MarkedString::LanguageString(ls) => ls.value,
                })
                .collect::<Vec<_>>()
                .join("\n"),
        })
        .unwrap_or_default();

        let json = format!("{{\"text\":\"{}\"}}", json_escape(&text));
        write_json_out(json, out_json, out_len);
        STATUS_OK
    }))
    .unwrap_or(STATUS_ERR_PANIC)
}
