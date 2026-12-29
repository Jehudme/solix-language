//! Headless C-ABI IntelliSense bridge wrapping `solix-lsp` for embedded editors.

use crate::{STATUS_ERR_INVALID_ARG, STATUS_ERR_PANIC, STATUS_OK, SolixCompiler, c_str_to_str};
use solix_common::bytecode::BinaryProgram;
use solix_lsp::WorkspaceManager;
use std::collections::HashSet;
use std::ffi::c_char;
use std::fmt::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::str::FromStr;

fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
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
    let uri_str = if file.starts_with('/') {
        format!("file://{file}")
    } else {
        format!("file:///solix-embed/{file}")
    };
    tower_lsp::lsp_types::Url::from_str(&uri_str).ok()
}

fn line_prefix_at(source: &str, line: u32, col: u32) -> String {
    let mut cur_line = 0u32;
    for text in source.split('\n') {
        if cur_line == line {
            let trimmed = text.trim_end_matches('\r');
            let take = col as usize;
            return trimmed.chars().take(take).collect();
        }
        cur_line += 1;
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
        .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == ':')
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
                    items.push((short.to_string(), "cls", cls.symbol.clone(), short.to_string()));
                }
            }
        }
    }
}

/// Runs headless `solix-lsp` diagnostics on `source_code`.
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
        let Some(uri) = make_uri(name_str) else {
            return STATUS_ERR_INVALID_ARG;
        };
        let dep_names: HashSet<String> = if !compiler.is_null() {
            // SAFETY: `compiler` was checked non-null.
            let comp_ref = unsafe { &*compiler };
            let mut names = HashSet::new();
            for prog in &comp_ref.dependencies {
                if !prog.package_name.is_empty() {
                    let pkg = prog.package_name.as_str();
                    names.insert(pkg.to_string());
                    for seg in pkg.split("::") {
                        names.insert(seg.to_string());
                    }
                }
                for cls in &prog.classes {
                    names.insert(cls.symbol.clone());
                    if let Some(short) = cls.symbol.rsplit("::").next() {
                        names.insert(short.to_string());
                    }
                }
                for func in &prog.functions {
                    let base = func.symbol.split('(').next().unwrap_or(&func.symbol);
                    names.insert(base.to_string());
                    if let Some(idx) = base.rfind("::") {
                        let owner = &base[..idx];
                        names.insert(owner.to_string());
                        if let Some(short) = owner.rsplit("::").next() {
                            names.insert(short.to_string());
                        }
                    }
                }
            }
            names
        } else {
            HashSet::new()
        };
        let workspace = WorkspaceManager::new(None, None);
        let snapshot = workspace.did_open(uri, 1, code_str.to_string());

        let mut json = String::from("[");
        let mut first = true;
        for diag in snapshot.diagnostics {
            // Filter out false unresolved-symbol/module errors for symbols provided by registered header dependencies.
            let lower_msg = diag.message.to_ascii_lowercase();
            let is_unresolved = lower_msg.contains("not found")
                || lower_msg.contains("unresolved")
                || lower_msg.contains("unknown")
                || lower_msg.contains("cannot resolve")
                || lower_msg.contains("undefined");
            if is_unresolved
                && dep_names
                    .iter()
                    .any(|name| !name.is_empty() && diag.message.contains(name.as_str()))
            {
                continue;
            }
            if !first {
                json.push(',');
            }
            first = false;
            let sev = match diag.severity {
                Some(tower_lsp::lsp_types::DiagnosticSeverity::ERROR) => 1,
                Some(tower_lsp::lsp_types::DiagnosticSeverity::WARNING) => 2,
                _ => 3,
            };
            let _ = write!(
                json,
                "{{\"startLine\":{},\"startCol\":{},\"endLine\":{},\"endCol\":{},\"severity\":{},\"message\":\"{}\"}}",
                diag.range.start.line,
                diag.range.start.character,
                diag.range.end.line,
                diag.range.end.character,
                sev,
                json_escape(&diag.message)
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
        .map(|h| match h.contents {
            tower_lsp::lsp_types::HoverContents::Markup(m) => m.value,
            tower_lsp::lsp_types::HoverContents::Scalar(s) => match s {
                tower_lsp::lsp_types::MarkedString::String(t) => t,
                tower_lsp::lsp_types::MarkedString::LanguageString(ls) => ls.value,
            },
            tower_lsp::lsp_types::HoverContents::Array(arr) => arr
                .into_iter()
                .map(|s| match s {
                    tower_lsp::lsp_types::MarkedString::String(t) => t,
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
