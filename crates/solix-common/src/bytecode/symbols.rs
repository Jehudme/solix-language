//! Canonical Solix bytecode symbol naming, `@`-prefixed synthetic names, and
//! content-addressed `<pkg>#<sha256_16>::...` external symbol mangling helpers.

#![forbid(unsafe_code)]

use std::borrow::Cow;

/// Canonical leaf symbol name for synthesized module static initializers.
pub const INIT_SYMBOL: &str = "@init";

/// Canonical leaf symbol name for class constructors.
pub const CTOR_SYMBOL: &str = "@ctor";

/// Canonical leaf symbol name for class destructors.
pub const DTOR_SYMBOL: &str = "@dtor";

/// Canonical leaf prefix for class operator overloads (`@op_<token>`).
pub const OP_PREFIX: &str = "@op_";

/// Canonical leaf prefix for synthesized closure lambdas (`@lambda_<id>`).
pub const LAMBDA_PREFIX: &str = "@lambda_";

/// Truncated hexadecimal SHA-256 prefix length used in content-addressed external symbols.
pub const EXTERNAL_HASH_PREFIX_LEN: usize = 16;

/// Returns the first 16 lowercase hex characters of a full SHA-256 digest (or the whole string if shorter).
#[must_use]
pub fn sha256_prefix_16(digest: &str) -> &str {
    let prefix_len = digest.len().min(EXTERNAL_HASH_PREFIX_LEN);
    &digest[..prefix_len]
}

/// Formats the canonical member name for a class operator overload token (e.g. `+` -> `@op_+`).
#[must_use]
pub fn op_member_name(operator_token: &str) -> String {
    format!("{OP_PREFIX}{operator_token}")
}

/// Formats the canonical leaf name for a synthesized closure function (e.g. `1` -> `@lambda_1`).
#[must_use]
pub fn lambda_member_name(lambda_id: usize) -> String {
    format!("{LAMBDA_PREFIX}{lambda_id}")
}

/// Extracts `(package_name, sha256_16, remainder)` from a content-addressed symbol such as
/// `"raylib#7d02e19a01bc44e2::BeginDrawing/0"`.
#[must_use]
pub fn parse_hashed_symbol_prefix(symbol: &str) -> Option<(&str, &str, &str)> {
    let (head, remainder) = symbol.split_once("::")?;
    let (package_name, hash_prefix) = head.split_once('#')?;
    if package_name.is_empty()
        || hash_prefix.len() != EXTERNAL_HASH_PREFIX_LEN
        || !hash_prefix.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return None;
    }
    Some((package_name, hash_prefix, remainder))
}

/// Replaces any `<pkg>#<sha256_16>::` segments inside a symbol or signature with `<pkg>::`.
#[must_use]
pub fn strip_hashed_symbol_prefixes(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut cursor = 0usize;

    while let Some(hash_rel_pos) = input[cursor..].find('#') {
        let hash_pos = cursor + hash_rel_pos;
        let after_hash = hash_pos + 1;
        let Some(end_hash) = after_hash.checked_add(EXTERNAL_HASH_PREFIX_LEN) else {
            break;
        };
        if input
            .as_bytes()
            .get(after_hash..end_hash)
            .is_some_and(|hex| hex.iter().all(|byte| byte.is_ascii_hexdigit()))
            && input.as_bytes().get(end_hash..end_hash + 2) == Some(b"::")
        {
            output.push_str(&input[cursor..hash_pos]);
            cursor = end_hash;
        } else {
            output.push_str(&input[cursor..=hash_pos]);
            cursor = after_hash;
        }
    }

    output.push_str(&input[cursor..]);
    output
}

/// Returns `true` when `symbol` denotes a module static initializer (`@init` or `<pkg>::@init`).
#[must_use]
pub fn is_init_symbol(symbol: &str) -> bool {
    let normalized = symbol.replace('.', "::");
    let leaf = normalized.rsplit("::").next().unwrap_or(&normalized);
    leaf == INIT_SYMBOL
}

/// Returns `true` when `clean_symbol` (with or without parameter list or `/arity`) denotes a class constructor.
#[must_use]
pub fn is_ctor_symbol(symbol: &str) -> bool {
    let clean = strip_signature_and_arity(symbol);
    let normalized = clean.replace('.', "::");
    let leaf = normalized.rsplit("::").next().unwrap_or(&normalized);
    leaf == CTOR_SYMBOL
}

/// Returns `true` when `symbol` (with or without parameter list or `/arity`) denotes a class destructor.
#[must_use]
pub fn is_dtor_symbol(symbol: &str) -> bool {
    let clean = strip_signature_and_arity(symbol);
    let normalized = clean.replace('.', "::");
    let leaf = normalized.rsplit("::").next().unwrap_or(&normalized);
    leaf == DTOR_SYMBOL
}

fn strip_signature_and_arity(symbol: &str) -> &str {
    let without_sig = symbol.split('(').next().unwrap_or(symbol);
    if let Some((base_part, arity_part)) = without_sig.rsplit_once('/')
        && arity_part.parse::<usize>().is_ok()
    {
        return base_part;
    }
    without_sig
}

/// Returns `true` when `symbol` denotes a compiler-synthesized module-internal function
/// (`@init` or `@lambda_<id>`, including package-qualified forms).
#[must_use]
pub fn is_module_synthetic_symbol(symbol: &str) -> bool {
    let normalized = symbol.replace('.', "::");
    let leaf = normalized.rsplit("::").next().unwrap_or(&normalized);
    leaf == INIT_SYMBOL || leaf.starts_with(LAMBDA_PREFIX) || symbol.starts_with("__static_init")
}

/// Qualifies `symbol` with `package_prefix` (`"<pkg>::<symbol>"`) if `package_prefix` is non-empty
/// and `symbol` is not already prefixed by that package or a content-addressed `#<hash16>` prefix.
#[must_use]
pub fn qualify_with_package(package_prefix: &str, symbol: &str) -> String {
    let normalized_package = package_prefix.trim().replace('.', "::");
    if normalized_package.is_empty() {
        return symbol.to_string();
    }
    if parse_hashed_symbol_prefix(symbol).is_some()
        || symbol == normalized_package
        || symbol.starts_with(&format!("{normalized_package}::"))
        || symbol.starts_with("solix::core::")
    {
        return symbol.to_string();
    }
    let dot_prefix = format!("{}.", normalized_package.replace("::", "."));
    if let Some(rest) = symbol.strip_prefix(&dot_prefix) {
        return format!("{normalized_package}::{rest}");
    }
    format!("{normalized_package}::{symbol}")
}

/// Mangles a target package symbol as `<package_name>#<sha256_16>::<rest>`, replacing an existing
/// leading `<package_name>::` or `<package_name>.` prefix cleanly without duplicating it.
#[must_use]
pub fn mangle_external_symbol(package_name: &str, sha256_16: &str, symbol: &str) -> String {
    if package_name.is_empty() || sha256_16.is_empty() {
        return symbol.to_string();
    }
    let normalized_package = package_name.replace('.', "::");
    if let Some((existing_pkg, existing_hash, _)) = parse_hashed_symbol_prefix(symbol)
        && existing_pkg == normalized_package
        && existing_hash == sha256_16
    {
        return symbol.to_string();
    }

    let colon_prefix = format!("{normalized_package}::");
    let dot_package = normalized_package.replace("::", ".");
    let dot_prefix = format!("{dot_package}.");
    let normalized_dot_colon_prefix = format!("{dot_package}::");

    let remainder: Cow<'_, str> = if let Some(rest) = symbol.strip_prefix(&colon_prefix) {
        Cow::Borrowed(rest)
    } else if let Some(rest) = symbol.strip_prefix(&dot_prefix) {
        Cow::Owned(normalize_dot_path_before_parens(rest))
    } else if let Some(rest) = symbol.strip_prefix(&normalized_dot_colon_prefix) {
        Cow::Borrowed(rest)
    } else if symbol.contains("::") {
        Cow::Borrowed(symbol)
    } else {
        Cow::Owned(normalize_dot_path_before_parens(symbol))
    };

    format!("{normalized_package}#{sha256_16}::{remainder}")
}

/// Converts any leading dotted package/class path segment outside type signatures to `::`.
fn normalize_dot_path_before_parens(input: &str) -> String {
    let split_pos = input.find(['(', '<']).unwrap_or(input.len());
    let (prefix, suffix) = input.split_at(split_pos);
    format!("{}{}", prefix.replace('.', "::"), suffix)
}

/// Splits a comma-separated signature parameter list while respecting nested `<...>` and `(...)`.
#[must_use]
pub fn split_signature_parameters(inner: &str) -> Vec<&str> {
    let trimmed = inner.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let mut parameters = Vec::new();
    let mut start_idx = 0usize;
    let mut angle_depth = 0usize;
    let mut paren_depth = 0usize;

    for (byte_idx, character) in trimmed.char_indices() {
        match character {
            '<' => angle_depth += 1,
            '>' => angle_depth = angle_depth.saturating_sub(1),
            '(' => paren_depth += 1,
            ')' => paren_depth = paren_depth.saturating_sub(1),
            ',' if angle_depth == 0 && paren_depth == 0 => {
                parameters.push(trimmed[start_idx..byte_idx].trim());
                start_idx = byte_idx + 1;
            }
            _ => {}
        }
    }
    parameters.push(trimmed[start_idx..].trim());
    parameters
}

/// Infers a shared standalone root package from top-level `package ...;` headers
/// when compiling or launching raw source files without `--name` or a parent `manifest.yaml`.
pub fn infer_root_package_from_sources<'src>(
    source_texts: impl IntoIterator<Item = &'src str>,
    fallback_stem: &str,
) -> String {
    let mut shared_prefix: Option<Vec<&'src str>> = None;
    for text in source_texts {
        if let Some(declared_segments) = extract_header_package_segments(text) {
            match &mut shared_prefix {
                None => shared_prefix = Some(declared_segments),
                Some(current_prefix) => {
                    let common_len = current_prefix
                        .iter()
                        .zip(declared_segments.iter())
                        .take_while(|(left_seg, right_seg)| left_seg == right_seg)
                        .count();
                    current_prefix.truncate(common_len);
                }
            }
        }
    }
    match shared_prefix {
        Some(prefix) if !prefix.is_empty() => prefix.join("."),
        _ => fallback_stem.to_string(),
    }
}

fn extract_header_package_segments(source_code: &str) -> Option<Vec<&str>> {
    let mut in_block_comment = false;
    for raw_line in source_code.lines() {
        let mut line = raw_line.trim();
        if in_block_comment {
            if let Some(end_idx) = line.find("*/") {
                in_block_comment = false;
                line = line[end_idx + 2..].trim();
            } else {
                continue;
            }
        }
        while line.starts_with("/*") {
            if let Some(end_idx) = line[2..].find("*/") {
                line = line[end_idx + 4..].trim();
            } else {
                in_block_comment = true;
                line = "";
                break;
            }
        }
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if let Some(rest) = line.strip_prefix("package")
            && rest.starts_with(char::is_whitespace)
            && let Some(semi_idx) = rest.find(';')
        {
            let package_text = rest[..semi_idx].trim();
            let normalized_pkg = package_text.replace("::", ".");
            let segments: Vec<&str> = package_text
                .split(if package_text.contains("::") {
                    "::"
                } else {
                    "."
                })
                .map(str::trim)
                .collect();
            let _ = normalized_pkg;
            if !segments.is_empty()
                && segments.iter().all(|segment| {
                    !segment.is_empty()
                        && segment
                            .chars()
                            .all(|character| character.is_ascii_alphanumeric() || character == '_')
                })
            {
                return Some(segments);
            }
        }
        return None;
    }
    None
}
