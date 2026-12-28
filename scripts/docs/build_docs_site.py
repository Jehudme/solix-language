#!/usr/bin/env python3
"""Static Offline Documentation Portal Builder for `solix wiki`.

Converts user-facing Markdown files under `docs/` (excluding `docs/guidelines/`)
into a self-contained static HTML documentation site staged into
`crates/solix-toolchain/assets/docs/` with relative navigation, syntax
styling, and an offline `search_index.js` script compatible with `file://`.
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass
import html
import json
import os
from pathlib import Path
import re
import shutil
import sys
import tomllib
from urllib.parse import quote


USER_DOC_DIRS = ("guide", "architecture", "spec")
SECTION_TITLES = {
    "home": "Overview",
    "guide": "User Guides",
    "architecture": "Architectures",
    "spec": "Specifications",
    "api": "Library API Docs",
}
SECTION_ORDER = ["home", "guide", "architecture", "spec", "api"]
ALERT_LABELS = {
    "NOTE": ("note", "Note"),
    "TIP": ("tip", "Tip"),
    "IMPORTANT": ("important", "Important"),
    "WARNING": ("warning", "Warning"),
    "CAUTION": ("caution", "Caution"),
}

HEADING_RE = re.compile(r"^(#{1,6})\s+(.*?)\s*#*\s*$")
FENCE_RE = re.compile(r"^\s*(```|~~~)\s*([A-Za-z0-9_+-]*)\s*$")
ORDERED_ITEM_RE = re.compile(r"^\s*\d+\.\s+(.*)$")
UNORDERED_ITEM_RE = re.compile(r"^\s*[-*+]\s+(.*)$")
HR_RE = re.compile(r"^\s*(?:-{3,}|\*{3,}|_{3,})\s*$")
ALERT_HEADER_RE = re.compile(r"^\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\]\s*(.*)$")


@dataclass(frozen=True)
class DocPage:
    """Represents a source Markdown page and its rendered target location."""

    source_path: Path
    repo_rel_path: str
    out_rel_path: str
    section: str
    title: str
    headings: list[str]
    plain_excerpt: str
    markdown_text: str


def find_repo_root(start: Path) -> Path:
    """Locates the Solix repository root containing Cargo.toml and docs/."""
    candidate = start.resolve()
    for parent in (candidate, *candidate.parents):
        if (parent / "Cargo.toml").is_file() and (parent / "docs").is_dir():
            return parent
    raise FileNotFoundError("Could not locate Solix repository root containing Cargo.toml and docs/")


def read_workspace_version(repo_root: Path) -> str:
    """Reads `[workspace.package].version` from root Cargo.toml."""
    cargo_toml_path = repo_root / "Cargo.toml"
    data = tomllib.loads(cargo_toml_path.read_text(encoding="utf-8"))
    version = data.get("workspace", {}).get("package", {}).get("version")
    if isinstance(version, str) and version.strip():
        return version.strip()
    return "0.0.0"


def slugify_heading(text: str) -> str:
    """Creates GitHub-compatible anchor slugs for Markdown headings."""
    cleaned = re.sub(r"`([^`]*)`", r"\1", text).strip().lower()
    cleaned = re.sub(r"[^\w\s-]", "", cleaned)
    cleaned = re.sub(r"\s+", "-", cleaned)
    cleaned = re.sub(r"-{2,}", "-", cleaned)
    return cleaned.strip("-") or "section"


def markdown_rel_to_html_rel(docs_rel_path: Path) -> str:
    """Maps a path relative to `docs/` to its static HTML path (`README.md` -> `index.html`)."""
    posix_parts = list(docs_rel_path.parts)
    if not posix_parts:
        return "index.html"
    filename = posix_parts[-1]
    if filename.lower() == "readme.md":
        posix_parts[-1] = "index.html"
    elif filename.lower().endswith(".md"):
        posix_parts[-1] = filename[:-3] + ".html"
    return "/".join(posix_parts)


def collect_user_doc_sources(docs_root: Path) -> list[tuple[Path, str]]:
    """Collects user-facing Markdown files from `docs/`, excluding `docs/guidelines/`."""
    discovered: list[tuple[Path, str]] = []
    root_readme = docs_root / "README.md"
    if root_readme.is_file():
        discovered.append((root_readme, "home"))

    for dirname in USER_DOC_DIRS:
        subdir = docs_root / dirname
        if not subdir.is_dir():
            continue
        for md_file in sorted(subdir.rglob("*.md")):
            parts = set(md_file.relative_to(docs_root).parts)
            if parts & {"internals", "guidelines"}:
                continue
            discovered.append((md_file, dirname))

    return discovered


def extract_title_and_headings(markdown_text: str, fallback_name: str) -> tuple[str, list[str]]:
    """Extracts the primary `#` title and all heading titles outside code fences."""
    title: str | None = None
    headings: list[str] = []
    in_fence = False
    for line in markdown_text.splitlines():
        if FENCE_RE.match(line):
            in_fence = not in_fence
            continue
        if in_fence:
            continue
        match = HEADING_RE.match(line)
        if match:
            heading_text = re.sub(r"`([^`]*)`", r"\1", match.group(2)).strip()
            heading_text = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", heading_text)
            if len(match.group(1)) == 1 and title is None:
                title = heading_text
            headings.append(heading_text)
    if not title:
        title = fallback_name.replace("_", " ").replace("-", " ").title()
    return title, headings


def extract_plain_excerpt(markdown_text: str) -> str:
    """Produces clean searchable text for client-side offline search."""
    without_fences = re.sub(r"```[\s\S]*?```", " ", markdown_text)
    without_links = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", without_fences)
    without_markup = re.sub(r"[#>*`|_~]", " ", without_links)
    collapsed = re.sub(r"\s+", " ", without_markup).strip()
    return collapsed[:1200]


def rewrite_link_target(
    raw_target: str,
    source_file: Path,
    docs_root: Path,
    repo_root: Path,
    user_page_map: dict[Path, str],
    current_out_rel: str,
    version: str,
) -> str:
    """Rewrites relative `.md` links to static `.html` paths or repository fallback URLs."""
    target = raw_target.strip()
    if not target or target.startswith(("#", "http://", "https://", "mailto:", "data:")):
        return target

    base_part, hash_sep, fragment = target.partition("#")
    anchor = f"#{fragment}" if hash_sep else ""
    if not base_part:
        return anchor

    resolved = (source_file.parent / base_part).resolve()
    if resolved in user_page_map:
        dest_rel = user_page_map[resolved]
        current_dir = os.path.dirname(current_out_rel)
        rel_href = os.path.relpath(dest_rel, start=current_dir or ".")
        return rel_href.replace(os.sep, "/") + anchor

    try:
        repo_rel = resolved.relative_to(repo_root).as_posix()
        return f"https://github.com/Jehudme/solix-language/blob/v{version}/{quote(repo_rel, safe='/')}{anchor}"
    except ValueError:
        try:
            docs_rel = resolved.relative_to(docs_root).as_posix()
            return f"https://github.com/Jehudme/solix-language/blob/v{version}/docs/{quote(docs_rel, safe='/')}{anchor}"
        except ValueError:
            return target


def render_inline_markdown(
    text: str,
    *,
    link_rewriter: callable[[str], str],
) -> str:
    """Renders inline Markdown formatting (`code`, links, bold, italic, strikethrough)."""
    code_tokens: list[str] = []

    def stash_code(match: re.Match[str]) -> str:
        index = len(code_tokens)
        code_tokens.append(f"<code>{html.escape(match.group(1))}</code>")
        return f"\x00CODE{index}\x00"

    masked = re.sub(r"`([^`\n]+)`", stash_code, text)

    link_tokens: list[str] = []

    def stash_image(match: re.Match[str]) -> str:
        index = len(link_tokens)
        alt_text = html.escape(match.group(1))
        src_url = html.escape(link_rewriter(match.group(2)), quote=True)
        link_tokens.append(f'<img src="{src_url}" alt="{alt_text}" loading="lazy">')
        return f"\x00LINK{index}\x00"

    def stash_link(match: re.Match[str]) -> str:
        index = len(link_tokens)
        label_html = render_inline_markdown(match.group(1), link_rewriter=link_rewriter)
        raw_href = link_rewriter(match.group(2))
        escaped_href = html.escape(raw_href, quote=True)
        external_attr = (
            ' target="_blank" rel="noopener noreferrer"'
            if raw_href.startswith(("http://", "https://"))
            else ""
        )
        link_tokens.append(f'<a href="{escaped_href}"{external_attr}>{label_html}</a>')
        return f"\x00LINK{index}\x00"

    masked = re.sub(r"!\[([^\]]*)\]\(([^)\s]+)\)", stash_image, masked)
    masked = re.sub(r"\[([^\]]+)\]\(([^)]+)\)", stash_link, masked)

    escaped = html.escape(masked)
    escaped = re.sub(r"\*\*([^*]+)\*\*", r"<strong>\1</strong>", escaped)
    escaped = re.sub(r"__([^_]+)__", r"<strong>\1</strong>", escaped)
    escaped = re.sub(r"(?<!\*)\*([^*]+)\*(?!\*)", r"<em>\1</em>", escaped)
    escaped = re.sub(r"~~([^~]+)~~", r"<del>\1</del>", escaped)

    for index, token_html in enumerate(link_tokens):
        escaped = escaped.replace(f"\x00LINK{index}\x00", token_html)
    for index, token_html in enumerate(code_tokens):
        escaped = escaped.replace(f"\x00CODE{index}\x00", token_html)

    return escaped


def split_table_row(row_line: str) -> list[str]:
    """Splits a Markdown pipe table row into trimmed cells."""
    stripped = row_line.strip()
    if stripped.startswith("|"):
        stripped = stripped[1:]
    if stripped.endswith("|"):
        stripped = stripped[:-1]
    return [cell.strip() for cell in re.split(r"(?<!\\)\|", stripped)]


def is_table_separator(row_line: str) -> bool:
    """Checks whether a line is a Markdown table alignment separator row."""
    if "|" not in row_line:
        return False
    cells = split_table_row(row_line)
    if not cells:
        return False
    return all(bool(re.match(r"^:?-{2,}:?$", cell.strip())) for cell in cells if cell.strip() != "")


def parse_table_alignments(sep_line: str) -> list[str]:
    """Extracts left/center/right CSS text-align values from a table separator row."""
    alignments: list[str] = []
    for cell in split_table_row(sep_line):
        trimmed = cell.strip()
        if trimmed.startswith(":") and trimmed.endswith(":"):
            alignments.append("center")
        elif trimmed.endswith(":"):
            alignments.append("right")
        else:
            alignments.append("left")
    return alignments


def render_markdown_to_html(
    markdown_text: str,
    *,
    link_rewriter: callable[[str], str],
) -> tuple[str, list[tuple[int, str, str]]]:
    """Converts Markdown to HTML and collects `(level, slug, text)` TOC entries."""
    lines = markdown_text.splitlines()
    blocks: list[str] = []
    toc_entries: list[tuple[int, str, str]] = []
    slug_counts: dict[str, int] = {}
    line_idx = 0
    total_lines = len(lines)

    def unique_slug(raw_heading: str) -> str:
        base_slug = slugify_heading(raw_heading)
        count = slug_counts.get(base_slug, 0)
        slug_counts[base_slug] = count + 1
        return base_slug if count == 0 else f"{base_slug}-{count}"

    while line_idx < total_lines:
        line = lines[line_idx]
        stripped = line.strip()

        if not stripped:
            line_idx += 1
            continue

        # HTML comment blocks
        if stripped.startswith("<!--"):
            while line_idx < total_lines and "-->" not in lines[line_idx]:
                line_idx += 1
            line_idx += 1
            continue

        # Fenced code blocks
        fence_match = FENCE_RE.match(line)
        if fence_match:
            fence_marker = fence_match.group(1)
            lang = fence_match.group(2).lower()
            code_lines: list[str] = []
            line_idx += 1
            while line_idx < total_lines and not lines[line_idx].strip().startswith(fence_marker):
                code_lines.append(lines[line_idx])
                line_idx += 1
            line_idx += 1
            raw_code = "\n".join(code_lines)
            lang_label = html.escape(lang or "text")
            if lang == "mermaid":
                blocks.append(render_mermaid_block(raw_code))
            else:
                highlighted = highlight_code(raw_code, lang)
                blocks.append(
                    f'<div class="code-card"><div class="code-header"><span>{lang_label}</span>'
                    f'<button type="button" class="copy-btn" onclick="copyCodeBlock(this)">Copy</button></div>'
                    f'<pre><code class="language-{lang_label}">{highlighted}</code></pre></div>'
                )
            continue

        # Headings
        heading_match = HEADING_RE.match(line)
        if heading_match:
            level = len(heading_match.group(1))
            raw_heading = heading_match.group(2).strip()
            heading_slug = unique_slug(raw_heading)
            plain_label = re.sub(r"`([^`]*)`", r"\1", raw_heading)
            plain_label = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", plain_label)
            if 2 <= level <= 3:
                toc_entries.append((level, heading_slug, plain_label))
            rendered_heading = render_inline_markdown(raw_heading, link_rewriter=link_rewriter)
            blocks.append(
                f'<h{level} id="{html.escape(heading_slug)}">'
                f'<a class="anchor-link" href="#{html.escape(heading_slug)}">#</a>{rendered_heading}'
                f"</h{level}>"
            )
            line_idx += 1
            continue

        # Horizontal rule
        if HR_RE.match(line):
            blocks.append("<hr>")
            line_idx += 1
            continue

        # Tables
        if (
            "|" in line
            and line_idx + 1 < total_lines
            and is_table_separator(lines[line_idx + 1])
        ):
            header_cells = split_table_row(line)
            alignments = parse_table_alignments(lines[line_idx + 1])
            line_idx += 2
            body_rows: list[list[str]] = []
            while line_idx < total_lines and "|" in lines[line_idx] and lines[line_idx].strip():
                body_rows.append(split_table_row(lines[line_idx]))
                line_idx += 1

            thead_html = "".join(
                f'<th style="text-align:{alignments[idx] if idx < len(alignments) else "left"}">'
                f"{render_inline_markdown(cell, link_rewriter=link_rewriter)}</th>"
                for idx, cell in enumerate(header_cells)
            )
            tbody_rows_html: list[str] = []
            for row in body_rows:
                row_html = "".join(
                    f'<td style="text-align:{alignments[idx] if idx < len(alignments) else "left"}">'
                    f"{render_inline_markdown(cell, link_rewriter=link_rewriter)}</td>"
                    for idx, cell in enumerate(row)
                )
                tbody_rows_html.append(f"<tr>{row_html}</tr>")
            blocks.append(
                f'<div class="table-wrap"><table><thead><tr>{thead_html}</tr></thead>'
                f'<tbody>{"".join(tbody_rows_html)}</tbody></table></div>'
            )
            continue

        # Blockquotes and GitHub Alerts
        if stripped.startswith(">"):
            quote_lines: list[str] = []
            while line_idx < total_lines and lines[line_idx].strip().startswith(">"):
                quote_content = re.sub(r"^\s*>\s?", "", lines[line_idx])
                quote_lines.append(quote_content)
                line_idx += 1

            first_quote_line = quote_lines[0].strip() if quote_lines else ""
            alert_match = ALERT_HEADER_RE.match(first_quote_line)
            if alert_match:
                alert_kind = alert_match.group(1)
                css_class, label = ALERT_LABELS[alert_kind]
                remainder = [alert_match.group(2), *quote_lines[1:]]
                inner_html, _ = render_markdown_to_html(
                    "\n".join(remainder).strip(),
                    link_rewriter=link_rewriter,
                )
                blocks.append(
                    f'<div class="callout callout-{css_class}">'
                    f'<div class="callout-title">{label}</div>{inner_html}</div>'
                )
            else:
                inner_html, _ = render_markdown_to_html(
                    "\n".join(quote_lines),
                    link_rewriter=link_rewriter,
                )
                blocks.append(f"<blockquote>{inner_html}</blockquote>")
            continue

        # Lists (unordered and ordered)
        if UNORDERED_ITEM_RE.match(line) or ORDERED_ITEM_RE.match(line):
            is_ordered = bool(ORDERED_ITEM_RE.match(line))
            list_tag = "ol" if is_ordered else "ul"
            item_pattern = ORDERED_ITEM_RE if is_ordered else UNORDERED_ITEM_RE
            items_html: list[str] = []
            while line_idx < total_lines:
                current_line = lines[line_idx]
                item_match = item_pattern.match(current_line)
                if not item_match:
                    break
                item_lines = [item_match.group(1)]
                line_idx += 1
                while line_idx < total_lines:
                    continuation = lines[line_idx]
                    if (
                        not continuation.strip()
                        or item_pattern.match(continuation)
                        or HEADING_RE.match(continuation)
                        or FENCE_RE.match(continuation)
                        or HR_RE.match(continuation)
                    ):
                        break
                    if continuation.startswith(("  ", "\t")):
                        item_lines.append(continuation.strip())
                        line_idx += 1
                    else:
                        break
                joined_item = " ".join(item_lines).strip()
                checkbox_prefix = ""
                if joined_item.startswith("[ ] "):
                    checkbox_prefix = '<span class="task-box" aria-hidden="true">&#9744;</span> '
                    joined_item = joined_item[4:]
                elif joined_item.startswith(("[x] ", "[X] ")):
                    checkbox_prefix = '<span class="task-box checked" aria-hidden="true">&#9745;</span> '
                    joined_item = joined_item[4:]
                rendered_item = render_inline_markdown(joined_item, link_rewriter=link_rewriter)
                items_html.append(f"<li>{checkbox_prefix}{rendered_item}</li>")
            blocks.append(f"<{list_tag}>{''.join(items_html)}</{list_tag}>")
            continue

        # Paragraph
        para_lines = [stripped]
        line_idx += 1
        while line_idx < total_lines:
            next_line = lines[line_idx]
            next_stripped = next_line.strip()
            if (
                not next_stripped
                or HEADING_RE.match(next_line)
                or FENCE_RE.match(next_line)
                or HR_RE.match(next_line)
                or next_stripped.startswith((">", "<!--"))
                or UNORDERED_ITEM_RE.match(next_line)
                or ORDERED_ITEM_RE.match(next_line)
                or ("|" in next_line and line_idx + 1 < total_lines and is_table_separator(lines[line_idx + 1]))
            ):
                break
            para_lines.append(next_stripped)
            line_idx += 1
        para_html = render_inline_markdown(" ".join(para_lines), link_rewriter=link_rewriter)
        blocks.append(f"<p>{para_html}</p>")

    return "\n".join(blocks), toc_entries


def asset_prefix_for(out_rel_path: str) -> str:
    """Computes relative prefix (e.g. `../../`) back to site root."""
    depth = out_rel_path.count("/")
    return "../" * depth


HIGHLIGHT_RULES: dict[str, list[tuple[str, re.Pattern[str]]]] = {
    "solix": [
        ("com", re.compile(r"//[^\n]*|/\*[\s\S]*?\*/")),
        ("str", re.compile(r'"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])*\'')),
        ("kw", re.compile(r"\b(?:package|import|public|private|protected|internal|static|const|class|interface|enum|extends|implements|virtual|override|abstract|weak|new|return|if|else|switch|case|default|for|while|do|break|continue|try|catch|finally|throw|assert|super|this|true|false|null|cast|sizeof|native|extern|inline)\b")),
        ("ty", re.compile(r"\b(?:void|bool|char|string|int8|int16|int32|int64|uint8|uint16|uint32|uint64|float32|float64)\b")),
        ("num", re.compile(r"\b0[xX][0-9a-fA-F_]+|\b\d[\d_]*(?:\.\d[\d_]*)?[fFlLuU]?\b")),
    ],
    "rust": [
        ("com", re.compile(r"//[^\n]*|/\*[\s\S]*?\*/")),
        ("str", re.compile(r'"(?:\\.|[^"\\])*"')),
        ("kw", re.compile(r"\b(?:pub|fn|let|mut|const|struct|enum|impl|trait|for|in|while|loop|if|else|match|return|use|mod|crate|as|where|unsafe|extern|ref|move|async|await|true|false|self|Self)\b")),
        ("ty", re.compile(r"\b(?:bool|char|str|String|usize|isize|u8|u16|u32|u64|i8|i16|i32|i64|f32|f64|Option|Result|Vec|Box)\b")),
        ("num", re.compile(r"\b0[xX][0-9a-fA-F_]+|\b\d[\d_]*(?:\.\d[\d_]*)?\b")),
    ],
    "c": [
        ("com", re.compile(r"//[^\n]*|/\*[\s\S]*?\*/")),
        ("str", re.compile(r'"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])*\'')),
        ("kw", re.compile(r"\b(?:include|define|if|else|for|while|do|switch|case|default|break|continue|return|typedef|struct|enum|union|const|static|inline|extern|sizeof|NULL)\b")),
        ("ty", re.compile(r"\b(?:void|char|short|int|long|float|double|unsigned|signed|size_t|uint8_t|uint16_t|uint32_t|uint64_t|int8_t|int16_t|int32_t|int64_t|bool)\b")),
        ("num", re.compile(r"\b0[xX][0-9a-fA-F]+|\b\d+(?:\.\d+)?[uUlLfF]?\b")),
    ],
    "yaml": [
        ("com", re.compile(r"#[^\n]*")),
        ("str", re.compile(r'"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])*\'')),
        ("kw", re.compile(r"^\s*[A-Za-z0-9_.-]+(?=\s*:)", re.M)),
        ("num", re.compile(r"\b(?:true|false|null|\d+(?:\.\d+)?)\b")),
    ],
    "json": [
        ("str", re.compile(r'"(?:\\.|[^"\\])*"(?=\s*:)')),
        ("com", re.compile(r'"(?:\\.|[^"\\])*"')),
        ("kw", re.compile(r"\b(?:true|false|null)\b")),
        ("num", re.compile(r"-?\b\d+(?:\.\d+)?(?:[eE][+-]?\d+)?\b")),
    ],
    "bash": [
        ("com", re.compile(r"#[^\n]*")),
        ("str", re.compile(r'"(?:\\.|[^"\\])*"|\'[^\']*\'')),
        ("kw", re.compile(r"\b(?:solix|cargo|python3|git|cd|export|if|then|else|fi|for|do|done|echo|mkdir|cp|rm|curl)\b")),
    ],
    "ebnf": [
        ("com", re.compile(r"\(\*[\s\S]*?\*\)")),
        ("str", re.compile(r'"[^"]*"|\'[^\']*\'')),
        ("kw", re.compile(r"<[A-Za-z0-9_-]+>")),
        ("op", re.compile(r"::=|\||\*|\+|\?")),
    ],
}
HIGHLIGHT_ALIASES = {"sh": "bash", "shell": "bash", "yml": "yaml", "cpp": "c", "c++": "c", "bnf": "ebnf", "rs": "rust"}


def highlight_code(raw_code: str, lang: str) -> str:
    """Apply lightweight offline syntax highlighting without external dependencies."""
    base_lang = lang.split(",", 1)[0].strip().lower()
    canonical = HIGHLIGHT_ALIASES.get(base_lang, base_lang)
    rules = HIGHLIGHT_RULES.get(canonical)
    if not rules:
        return html.escape(raw_code)
    combined = re.compile("|".join(f"(?P<{name}_{idx}>{pat.pattern})" for idx, (name, pat) in enumerate(rules)), re.M)
    out: list[str] = []
    cursor = 0
    for match in combined.finditer(raw_code):
        if match.start() > cursor:
            out.append(html.escape(raw_code[cursor:match.start()]))
        group_name = match.lastgroup or ""
        token_kind = group_name.split("_", 1)[0]
        if canonical == "json" and token_kind == "com":
            token_kind = "str"
        elif canonical == "json" and token_kind == "str":
            token_kind = "kw"
        out.append(f'<span class="tok-{token_kind}">{html.escape(match.group(0))}</span>')
        cursor = match.end()
    if cursor < len(raw_code):
        out.append(html.escape(raw_code[cursor:]))
    return "".join(out)


def _break_long_token(token: str, max_chars: int) -> list[str]:
    """Split an unbroken path/symbol token at natural delimiters so it never overflows a box."""
    if len(token) <= max_chars:
        return [token]
    parts = re.split(r"(?<=[/:\-.,_])", token)
    chunks: list[str] = []
    current = ""
    for part in parts:
        if not part:
            continue
        if len(current) + len(part) <= max_chars:
            current += part
        else:
            if current:
                chunks.append(current)
            if len(part) <= max_chars:
                current = part
            else:
                for start in range(0, len(part), max_chars):
                    piece = part[start : start + max_chars]
                    if start + max_chars < len(part):
                        chunks.append(piece)
                    else:
                        current = piece
    if current:
        chunks.append(current)
    return chunks or [token]


def _wrap_svg_label(text: str, max_chars: int = 24) -> list[str]:
    """Wrap a Mermaid node/edge label cleanly at word boundaries or delimiters without overflow."""
    normalized = text.replace("\\n", "\n").replace("<br/>", "\n").replace("<br>", "\n")
    wrapped: list[str] = []
    for paragraph in normalized.splitlines():
        words = paragraph.split()
        if not words:
            continue
        expanded: list[str] = []
        for word in words:
            expanded.extend(_break_long_token(word, max_chars))
        current = expanded[0]
        for word in expanded[1:]:
            if len(current) + 1 + len(word) <= max_chars:
                current = f"{current} {word}"
            else:
                wrapped.append(current)
                current = word
        wrapped.append(current)
    return wrapped or [""]


def _render_layered_graph_svg(
    nodes: dict[str, tuple[str, str]],
    edges: list[tuple[str, str, str, bool]],
    *,
    horizontal: bool,
) -> str:
    """Render a layered DAG/state diagram SVG with natural sizing and non-truncated labels."""
    node_ids = list(nodes.keys())
    in_degree: dict[str, int] = {nid: 0 for nid in node_ids}
    outgoing: dict[str, list[str]] = {nid: [] for nid in node_ids}
    for src_id, dst_id, _, _ in edges:
        if src_id in outgoing and dst_id in in_degree and src_id != dst_id:
            outgoing[src_id].append(dst_id)
            in_degree[dst_id] += 1

    # Longest-path layer assignment (cycle-safe fallback)
    layer: dict[str, int] = {nid: 0 for nid in node_ids}
    queue = [nid for nid in node_ids if in_degree[nid] == 0]
    visited: set[str] = set()
    while queue:
        curr = queue.pop(0)
        visited.add(curr)
        for nxt in outgoing[curr]:
            if nxt not in visited:
                layer[nxt] = max(layer[nxt], layer[curr] + 1)
            in_degree[nxt] -= 1
            if in_degree[nxt] == 0:
                queue.append(nxt)
    # Place any cycle-only nodes on layer after their earliest visited predecessor
    for nid in node_ids:
        if nid not in visited:
            preds = [src for src, dst, _, _ in edges if dst == nid and src != nid and src in visited]
            layer[nid] = (max(layer[p] for p in preds) + 1) if preds else 0

    layers: dict[int, list[str]] = {}
    for nid in node_ids:
        layers.setdefault(layer[nid], []).append(nid)
    sorted_layer_keys = sorted(layers.keys())

    # Barycenter sweep (forward + backward) to minimize edge crossings between adjacent layers
    preds_map: dict[str, list[str]] = {nid: [] for nid in node_ids}
    succs_map: dict[str, list[str]] = {nid: [] for nid in node_ids}
    for src_id, dst_id, _, _ in edges:
        if src_id in succs_map and dst_id in preds_map and src_id != dst_id:
            preds_map[dst_id].append(src_id)
            succs_map[src_id].append(dst_id)

    for _ in range(4):
        for lk in sorted_layer_keys[1:]:
            prev_keys = [k for k in sorted_layer_keys if k < lk]
            pos_index = {
                nid: idx
                for prev_lk in prev_keys
                for idx, nid in enumerate(layers[prev_lk])
            }
            cur_order = {nid: idx for idx, nid in enumerate(layers[lk])}
            layers[lk].sort(
                key=lambda nid: (
                    sum(pos_index[p] for p in preds_map[nid] if p in pos_index)
                    / max(1, sum(1 for p in preds_map[nid] if p in pos_index))
                    if any(p in pos_index for p in preds_map[nid])
                    else cur_order[nid]
                )
            )
        for lk in reversed(sorted_layer_keys[:-1]):
            next_keys = [k for k in sorted_layer_keys if k > lk]
            pos_index = {
                nid: idx
                for next_lk in next_keys
                for idx, nid in enumerate(layers[next_lk])
            }
            cur_order = {nid: idx for idx, nid in enumerate(layers[lk])}
            layers[lk].sort(
                key=lambda nid: (
                    sum(pos_index[s] for s in succs_map[nid] if s in pos_index)
                    / max(1, sum(1 for s in succs_map[nid] if s in pos_index))
                    if any(s in pos_index for s in succs_map[nid])
                    else cur_order[nid]
                )
            )

    pad = 36
    has_edge_labels = any(bool(lbl) for _, _, lbl, _ in edges)
    layer_gap = (152 if has_edge_labels else 78) if horizontal else (96 if has_edge_labels else 62)
    item_gap = 34 if horizontal else 38

    # Auto-flip wide horizontal flowcharts to vertical layout so they never scroll or shrink tiny
    if horizontal:
        est_layers = max(layer.values(), default=0) + 1
        est_w = est_layers * (180 + layer_gap) + pad * 2
        if est_w > 940:
            return _render_layered_graph_svg(nodes, edges, horizontal=False)

    # Size each node from its wrapped label
    box_sizes: dict[str, tuple[int, int, list[str]]] = {}
    for nid in node_ids:
        raw_label, shape = nodes[nid]
        if shape == "dot":
            box_sizes[nid] = (18, 18, [])
            continue
        lines = _wrap_svg_label(raw_label, max_chars=24)
        longest = max((len(ln) for ln in lines), default=4)
        w = max(124, min(260, int(longest * 7.2) + 34))
        h = max(38, len(lines) * 16 + 18)
        if shape == "diamond":
            w = max(w + 18, 136)
            h = max(h + 10, 48)
        box_sizes[nid] = (w, h, lines)

    positions: dict[str, tuple[int, int]] = {}
    if horizontal:
        layer_widths = [max(box_sizes[nid][0] for nid in layers[lk]) for lk in sorted_layer_keys]
        layer_heights = [
            sum(box_sizes[nid][1] for nid in layers[lk]) + item_gap * (len(layers[lk]) - 1)
            for lk in sorted_layer_keys
        ]
        total_h = max(layer_heights, default=60) + pad * 2
        cur_x = pad
        for idx, lk in enumerate(sorted_layer_keys):
            col_w = layer_widths[idx]
            col_h = layer_heights[idx]
            cur_y = (total_h - col_h) // 2
            for nid in layers[lk]:
                bw, bh, _ = box_sizes[nid]
                positions[nid] = (cur_x + (col_w - bw) // 2, cur_y)
                cur_y += bh + item_gap
            cur_x += col_w + layer_gap
        max_x = cur_x - layer_gap + pad
        max_y = total_h
    else:
        layer_heights = [max(box_sizes[nid][1] for nid in layers[lk]) for lk in sorted_layer_keys]
        layer_widths = [
            sum(box_sizes[nid][0] for nid in layers[lk]) + item_gap * (len(layers[lk]) - 1)
            for lk in sorted_layer_keys
        ]
        total_w = max(layer_widths, default=200) + pad * 2
        cur_y = pad
        for idx, lk in enumerate(sorted_layer_keys):
            row_h = layer_heights[idx]
            row_w = layer_widths[idx]
            cur_x = (total_w - row_w) // 2
            for nid in layers[lk]:
                bw, bh, _ = box_sizes[nid]
                positions[nid] = (cur_x, cur_y + (row_h - bh) // 2)
                cur_x += bw + item_gap
            cur_y += row_h + layer_gap
        max_x = total_w
        max_y = cur_y - layer_gap + pad

    def clip_point(src_id: str, dst_id: str) -> tuple[float, float, float, float]:
        sx, sy = positions[src_id]
        sw, sh, _ = box_sizes[src_id]
        dx, dy = positions[dst_id]
        dw, dh, _ = box_sizes[dst_id]
        scx, scy = sx + sw / 2.0, sy + sh / 2.0
        dcx, dcy = dx + dw / 2.0, dy + dh / 2.0
        if src_id == dst_id:
            return sx + sw, sy + sh * 0.35, sx + sw, sy + sh * 0.65
        if horizontal:
            if dcx >= scx:
                return sx + sw, scy, dx, dcy
            return sx, scy, dx + dw, dcy
        if dcy >= scy:
            return scx, sy + sh, dcx, dy
        return scx, sy, dcx, dy + dh

    svg_parts = [
        f'<svg class="mermaid-svg" viewBox="0 0 {int(max_x)} {int(max_y)}" '
        f'width="{int(max_x)}" height="{int(max_y)}" '
        f'style="max-width:100%;height:auto;" role="img" aria-label="Mermaid diagram">',
        '<defs>'
        '<marker id="solix-arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">'
        '<path d="M 0 1 L 9 5 L 0 9 z" fill="var(--accent)"/></marker>'
        '</defs>',
    ]

    edge_label_items: list[dict[str, object]] = []
    for src_id, dst_id, edge_lbl, bidir in edges:
        if src_id not in positions or dst_id not in positions:
            continue
        x1, y1, x2, y2 = clip_point(src_id, dst_id)
        marker_start = ' marker-start="url(#solix-arrow)"' if bidir else ""
        if src_id == dst_id:
            loop_x = x1 + 42
            path_d = f"M {x1:.1f} {y1:.1f} C {loop_x:.1f} {y1:.1f}, {loop_x:.1f} {y2:.1f}, {x2:.1f} {y2:.1f}"
            lx, ly = loop_x + 10, (y1 + y2) / 2.0
        elif horizontal:
            mid_x = (x1 + x2) / 2.0
            path_d = f"M {x1:.1f} {y1:.1f} C {mid_x:.1f} {y1:.1f}, {mid_x:.1f} {y2:.1f}, {x2:.1f} {y2:.1f}"
            lx, ly = mid_x, (y1 + y2) / 2.0
        else:
            mid_y = (y1 + y2) / 2.0
            path_d = f"M {x1:.1f} {y1:.1f} C {x1:.1f} {mid_y:.1f}, {x2:.1f} {mid_y:.1f}, {x2:.1f} {y2:.1f}"
            lx, ly = (x1 + x2) / 2.0, mid_y
        svg_parts.append(
            f'<path d="{path_d}" fill="none" stroke="var(--accent)" stroke-width="1.6" '
            f'stroke-linecap="round"{marker_start} marker-end="url(#solix-arrow)" opacity="0.88"/>'
        )
        if edge_lbl:
            lbl_lines = _wrap_svg_label(edge_lbl, max_chars=22)
            if len(lbl_lines) > 2:
                lbl_lines = [lbl_lines[0], lbl_lines[1][:21] + "…"]
            pw = max(38, max(len(ln) for ln in lbl_lines) * 6.0 + 14)
            ph = len(lbl_lines) * 13 + 7
            edge_label_items.append(
                {
                    "x": lx,
                    "y": ly,
                    "orig_y": ly,
                    "w": pw,
                    "h": ph,
                    "lines": lbl_lines,
                }
            )

    # De-overlap edge label pills against each other and against node boxes (clamped near origin)
    node_rects = [(px, py, box_sizes[nid][0], box_sizes[nid][1]) for nid, (px, py) in positions.items()]
    for _ in range(18):
        moved = False
        for i in range(len(edge_label_items)):
            a = edge_label_items[i]
            ax1, ay1 = a["x"] - a["w"] / 2, a["y"] - a["h"] / 2
            ax2, ay2 = ax1 + a["w"], ay1 + a["h"]
            # Push away from overlapping nodes (max +/- 28px drift from edge midpoint)
            for nx, ny, nw, nh in node_rects:
                if ax1 < nx + nw + 4 and ax2 > nx - 4 and ay1 < ny + nh + 4 and ay2 > ny - 4:
                    push_up = ay2 - (ny - 4)
                    push_dn = (ny + nh + 4) - ay1
                    delta = -min(push_up, 10) if push_up < push_dn else min(push_dn, 10)
                    cand_y = a["y"] + delta
                    if abs(cand_y - a["orig_y"]) <= 28:
                        a["y"] = cand_y
                        moved = True
            # Push away from other pills
            for j in range(i + 1, len(edge_label_items)):
                b = edge_label_items[j]
                bx1, by1 = b["x"] - b["w"] / 2, b["y"] - b["h"] / 2
                bx2, by2 = bx1 + b["w"], by1 + b["h"]
                if ax1 < bx2 + 6 and ax2 > bx1 - 6 and ay1 < by2 + 4 and ay2 > by1 - 4:
                    overlap_y = min(ay2, by2) - max(ay1, by1) + 5
                    step = max(overlap_y / 2.0, 4.0)
                    if a["y"] <= b["y"]:
                        if abs((a["y"] - step) - a["orig_y"]) <= 36:
                            a["y"] -= step
                        if abs((b["y"] + step) - b["orig_y"]) <= 36:
                            b["y"] += step
                    else:
                        if abs((a["y"] + step) - a["orig_y"]) <= 36:
                            a["y"] += step
                        if abs((b["y"] - step) - b["orig_y"]) <= 36:
                            b["y"] -= step
                    moved = True
        if not moved:
            break

    # Expand viewBox bounds if any pill nudged near/past the edge
    min_x, min_y = 0.0, 0.0
    for item in edge_label_items:
        min_x = min(min_x, item["x"] - item["w"] / 2 - 12)
        min_y = min(min_y, item["y"] - item["h"] / 2 - 12)
        max_x = max(max_x, item["x"] + item["w"] / 2 + 12)
        max_y = max(max_y, item["y"] + item["h"] / 2 + 12)

    if min_x < 0 or min_y < 0:
        vx, vy = int(min_x), int(min_y)
        vw, vh = int(max_x - min_x), int(max_y - min_y)
    else:
        vx, vy = 0, 0
        vw, vh = int(max_x), int(max_y)
    # Always fit inside the reading column with no horizontal scrollbar
    svg_style = f"width:100%;max-width:{vw}px;height:auto;"
    svg_parts[0] = (
        f'<svg class="mermaid-svg" viewBox="{vx} {vy} {vw} {vh}" '
        f'style="{svg_style}" role="img" aria-label="Mermaid diagram">'
    )

    edge_labels_svg: list[str] = []
    for item in edge_label_items:
        lx, ly, pw, ph, lbl_lines = item["x"], item["y"], item["w"], item["h"], item["lines"]
        edge_labels_svg.append(
            f'<rect x="{lx - pw / 2:.1f}" y="{ly - ph / 2:.1f}" width="{pw:.1f}" height="{ph:.1f}" rx="4" '
            f'fill="var(--code-bg)" stroke="var(--border)" stroke-width="0.9"/>'
        )
        start_ly = ly - (len(lbl_lines) - 1) * 6.5 + 3.5
        for idx, line in enumerate(lbl_lines):
            edge_labels_svg.append(
                f'<text x="{lx:.1f}" y="{start_ly + idx * 13:.1f}" text-anchor="middle" fill="var(--muted)" '
                f'font-size="10" font-family="ui-sans-serif, system-ui, sans-serif">{html.escape(line)}</text>'
            )

    for nid in node_ids:
        px, py = positions[nid]
        bw, bh, lines = box_sizes[nid]
        _, shape = nodes[nid]
        if shape == "dot":
            cx, cy = px + bw / 2.0, py + bh / 2.0
            svg_parts.append(f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="7" fill="var(--accent)" stroke="var(--text)" stroke-width="1.4"/>')
            continue
        if shape == "diamond":
            cx, cy = px + bw / 2.0, py + bh / 2.0
            svg_parts.append(
                f'<polygon points="{cx:.1f},{py} {px + bw},{cy:.1f} {cx:.1f},{py + bh} {px},{cy:.1f}" '
                f'fill="var(--surface-alt)" stroke="var(--accent)" stroke-width="1.3"/>'
            )
        else:
            rx = "18" if shape == "pill" else "8"
            svg_parts.append(
                f'<rect x="{px}" y="{py}" width="{bw}" height="{bh}" rx="{rx}" '
                f'fill="var(--surface-alt)" stroke="var(--border)" stroke-width="1.3"/>'
            )
        start_y = py + (bh - (len(lines) - 1) * 15) / 2.0 + 4
        for idx, line in enumerate(lines):
            svg_parts.append(
                f'<text x="{px + bw / 2.0:.1f}" y="{start_y + idx * 15:.1f}" text-anchor="middle" '
                f'fill="var(--text)" font-size="11.5" font-family="ui-sans-serif, system-ui, sans-serif">{html.escape(line)}</text>'
            )

    svg_parts.extend(edge_labels_svg)
    svg_parts.append("</svg>")
    return "".join(svg_parts)


def _render_sequence_svg(lines: list[str]) -> str | None:
    """Render a Mermaid sequenceDiagram as an offline inline SVG."""
    participants: list[str] = []
    labels: dict[str, str] = {}
    events: list[tuple[str, str, str, str, bool]] = []
    part_re = re.compile(r'^(?:participant|actor)\s+([A-Za-z0-9_]+)(?:\s+as\s+(.+))?$')
    msg_re = re.compile(r'^([A-Za-z0-9_]+)\s*(-->>|->>|-->|->|-x)\s*([A-Za-z0-9_]+)\s*:\s*(.+)$')
    note_re = re.compile(r'^Note\s+(over|left of|right of)\s+([A-Za-z0-9_,\s]+?)\s*:\s*(.+)$', re.IGNORECASE)

    def ensure_part(pid: str, label: str | None = None) -> None:
        if pid not in labels:
            participants.append(pid)
            labels[pid] = (label or pid).strip().strip('"')

    for ln in lines[1:]:
        pm = part_re.match(ln)
        if pm:
            ensure_part(pm.group(1), pm.group(2))
            continue
        mm = msg_re.match(ln)
        if mm:
            src, arrow, dst, msg = mm.groups()
            ensure_part(src)
            ensure_part(dst)
            events.append(("msg", src, dst, msg.strip().strip('"'), arrow.startswith("--")))
            continue
        nm = note_re.match(ln)
        if nm:
            _, targets, note_txt = nm.groups()
            target_ids = [t.strip() for t in targets.split(",") if t.strip()]
            for tid in target_ids:
                ensure_part(tid)
            events.append(("note", target_ids[0], target_ids[-1], note_txt.strip().strip('"'), False))

    if not participants or not events:
        return None

    col_w = 260
    pad_x = 40
    header_h = 52
    top_y = 20
    centers = {pid: pad_x + idx * col_w + col_w // 2 for idx, pid in enumerate(participants)}

    # Pre-wrap every event label and compute dynamic row heights so nothing overflows
    prepared: list[tuple[str, str, str, list[str], bool, int]] = []
    for kind, src, dst, text, dashed in events:
        if kind == "note":
            wrapped = _wrap_svg_label(text, max_chars=42)
            rh = max(46, len(wrapped) * 14 + 26)
        else:
            span = max(1, abs(participants.index(dst) - participants.index(src)))
            max_ch = max(28, span * 34)
            wrapped = _wrap_svg_label(text, max_chars=max_ch)
            rh = max(48, len(wrapped) * 14 + 32)
        prepared.append((kind, src, dst, wrapped, dashed, rh))

    max_x = pad_x * 2 + len(participants) * col_w
    max_y = top_y + header_h + 24 + sum(item[5] for item in prepared) + 28

    seq_style = f"width:100%;max-width:{max_x}px;height:auto;"
    svg_parts = [
        f'<svg class="mermaid-svg" viewBox="0 0 {max_x} {max_y}" '
        f'style="{seq_style}" role="img" aria-label="Mermaid sequence diagram">',
        '<defs>'
        '<marker id="solix-seq-arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto">'
        '<path d="M 0 1 L 9 5 L 0 9 z" fill="var(--accent)"/></marker>'
        '</defs>',
    ]

    for pid in participants:
        cx = centers[pid]
        lines_lbl = _wrap_svg_label(labels[pid], max_chars=26)
        bw = max(136, min(col_w - 22, max(len(ln) for ln in lines_lbl) * 7 + 26))
        bh = max(38, len(lines_lbl) * 15 + 16)
        svg_parts.append(
            f'<line x1="{cx}" y1="{top_y + bh}" x2="{cx}" y2="{max_y - 16}" '
            f'stroke="var(--border)" stroke-width="1.3" stroke-dasharray="5 4"/>'
            f'<rect x="{cx - bw // 2}" y="{top_y}" width="{bw}" height="{bh}" rx="7" '
            f'fill="var(--surface-alt)" stroke="var(--accent)" stroke-width="1.3"/>'
        )
        sy = top_y + (bh - (len(lines_lbl) - 1) * 14) / 2.0 + 4
        for idx, line in enumerate(lines_lbl):
            svg_parts.append(
                f'<text x="{cx}" y="{sy + idx * 14:.1f}" text-anchor="middle" fill="var(--text)" '
                f'font-size="11.5" font-weight="600" font-family="ui-sans-serif, system-ui, sans-serif">{html.escape(line)}</text>'
            )

    cur_y = top_y + header_h + 24
    for kind, src, dst, wrapped, dashed, rh in prepared:
        mid_y = cur_y + rh / 2.0
        if kind == "note":
            longest = max((len(ln) for ln in wrapped), default=8)
            nw = max(190, min(max_x - 32, longest * 6.5 + 32))
            nh = len(wrapped) * 14 + 16
            cx_note = (centers[src] + centers[dst]) / 2.0
            nx = max(16.0, min(max_x - nw - 16.0, cx_note - nw / 2.0))
            ny = mid_y - nh / 2.0
            svg_parts.append(
                f'<rect x="{nx:.1f}" y="{ny:.1f}" width="{nw:.1f}" height="{nh:.1f}" rx="6" '
                f'fill="var(--surface)" stroke="var(--border)" stroke-width="1.1"/>'
            )
            sy = ny + 18
            for idx, line in enumerate(wrapped):
                svg_parts.append(
                    f'<text x="{nx + nw / 2:.1f}" y="{sy + idx * 14:.1f}" text-anchor="middle" fill="var(--muted)" '
                    f'font-size="10.5" font-family="ui-sans-serif, system-ui, sans-serif">{html.escape(line)}</text>'
                )
        else:
            x1, x2 = centers[src], centers[dst]
            dash_attr = ' stroke-dasharray="5 4"' if dashed else ""
            if src == dst:
                arrow_y = cur_y + rh - 16
                svg_parts.append(
                    f'<path d="M {x1} {arrow_y - 10} C {x1 + 52} {arrow_y - 10}, {x1 + 52} {arrow_y + 10}, {x1} {arrow_y + 10}" '
                    f'fill="none" stroke="var(--accent)" stroke-width="1.5"{dash_attr} marker-end="url(#solix-seq-arrow)"/>'
                )
                sy = arrow_y - 14 - (len(wrapped) - 1) * 13
                for idx, line in enumerate(wrapped):
                    svg_parts.append(
                        f'<text x="{x1 + 8}" y="{sy + idx * 13:.1f}" text-anchor="start" fill="var(--text)" '
                        f'font-size="10.5" font-family="ui-sans-serif, system-ui, sans-serif">{html.escape(line)}</text>'
                    )
            else:
                arrow_y = cur_y + rh - 14
                lbl_x = (x1 + x2) / 2.0
                sy = arrow_y - 8 - (len(wrapped) - 1) * 13
                svg_parts.append(
                    f'<line x1="{x1}" y1="{arrow_y}" x2="{x2}" y2="{arrow_y}" stroke="var(--accent)" '
                    f'stroke-width="1.6"{dash_attr} marker-end="url(#solix-seq-arrow)"/>'
                )
                for idx, line in enumerate(wrapped):
                    svg_parts.append(
                        f'<text x="{lbl_x:.1f}" y="{sy + idx * 13:.1f}" text-anchor="middle" fill="var(--text)" '
                        f'font-size="10.5" font-family="ui-sans-serif, system-ui, sans-serif">{html.escape(line)}</text>'
                    )
        cur_y += rh

    svg_parts.append("</svg>")
    return "".join(svg_parts)


def render_mermaid_block(raw_mermaid: str) -> str:
    """Render Mermaid flowcharts, stateDiagram-v2, and sequenceDiagrams to offline inline SVG."""
    escaped_source = html.escape(raw_mermaid)
    lines = [ln.strip() for ln in raw_mermaid.splitlines() if ln.strip() and not ln.strip().startswith("%%")]
    header = lines[0].lower() if lines else ""
    svg_out: str | None = None

    if header.startswith(("flowchart", "graph")):
        node_tok = r'([A-Za-z0-9_]+)(?:\["([^"]+)"\]|\[([^\]]+)\]|\{"([^"]+)"\}|\{([^}]+)\}|\("([^"]+)"\)|\(([^)]+)\))?'
        edge_re = re.compile(
            rf'{node_tok}\s*(<-->|-->|==>|\-\.\->|--\s+"?([^"]+)"?\s+-->)\s*(?:\|"?([^"|]+)"?\|)?\s*{node_tok}'
        )
        nodes: dict[str, tuple[str, str]] = {}
        edges: list[tuple[str, str, str, bool]] = []

        def record_node(nid: str, groups: tuple[str | None, ...]) -> None:
            b_q, b_u, d_q, d_u, p_q, p_u = groups
            lbl = b_q or b_u or d_q or d_u or p_q or p_u
            shape = "diamond" if (d_q or d_u) else ("pill" if (p_q or p_u) else "rect")
            if nid not in nodes:
                nodes[nid] = ((lbl or nid).strip(), shape)
            elif lbl:
                nodes[nid] = (lbl.strip(), shape)

        for ln in lines[1:]:
            if ln.startswith(("subgraph ", "end", "classDef ", "class ", "style ")):
                continue
            match = edge_re.search(ln)
            if not match:
                continue
            groups = match.groups()
            src_id = groups[0]
            op = groups[7]
            inline_lbl = groups[8] or groups[9] or ""
            dst_id = groups[10]
            record_node(src_id, groups[1:7])
            record_node(dst_id, groups[11:17])
            edges.append((src_id, dst_id, inline_lbl.strip(), op.startswith("<")))
        if nodes and edges:
            svg_out = _render_layered_graph_svg(nodes, edges, horizontal=("lr" in header or "rl" in header))

    elif header.startswith("statediagram"):
        state_re = re.compile(r'^(\[\*\]|[A-Za-z0-9_]+)\s*-->\s*(\[\*\]|[A-Za-z0-9_]+)(?:\s*:\s*(.+))?$')
        nodes = {}
        edges = []
        for ln in lines[1:]:
            sm = state_re.match(ln)
            if not sm:
                continue
            src_raw, dst_raw, lbl = sm.groups()
            src_id = "__start__" if src_raw == "[*]" else src_raw
            dst_id = "__end__" if dst_raw == "[*]" else dst_raw
            if src_id == "__start__":
                nodes.setdefault(src_id, ("", "dot"))
            else:
                nodes.setdefault(src_id, (src_raw, "pill"))
            if dst_id == "__end__":
                nodes.setdefault(dst_id, ("", "dot"))
            else:
                nodes.setdefault(dst_id, (dst_raw, "pill"))
            edges.append((src_id, dst_id, (lbl or "").strip().strip('"'), False))
        if nodes and edges:
            svg_out = _render_layered_graph_svg(nodes, edges, horizontal=False)

    elif header.startswith("sequencediagram"):
        svg_out = _render_sequence_svg(lines)

    if svg_out:
        return (
            '<div class="code-card mermaid-card"><div class="code-header"><span>mermaid diagram</span></div>'
            f'<div class="mermaid-svg-wrap">{svg_out}</div>'
            f'<details class="mermaid-source"><summary>View source</summary><pre class="mermaid"><code>{escaped_source}</code></pre></details></div>'
        )
    return (
        '<div class="code-card mermaid-card"><div class="code-header"><span>mermaid diagram</span></div>'
        f'<pre class="mermaid"><code>{escaped_source}</code></pre></div>'
    )


def shorten_sidebar_title(raw_title: str) -> str:
    """Produce a short, single-line sidebar label from a full page H1 title."""
    cleaned = raw_title.replace("`", "").strip()
    # Keep only the primary title before a dash subtitle ("solix check - Semantic...")
    cleaned = re.split(r"\s+[–—-]\s+", cleaned, maxsplit=1)[0].strip()
    # Remove trailing parentheticals like "(CompilationOptions)" or "(github.rs)"
    cleaned = re.sub(r"\s*\([^)]*\)\s*$", "", cleaned).strip()
    # Remove redundant leading "Solix "
    if cleaned.startswith("Solix ") and len(cleaned) > 10:
        cleaned = cleaned[len("Solix "):].strip()
    # Remove redundant trailing qualifiers when another noun remains
    for suffix in (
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
    ):
        if cleaned.endswith(suffix) and len(cleaned) > len(suffix) + 1:
            cleaned = cleaned[: -len(suffix)].strip()
    for prefix in ("Modifier: ", "Primitive: ", "Primitive Type: "):
        if cleaned.startswith(prefix) and len(cleaned) > len(prefix) + 1:
            cleaned = cleaned[len(prefix):].strip()
    # Strip trailing punctuation left over
    cleaned = cleaned.rstrip(" :-–—").strip()
    return cleaned or raw_title.strip()


def compute_backlinks(
    pages: list[DocPage],
    user_page_map: dict[Path, str],
) -> dict[str, list[tuple[str, str]]]:
    """Compute reverse Markdown link graph (target out_rel_path -> list of (title, source out_rel_path))."""
    page_by_out: dict[str, DocPage] = {page.out_rel_path: page for page in pages}
    incoming: dict[str, dict[str, str]] = {}
    md_link_re = re.compile(r"\]\(([^)#]+)(?:#[^)]*)?\)")
    for page in pages:
        if page.section == "api":
            continue
        for match in md_link_re.finditer(page.markdown_text):
            raw_target = match.group(1).strip()
            if not raw_target or raw_target.startswith(("http://", "https://", "mailto:", "file:")):
                continue
            resolved = (page.source_path.parent / raw_target).resolve()
            target_out = user_page_map.get(resolved)
            if not target_out or target_out == page.out_rel_path or target_out not in page_by_out:
                continue
            incoming.setdefault(target_out, {})[page.out_rel_path] = page.title
    return {
        target_out: sorted(((title, src_out) for src_out, title in srcs.items()), key=lambda item: item[0].lower())
        for target_out, srcs in incoming.items()
    }


def build_page_html(
    page: DocPage,
    version: str,
    user_page_map: dict[Path, str],
    docs_root: Path,
    repo_root: Path,
    backlinks: list[tuple[str, str]] | None = None,
) -> str:
    """Renders a complete standalone HTML page for `page`."""
    prefix = asset_prefix_for(page.out_rel_path)

    def rewrite(target: str) -> str:
        return rewrite_link_target(
            target,
            page.source_path,
            docs_root,
            repo_root,
            user_page_map,
            page.out_rel_path,
            version,
        )

    backlinks_html = ""
    if backlinks:
        items_html = "".join(
            f'<li><a href="{html.escape(prefix + src_out, quote=True)}">{html.escape(src_title)}</a></li>'
            for src_title, src_out in backlinks[:20]
        )
        backlinks_html = (
            '<section class="backlinks-section">'
            "<h2>Referenced By</h2>"
            f'<ul class="backlinks-list">{items_html}</ul>'
            "</section>"
        )

    article_html, toc_entries = render_markdown_to_html(page.markdown_text, link_rewriter=rewrite)
    article_html = article_html + "\n" + backlinks_html

    toc_html = ""
    if toc_entries:
        toc_items = "".join(
            f'<li class="toc-lvl-{level}"><a href="#{html.escape(slug, quote=True)}">{html.escape(label)}</a></li>'
            for level, slug, label in toc_entries
        )
        toc_html = (
            '<aside class="toc-panel">'
            '<div class="toc-title">On This Page</div>'
            f"<ul>{toc_items}</ul></aside>"
        )

    section_name = SECTION_TITLES.get(page.section, page.section.title())
    root_href = f"{prefix}index.html"
    return f"""<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <title>{html.escape(page.title)} — Solix v{html.escape(version)} Docs</title>
  <link rel="stylesheet" href="{prefix}assets/style.css">
</head>
<body data-root-prefix="{html.escape(prefix, quote=True)}" data-current-path="{html.escape(page.out_rel_path, quote=True)}" data-current-section="{html.escape(page.section, quote=True)}">
  <header class="topbar">
    <div class="topbar-left">
      <button type="button" class="menu-toggle" onclick="toggleSidebar()" aria-label="Toggle navigation">&#9776;</button>
      <a class="brand" href="{html.escape(root_href, quote=True)}">
        <span class="brand-badge">Solix</span>
        <span class="brand-title">Documentation</span>
      </a>
      <span class="version-pill">v{html.escape(version)}</span>
    </div>
    <div class="search-wrap">
      <input id="wiki-search-input" type="search" placeholder="Search docs, keywords, errors (press /)..." autocomplete="off" aria-label="Search Solix documentation">
      <div id="wiki-search-results" class="search-results" hidden></div>
    </div>
    <div class="topbar-actions">
      <button type="button" id="theme-toggle" class="theme-btn" onclick="toggleTheme()" title="Toggle theme">Theme</button>
    </div>
  </header>

  <div class="layout">
    <nav id="sidebar" class="sidebar" aria-label="Documentation Navigation">
      <noscript><a class="nav-link" href="{html.escape(root_href, quote=True)}">Documentation Home</a></noscript>
    </nav>
    <main class="main-content">
      <div class="breadcrumb">
        <a href="{html.escape(root_href, quote=True)}">Solix v{html.escape(version)}</a>
        <span>/</span>
        <span>{html.escape(section_name)}</span>
        <span>/</span>
        <span>{html.escape(page.title)}</span>
      </div>
      <article class="doc-article">
        {article_html}
      </article>
      <footer class="doc-footer">
        <span>Offline documentation bundled for Solix toolchain <strong>v{html.escape(version)}</strong></span>
        <span>Source: <code>{html.escape(page.repo_rel_path)}</code></span>
      </footer>
    </main>
    {toc_html}
  </div>

  <script src="{prefix}assets/search_index.js"></script>
  <script src="{prefix}assets/app.js"></script>
</body>
</html>
"""


SITE_CSS = """\
:root {
  --bg: #0d1117;
  --surface: #161b22;
  --surface-alt: #1f242c;
  --border: #30363d;
  --text: #e6edf3;
  --muted: #8b949e;
  --accent: #58a6ff;
  --accent-soft: rgba(88, 166, 255, 0.14);
  --code-bg: #12171e;
  --note: #388bfd;
  --tip: #3fb950;
  --important: #a371f7;
  --warning: #d29922;
  --caution: #f85149;
}

.tok-kw { color: #ff7b72; font-weight: 600; }
.tok-ty { color: #79c0ff; }
.tok-str { color: #a5d6ff; }
.tok-num { color: #79c0ff; }
.tok-com { color: #8b949e; font-style: italic; }
.tok-op { color: #d2a8ff; }
body.light-theme .tok-kw { color: #cf222e; }
body.light-theme .tok-ty { color: #0550ae; }
body.light-theme .tok-str { color: #0a3069; }
body.light-theme .tok-num { color: #0550ae; }
body.light-theme .tok-com { color: #6e7781; }
body.light-theme .tok-op { color: #8250df; }
.mermaid-svg-wrap { padding: 18px; overflow-x: auto; background: var(--code-bg); text-align: center; }
.mermaid-svg { max-width: 100%; height: auto; display: inline-block; vertical-align: middle; }
.mermaid-source summary { cursor: pointer; padding: 6px 14px; font-size: 12px; color: var(--muted); border-top: 1px solid var(--border); }
.backlinks-section { margin-top: 40px; padding-top: 20px; border-top: 1px solid var(--border); }
.backlinks-list { columns: 2 220px; gap: 16px; padding-left: 20px; }

body.light-theme {
  --bg: #ffffff;
  --surface: #f6f8fa;
  --surface-alt: #eef2f6;
  --border: #d0d7de;
  --text: #1f2328;
  --muted: #656d76;
  --accent: #0969da;
  --accent-soft: rgba(9, 105, 218, 0.12);
  --code-bg: #f3f5f7;
}

* { box-sizing: border-box; }

body {
  margin: 0;
  font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif;
  background: var(--bg);
  color: var(--text);
  line-height: 1.65;
}

a { color: var(--accent); text-decoration: none; }
a:hover { text-decoration: underline; }

.topbar {
  position: sticky;
  top: 0;
  z-index: 40;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 10px 20px;
  background: var(--surface);
  border-bottom: 1px solid var(--border);
}

.topbar-left { display: flex; align-items: center; gap: 10px; }
.brand { display: flex; align-items: center; gap: 8px; color: var(--text); font-weight: 700; }
.brand:hover { text-decoration: none; }
.brand-badge {
  background: var(--accent);
  color: #ffffff;
  padding: 2px 8px;
  border-radius: 6px;
  font-size: 0.85rem;
  letter-spacing: 0.02em;
}
.version-pill {
  font-size: 0.78rem;
  padding: 2px 8px;
  border-radius: 999px;
  border: 1px solid var(--border);
  background: var(--surface-alt);
  color: var(--muted);
}

.search-wrap { position: relative; flex: 1; max-width: 460px; }
#wiki-search-input {
  width: 100%;
  padding: 7px 12px;
  border-radius: 6px;
  border: 1px solid var(--border);
  background: var(--bg);
  color: var(--text);
  font-size: 0.92rem;
}
.search-results {
  position: absolute;
  top: calc(100% + 6px);
  left: 0;
  right: 0;
  max-height: 420px;
  overflow-y: auto;
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 8px;
  box-shadow: 0 12px 32px rgba(0, 0, 0, 0.35);
  z-index: 60;
}
.search-result-item {
  display: block;
  padding: 10px 14px;
  border-bottom: 1px solid var(--border);
  color: var(--text);
}
.search-result-item:hover { background: var(--accent-soft); text-decoration: none; }
.search-result-title { font-weight: 600; color: var(--accent); }
.search-result-meta { font-size: 0.78rem; color: var(--muted); }
.search-result-snippet { font-size: 0.84rem; color: var(--muted); margin-top: 2px; }

.menu-toggle {
  display: none;
  background: var(--surface-alt);
  color: var(--text);
  border: 1px solid var(--border);
  border-radius: 6px;
  padding: 4px 10px;
  cursor: pointer;
}

.theme-btn {
  background: var(--surface-alt);
  color: var(--text);
  border: 1px solid var(--border);
  border-radius: 6px;
  padding: 5px 12px;
  cursor: pointer;
  font-size: 0.85rem;
}

.layout {
  display: grid;
  grid-template-columns: 280px minmax(0, 1fr) 230px;
  min-height: calc(100vh - 53px);
}

.sidebar {
  background: var(--surface);
  border-right: 1px solid var(--border);
  padding: 16px 14px;
  overflow-y: auto;
  max-height: calc(100vh - 53px);
  position: sticky;
  top: 53px;
}

.nav-group { margin-bottom: 10px; }
.nav-group summary {
  cursor: pointer;
  font-weight: 600;
  font-size: 0.86rem;
  color: var(--text);
  padding: 4px 6px;
  display: flex;
  justify-content: space-between;
  align-items: center;
}
.nav-group .count {
  font-size: 0.75rem;
  color: var(--muted);
  background: var(--surface-alt);
  padding: 0 6px;
  border-radius: 999px;
}
.nav-group ul { list-style: none; margin: 4px 0 8px 8px; padding: 0; }
.nav-subgroup {
  margin: 4px 0 4px 6px;
  border-left: 1px solid var(--border);
  padding-left: 6px;
}
.nav-subgroup > summary {
  cursor: pointer;
  font-weight: 600;
  font-size: 0.82rem;
  color: var(--text);
  padding: 3px 6px;
  display: flex;
  justify-content: space-between;
  align-items: center;
}
.nav-subgroup ul { list-style: none; margin: 2px 0 4px 6px; padding: 0; }
.nav-home-link { margin-bottom: 10px; font-weight: 600; }
.nav-link {
  display: block;
  padding: 4px 8px;
  border-radius: 5px;
  font-size: 0.86rem;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.nav-link:hover { background: var(--surface-alt); color: var(--text); text-decoration: none; }
.nav-link.active { background: var(--accent-soft); color: var(--accent); font-weight: 600; }

.main-content {
  padding: 28px 42px;
  max-width: 920px;
  width: 100%;
  margin: 0 auto;
}

.breadcrumb {
  display: flex;
  gap: 8px;
  flex-wrap: wrap;
  font-size: 0.84rem;
  color: var(--muted);
  margin-bottom: 18px;
}

.doc-article h1, .doc-article h2, .doc-article h3, .doc-article h4 {
  margin-top: 1.5em;
  margin-bottom: 0.55em;
  line-height: 1.3;
}
.doc-article h1 { margin-top: 0; font-size: 2rem; border-bottom: 1px solid var(--border); padding-bottom: 0.35em; }
.doc-article h2 { font-size: 1.45rem; border-bottom: 1px solid var(--border); padding-bottom: 0.25em; }
.anchor-link { color: var(--muted); opacity: 0; margin-right: 6px; font-weight: 400; }
h1:hover .anchor-link, h2:hover .anchor-link, h3:hover .anchor-link { opacity: 1; }

code {
  background: var(--surface-alt);
  padding: 2px 6px;
  border-radius: 4px;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 0.88em;
}

.code-card {
  margin: 14px 0;
  border: 1px solid var(--border);
  border-radius: 8px;
  overflow: hidden;
  background: var(--code-bg);
}
.code-header {
  display: flex;
  justify-content: space-between;
  align-items: center;
  padding: 5px 12px;
  background: var(--surface-alt);
  border-bottom: 1px solid var(--border);
  font-size: 0.76rem;
  color: var(--muted);
  text-transform: uppercase;
}
.copy-btn {
  background: transparent;
  border: 1px solid var(--border);
  color: var(--text);
  border-radius: 4px;
  padding: 1px 8px;
  cursor: pointer;
  font-size: 0.75rem;
}
.code-card pre {
  margin: 0;
  padding: 14px;
  overflow-x: auto;
}
.code-card pre code { background: transparent; padding: 0; font-size: 0.88rem; }

.table-wrap { overflow-x: auto; margin: 14px 0; }
table { width: 100%; border-collapse: collapse; }
th, td { border: 1px solid var(--border); padding: 8px 12px; font-size: 0.92rem; }
th { background: var(--surface-alt); font-weight: 600; }

blockquote {
  margin: 14px 0;
  padding: 4px 16px;
  border-left: 3px solid var(--border);
  color: var(--muted);
}

.callout {
  margin: 14px 0;
  padding: 12px 16px;
  border-radius: 6px;
  border-left: 4px solid var(--note);
  background: var(--surface);
}
.callout-title { font-weight: 700; margin-bottom: 4px; font-size: 0.9rem; }
.callout-tip { border-left-color: var(--tip); }
.callout-important { border-left-color: var(--important); }
.callout-warning { border-left-color: var(--warning); }
.callout-caution { border-left-color: var(--caution); }

.toc-panel {
  padding: 24px 16px;
  border-left: 1px solid var(--border);
  position: sticky;
  top: 53px;
  max-height: calc(100vh - 53px);
  overflow-y: auto;
  font-size: 0.84rem;
}
.toc-title { font-weight: 700; margin-bottom: 8px; color: var(--text); }
.toc-panel ul { list-style: none; padding: 0; margin: 0; }
.toc-panel li { margin: 4px 0; }
.toc-lvl-3 { padding-left: 12px; }

.doc-footer {
  margin-top: 42px;
  padding-top: 16px;
  border-top: 1px solid var(--border);
  display: flex;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 8px;
  font-size: 0.82rem;
  color: var(--muted);
}

@media (max-width: 1120px) {
  .layout { grid-template-columns: 260px minmax(0, 1fr); }
  .toc-panel { display: none; }
}

@media (max-width: 820px) {
  .menu-toggle { display: inline-block; }
  .layout { grid-template-columns: minmax(0, 1fr); }
  .sidebar { display: none; position: fixed; left: 0; width: 280px; z-index: 50; }
  .sidebar.open { display: block; }
  .main-content { padding: 20px; }
}
"""

SITE_JS = """\
(function () {
  var rootPrefix = (document.body && document.body.getAttribute("data-root-prefix")) || "";
  var searchInput = document.getElementById("wiki-search-input");
  var resultsBox = document.getElementById("wiki-search-results");

  try {
    if (window.localStorage && window.localStorage.getItem("solix_docs_theme") === "light") {
      document.body.classList.add("light-theme");
    }
  } catch (storageError) {
    /* file:// storage may be restricted in hardened browser profiles */
  }

  window.toggleTheme = function () {
    document.body.classList.toggle("light-theme");
    try {
      if (window.localStorage) {
        var mode = document.body.classList.contains("light-theme") ? "light" : "dark";
        window.localStorage.setItem("solix_docs_theme", mode);
      }
    } catch (storageError) {
      /* ignore */
    }
  };

  window.toggleSidebar = function () {
    var sidebar = document.getElementById("sidebar");
    if (sidebar) {
      sidebar.classList.toggle("open");
    }
  };

  window.copyCodeBlock = function (button) {
    var card = button.closest(".code-card");
    var codeElement = card ? card.querySelector("pre code") : null;
    if (!codeElement || !navigator.clipboard) {
      return;
    }
    navigator.clipboard.writeText(codeElement.textContent || "").then(function () {
      button.textContent = "Copied";
      setTimeout(function () {
        button.textContent = "Copy";
      }, 1400);
    });
  };

  function escapeHtml(rawValue) {
    return String(rawValue)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function runOfflineSearch(rawQuery) {
    if (!resultsBox) {
      return;
    }
    var trimmed = (rawQuery || "").trim().toLowerCase();
    if (!trimmed) {
      resultsBox.hidden = true;
      resultsBox.innerHTML = "";
      return;
    }

    var terms = trimmed.split(/\\s+/).filter(Boolean);
    var entries = Array.isArray(window.SOLIX_DOCS_INDEX) ? window.SOLIX_DOCS_INDEX : [];
    var scored = [];

    for (var entryIdx = 0; entryIdx < entries.length; entryIdx += 1) {
      var entry = entries[entryIdx];
      var titleLower = (entry.title || "").toLowerCase();
      var headingsLower = (entry.headings || []).join(" ").toLowerCase();
      var excerptLower = (entry.excerpt || "").toLowerCase();
      var pathLower = (entry.path || "").toLowerCase();
      var score = 0;
      var matchedAll = true;

      for (var termIdx = 0; termIdx < terms.length; termIdx += 1) {
        var term = terms[termIdx];
        var termScore = 0;
        if (titleLower.indexOf(term) !== -1) {
          termScore += 12;
        }
        if (pathLower.indexOf(term) !== -1) {
          termScore += 6;
        }
        if (headingsLower.indexOf(term) !== -1) {
          termScore += 5;
        }
        if (excerptLower.indexOf(term) !== -1) {
          termScore += 2;
        }
        if (termScore === 0) {
          matchedAll = false;
          break;
        }
        score += termScore;
      }

      if (matchedAll && score > 0) {
        scored.push({ score: score, entry: entry });
      }
    }

    scored.sort(function (left, right) {
      return right.score - left.score;
    });

    if (scored.length === 0) {
      resultsBox.innerHTML = '<div class="search-result-item"><div class="search-result-meta">No matching documentation pages found.</div></div>';
      resultsBox.hidden = false;
      return;
    }

    var topMatches = scored.slice(0, 14);
    var htmlParts = [];
    for (var itemIdx = 0; itemIdx < topMatches.length; itemIdx += 1) {
      var item = topMatches[itemIdx].entry;
      var href = rootPrefix + item.path;
      htmlParts.push(
        '<a class="search-result-item" href="' + escapeHtml(href) + '">' +
        '<div class="search-result-title">' + escapeHtml(item.title) + '</div>' +
        '<div class="search-result-meta">' + escapeHtml(item.sectionLabel) + ' &bull; ' + escapeHtml(item.path) + '</div>' +
        '<div class="search-result-snippet">' + escapeHtml((item.excerpt || "").slice(0, 140)) + '...</div>' +
        '</a>'
      );
    }
    resultsBox.innerHTML = htmlParts.join("");
    resultsBox.hidden = false;
  }

  function formatFolderLabel(rawName) {
    var overrides = {
      guide: "User Guides",
      architecture: "Architectures",
      spec: "Specifications",
      api: "Library API Docs",
      solix_language: "Solix Language",
      dependencies: "Dependencies",
      language: "Language",
      compilation: "Compilation",
      runtime: "Runtime VM",
      toolchain: "Toolchain",
      solixlib: "Standard Library (solixlib)",
      cicd: "CI/CD & Governance",
      project_config: "Project Config",
      dependency_system: "Dependency System",
      inputs: "Compiler Inputs",
      pipeline: "Pipeline",
      bundling: "Bundling",
      outputs: "Outputs",
      diagnostics: "Diagnostics",
      loader: "Loader",
      execution: "Execution",
      memory: "Memory & ARC",
      ffi: "Native FFI",
      embedding: "Host Embedding",
      cli: "CLI Core",
      store: "Package Store",
      commands: "CLI Commands",
      tools: "Developer Tools",
      services: "Editor Services",
      lsp: "LSP Protocol",
      dap: "DAP Debugger",
      vscode: "VS Code Extension",
      control_flow: "Control Flow",
      declarations: "Declarations",
      expressions: "Expressions",
      modifiers: "Modifiers",
      primitives: "Primitives",
      statements: "Statements",
      errors: "Error Codes",
      workflows: "Workflows",
      verification: "Verification",
      benchmarks: "Benchmarks",
      publishing: "Publishing"
    };
    if (overrides[rawName]) {
      return overrides[rawName];
    }
    return rawName.replace(/_/g, " ").replace(/\\b\\w/g, function (ch) {
      return ch.toUpperCase();
    });
  }

  function createTreeNode(label) {
    return {
      label: label,
      indexEntry: null,
      children: {},
      leaves: []
    };
  }

  function countTreeEntries(treeNode) {
    var total = treeNode.indexEntry ? 1 : 0;
    total += treeNode.leaves.length;
    var childKeys = Object.keys(treeNode.children);
    for (var childIdx = 0; childIdx < childKeys.length; childIdx += 1) {
      total += countTreeEntries(treeNode.children[childKeys[childIdx]]);
    }
    return total;
  }

  function treeContainsPath(treeNode, targetPath) {
    if (treeNode.indexEntry && treeNode.indexEntry.path === targetPath) {
      return true;
    }
    for (var leafIdx = 0; leafIdx < treeNode.leaves.length; leafIdx += 1) {
      if (treeNode.leaves[leafIdx].path === targetPath) {
        return true;
      }
    }
    var childKeys = Object.keys(treeNode.children);
    for (var childIdx = 0; childIdx < childKeys.length; childIdx += 1) {
      if (treeContainsPath(treeNode.children[childKeys[childIdx]], targetPath)) {
        return true;
      }
    }
    return false;
  }

  function renderTreeBranch(treeNode, currentPath, isTopLevel, defaultOpen) {
    var totalCount = countTreeEntries(treeNode);
    if (totalCount === 0) {
      return "";
    }
    var hasActive = treeContainsPath(treeNode, currentPath);
    var shouldOpen = hasActive || defaultOpen;
    var openAttr = shouldOpen ? " open" : "";
    var groupClass = isTopLevel ? "nav-group" : "nav-subgroup";
    var bodyParts = [];

    if (treeNode.indexEntry) {
      var idxActive = treeNode.indexEntry.path === currentPath;
      var idxCls = idxActive ? "nav-link active" : "nav-link";
      bodyParts.push(
        '<li><a class="' + idxCls + '" href="' + escapeHtml(rootPrefix + treeNode.indexEntry.path) + '">Overview</a></li>'
      );
    }

    treeNode.leaves.sort(function (left, right) {
      return left.path < right.path ? -1 : left.path > right.path ? 1 : 0;
    });
    for (var leafIdx = 0; leafIdx < treeNode.leaves.length; leafIdx += 1) {
      var item = treeNode.leaves[leafIdx];
      var leafActive = item.path === currentPath;
      var leafCls = leafActive ? "nav-link active" : "nav-link";
      var navLabel = item.navTitle || item.title;
      bodyParts.push(
        '<li><a class="' + leafCls + '" title="' + escapeHtml(item.title) + '" href="' + escapeHtml(rootPrefix + item.path) + '">' +
        escapeHtml(navLabel) + '</a></li>'
      );
    }

    var childKeys = Object.keys(treeNode.children).sort();
    for (var childIdx = 0; childIdx < childKeys.length; childIdx += 1) {
      bodyParts.push(
        renderTreeBranch(treeNode.children[childKeys[childIdx]], currentPath, false, false)
      );
    }

    var listHtml = bodyParts.length ? "<ul>" + bodyParts.join("") + "</ul>" : "";
    return (
      '<details class="' + groupClass + '"' + openAttr + '>' +
      '<summary>' + escapeHtml(treeNode.label) + ' <span class="count">' + totalCount + '</span></summary>' +
      listHtml +
      '</details>'
    );
  }

  function renderSidebar() {
    var sidebar = document.getElementById("sidebar");
    if (!sidebar) {
      return;
    }
    var currentPath = (document.body && document.body.getAttribute("data-current-path")) || "";
    var entries = Array.isArray(window.SOLIX_DOCS_INDEX) ? window.SOLIX_DOCS_INDEX : [];
    var sectionOrder = ["guide", "architecture", "spec", "api"];
    var roots = {};
    var homeEntry = null;

    for (var idx = 0; idx < entries.length; idx += 1) {
      var entry = entries[idx];
      if (entry.path === "index.html") {
        homeEntry = entry;
        continue;
      }
      var segments = (entry.path || "").split("/").filter(Boolean);
      if (segments.length === 0) {
        continue;
      }
      var topKey = segments[0];
      if (!roots[topKey]) {
        var topLabel = (topKey === "dependencies" || topKey === "solix_language") ? formatFolderLabel(topKey) : (entry.sectionLabel || formatFolderLabel(topKey));
        roots[topKey] = createTreeNode(topLabel);
      }
      var cursor = roots[topKey];
      for (var segIdx = 1; segIdx < segments.length - 1; segIdx += 1) {
        var folderKey = segments[segIdx];
        if (!cursor.children[folderKey]) {
          var folderLabel = (topKey === "dependencies" && segIdx === 1 && entry.sectionLabel) ? entry.sectionLabel : formatFolderLabel(folderKey);
          cursor.children[folderKey] = createTreeNode(folderLabel);
        }
        cursor = cursor.children[folderKey];
      }
      var fileName = segments[segments.length - 1];
      if (fileName === "index.html") {
        cursor.indexEntry = entry;
      } else {
        cursor.leaves.push(entry);
      }
    }

    var navHtml = [];
    if (homeEntry) {
      var homeCls = currentPath === "index.html" ? "nav-link nav-home-link active" : "nav-link nav-home-link";
      navHtml.push(
        '<a class="' + homeCls + '" href="' + escapeHtml(rootPrefix + homeEntry.path) + '">Documentation Home</a>'
      );
    }

    var extraKeys = Object.keys(roots).filter(function (key) {
      return sectionOrder.indexOf(key) === -1 && key !== "solix_language" && key !== "dependencies";
    }).sort();
    var orderedKeys = sectionOrder.concat(extraKeys);
    if (roots.solix_language) {
      orderedKeys.push("solix_language");
    }
    if (roots.dependencies) {
      orderedKeys.push("dependencies");
    }

    for (var sIdx = 0; sIdx < orderedKeys.length; sIdx += 1) {
      var sec = orderedKeys[sIdx];
      var treeRoot = roots[sec];
      if (!treeRoot) {
        continue;
      }
      var openByDefault = currentPath === "index.html" && (sec === "guide" || sec === "architecture" || sec === "dependencies");
      navHtml.push(renderTreeBranch(treeRoot, currentPath, true, openByDefault));
    }
    sidebar.innerHTML = navHtml.join("");
  }

  renderSidebar();

  if (searchInput) {
    searchInput.addEventListener("input", function () {
      runOfflineSearch(searchInput.value);
    });

    document.addEventListener("keydown", function (event) {
      if (event.key === "/" && document.activeElement !== searchInput) {
        event.preventDefault();
        searchInput.focus();
      } else if (event.key === "Escape" && resultsBox) {
        resultsBox.hidden = true;
      }
    });

    document.addEventListener("click", function (event) {
      if (resultsBox && !resultsBox.contains(event.target) && event.target !== searchInput) {
        resultsBox.hidden = true;
      }
    });

    try {
      var params = new URLSearchParams(window.location.search || "");
      var initialQuery = params.get("q") || params.get("topic") || "";
      if (initialQuery) {
        searchInput.value = initialQuery;
        runOfflineSearch(initialQuery);
      }
    } catch (urlError) {
      /* ignore */
    }
  }
})();
"""


def build_site(
    repo_root: Path,
    output_dir: Path,
    *,
    docs_dir: Path | None = None,
    version_override: str | None = None,
    extra_api_dirs: list[tuple[str, Path]] | None = None,
) -> dict[str, int | str]:
    """Builds the offline static HTML documentation portal into `output_dir`."""
    docs_root = (docs_dir or (repo_root / "docs")).resolve()
    version = version_override or read_workspace_version(repo_root)

    if output_dir.exists():
        shutil.rmtree(output_dir)
    output_dir.mkdir(parents=True, exist_ok=True)
    assets_out = output_dir / "assets"
    assets_out.mkdir(parents=True, exist_ok=True)

    sources = collect_user_doc_sources(docs_root)
    pages: list[DocPage] = []
    user_page_map: dict[Path, str] = {}

    for source_path, section in sources:
        docs_rel = source_path.relative_to(docs_root)
        out_rel = markdown_rel_to_html_rel(docs_rel)
        markdown_text = source_path.read_text(encoding="utf-8")
        title, headings = extract_title_and_headings(markdown_text, source_path.stem)
        excerpt = extract_plain_excerpt(markdown_text)
        try:
            repo_rel = source_path.relative_to(repo_root).as_posix()
        except ValueError:
            repo_rel = f"docs/{docs_rel.as_posix()}"

        page = DocPage(
            source_path=source_path.resolve(),
            repo_rel_path=repo_rel,
            out_rel_path=out_rel,
            section=section,
            title=title,
            headings=headings,
            plain_excerpt=excerpt,
            markdown_text=markdown_text,
        )
        pages.append(page)
        user_page_map[source_path.resolve()] = out_rel

    # Copy any non-markdown images/assets inside user docs dirs
    copied_static = 0
    for asset_file in sorted(docs_root.rglob("*")):
        if not asset_file.is_file() or asset_file.suffix.lower() == ".md":
            continue
        rel = asset_file.relative_to(docs_root)
        if "internals" in rel.parts:
            continue
        if rel.parts and rel.parts[0] in USER_DOC_DIRS:
            dest_file = output_dir / rel
            dest_file.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(asset_file, dest_file)
            copied_static += 1

    # Optionally integrate pre-built API doc directories (e.g., solixlib / raylib HTML from `solix doc`)
    api_files_copied = 0
    for api_name, api_src_dir in extra_api_dirs or []:
        if not api_src_dir.is_dir():
            continue
        dest_api_dir = output_dir / "api" / api_name
        shutil.copytree(api_src_dir, dest_api_dir, dirs_exist_ok=True)
        index_html = dest_api_dir / "index.html"
        if index_html.is_file():
            pages.append(
                DocPage(
                    source_path=index_html,
                    repo_rel_path=f"api/{api_name}/index.html",
                    out_rel_path=f"api/{api_name}/index.html",
                    section="api",
                    title=f"{api_name} API Reference",
                    headings=[f"{api_name} API Reference"],
                    plain_excerpt=f"Generated Solix API documentation for package {api_name}.",
                    markdown_text="",
                )
            )
        api_files_copied += sum(1 for item in dest_api_dir.rglob("*") if item.is_file())

    # Write shared CSS & JS assets
    (assets_out / "style.css").write_text(SITE_CSS, encoding="utf-8")
    (assets_out / "app.js").write_text(SITE_JS, encoding="utf-8")

    # Write offline search index (`window.SOLIX_DOCS_INDEX`) for CORS-free `file://` search
    index_payload = [
        {
            "title": page.title,
            "navTitle": shorten_sidebar_title(page.title),
            "path": page.out_rel_path,
            "section": page.section,
            "sectionLabel": SECTION_TITLES.get(page.section, page.section.title()),
            "headings": page.headings,
            "excerpt": page.plain_excerpt,
        }
        for page in sorted(pages, key=lambda item: item.out_rel_path)
    ]
    search_js = "window.SOLIX_DOCS_INDEX = " + json.dumps(index_payload, ensure_ascii=False) + ";\n"
    (assets_out / "search_index.js").write_text(search_js, encoding="utf-8")

    # Compute automatic reverse-link backlinks across documentation pages
    backlink_map = compute_backlinks(pages, user_page_map)

    # Render Markdown pages to HTML (preserve prebuilt `api/` HTML pages untouched)
    rendered_count = 0
    for page in pages:
        if page.section == "api":
            continue
        out_path = output_dir / page.out_rel_path
        out_path.parent.mkdir(parents=True, exist_ok=True)
        rendered = build_page_html(
            page,
            version,
            user_page_map,
            docs_root,
            repo_root,
            backlinks=backlink_map.get(page.out_rel_path),
        )
        out_path.write_text(rendered, encoding="utf-8")
        rendered_count += 1

    # Write build manifest metadata
    meta_payload = {
        "version": version,
        "page_count": rendered_count,
        "copied_static": copied_static,
        "api_files_copied": api_files_copied,
    }
    (output_dir / "manifest.json").write_text(
        json.dumps(meta_payload, indent=2) + "\n",
        encoding="utf-8",
    )

    return meta_payload


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    """Parses CLI arguments for the static documentation portal generator."""
    parser = argparse.ArgumentParser(
        description="Build offline static HTML documentation portal for `solix wiki`."
    )
    parser.add_argument(
        "--docs-dir",
        type=Path,
        default=None,
        help="Path to docs directory [default: <repo>/docs]",
    )
    parser.add_argument(
        "--output",
        type=Path,
        default=None,
        help="Output static site directory [default: <repo>/crates/solix-toolchain/assets/docs]",
    )
    parser.add_argument(
        "--version",
        type=str,
        default=None,
        help="Override Solix version string baked into HTML header",
    )
    parser.add_argument(
        "--api-dir",
        action="append",
        default=[],
        help="Optional prebuilt API doc directory in `name=path` format (repeatable)",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    """Entry point for CLI execution."""
    args = parse_args(argv)
    repo_root = find_repo_root(Path(__file__).resolve())
    output_dir = (
        args.output
        if args.output is not None
        else repo_root / "crates" / "solix-toolchain" / "assets" / "docs"
    )
    extra_api_dirs: list[tuple[str, Path]] = []
    for raw_spec in args.api_dir:
        if "=" not in raw_spec:
            print(f"[build_docs_site] Ignoring invalid --api-dir '{raw_spec}' (expected name=path)", file=sys.stderr)
            return 2
        api_name, api_path_str = raw_spec.split("=", 1)
        extra_api_dirs.append((api_name.strip(), Path(api_path_str.strip())))

    summary = build_site(
        repo_root,
        output_dir,
        docs_dir=args.docs_dir,
        version_override=args.version,
        extra_api_dirs=extra_api_dirs,
    )
    print(
        f"[build_docs_site] Built {summary['page_count']} HTML page(s) for Solix v{summary['version']} "
        f"into '{output_dir}'."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
