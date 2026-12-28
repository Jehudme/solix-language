#!/usr/bin/env python3
"""Verify fenced Solix code examples across docs/guide/ and docs/spec/.

Scans Markdown files for ```solix fenced code blocks and checks complete
program examples with `solix compile source --check` (or `solix check`).
Fragments without a `class Main` entrypoint are skipped unless marked
explicitly. Opt-out fence tags supported:
  - ```solix,no_check
  - ```solix,compile_fail
  - ```solix,ignore
  - ```solix,fragment
"""

from __future__ import annotations

import argparse
import dataclasses
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
from typing import Iterable, List, Optional, Sequence

FENCE_OPEN_RE = re.compile(r"^([ \t]*)```([^\s`]*)(?:\s+(.*))?$")
OPT_OUT_TAGS = frozenset({"no_check", "compile_fail", "ignore", "fragment"})


@dataclasses.dataclass(frozen=True)
class CodeBlock:
    path: pathlib.Path
    line_number: int
    info: str
    code: str

    @property
    def tags(self) -> set[str]:
        parts = re.split(r"[,;\s]+", self.info.strip().lower())
        return {part for part in parts if part}

    @property
    def is_solix(self) -> bool:
        return "solix" in self.tags

    @property
    def is_opt_out(self) -> bool:
        return bool(self.tags & OPT_OUT_TAGS)

    @property
    def is_full_program(self) -> bool:
        has_package = bool(re.search(r"^\s*package\s+[A-Za-z_]", self.code, re.M))
        has_main = bool(re.search(r"\bstatic\s+int32\s+main\s*\(", self.code))
        return has_package and has_main


def extract_solix_blocks(markdown_text: str, path: pathlib.Path) -> List[CodeBlock]:
    """Extract all ```solix fenced code blocks from a Markdown document."""
    blocks: List[CodeBlock] = []
    lines = markdown_text.splitlines()
    index = 0
    while index < len(lines):
        match = FENCE_OPEN_RE.match(lines[index])
        if not match:
            index += 1
            continue
        indent = match.group(1)
        info = (match.group(2) or "") + (" " + match.group(3) if match.group(3) else "")
        start_line = index + 1
        code_lines: List[str] = []
        index += 1
        close_re = re.compile(rf"^{re.escape(indent)}```\s*$")
        while index < len(lines) and not close_re.match(lines[index]):
            code_lines.append(lines[index])
            index += 1
        block = CodeBlock(
            path=path,
            line_number=start_line,
            info=info.strip(),
            code="\n".join(code_lines) + "\n",
        )
        if block.is_solix:
            blocks.append(block)
        index += 1
    return blocks


def iter_markdown_files(roots: Iterable[pathlib.Path]) -> List[pathlib.Path]:
    files: List[pathlib.Path] = []
    for root in roots:
        if root.is_file() and root.suffix == ".md":
            files.append(root)
        elif root.is_dir():
            files.extend(sorted(root.rglob("*.md")))
    return files


def detect_solix_dep() -> Optional[str]:
    """Return the latest locally installed solix-release@<ver> dependency spec."""
    pkg_root = pathlib.Path.home() / ".solix" / "packages"
    if not pkg_root.is_dir():
        return None
    versions: List[tuple[tuple[int, ...], str]] = []
    for entry in pkg_root.iterdir():
        if not entry.is_dir():
            continue
        match = re.match(r"^solix-release@(\d+(?:\.\d+)*)$", entry.name)
        if match:
            ver = match.group(1)
            versions.append((tuple(int(part) for part in ver.split(".")), ver))
    if not versions:
        return None
    versions.sort()
    return f"solix@{versions[-1][1]}"


def check_block(
    block: CodeBlock,
    solix_bin: str,
    solix_dep: Optional[str] = None,
) -> Optional[str]:
    """Compile-check a single Solix code block; return error text on failure."""
    with tempfile.TemporaryDirectory(prefix="solix_doc_example_") as tmp_dir:
        source_file = pathlib.Path(tmp_dir) / "example.slx"
        source_file.write_text(block.code, encoding="utf-8")
        cmd = [solix_bin, "compile", "source", str(source_file), "--check"]
        if solix_dep and "import solix." in block.code:
            cmd.extend(["--deps", solix_dep])
        result = subprocess.run(
            cmd,
            capture_output=True,
            text=True,
            timeout=30,
        )
        if result.returncode != 0:
            output = (result.stderr or result.stdout).strip()
            return output or f"exit status {result.returncode}"
    return None


def verify_examples(
    roots: Sequence[pathlib.Path],
    solix_bin: str,
    check_fragments: bool = False,
) -> tuple[int, int, List[tuple[CodeBlock, str]]]:
    checked = 0
    skipped = 0
    failures: List[tuple[CodeBlock, str]] = []
    solix_dep = detect_solix_dep()
    for md_path in iter_markdown_files(roots):
        text = md_path.read_text(encoding="utf-8")
        for block in extract_solix_blocks(text, md_path):
            if block.is_opt_out or (not check_fragments and not block.is_full_program):
                skipped += 1
                continue
            checked += 1
            error = check_block(block, solix_bin, solix_dep=solix_dep)
            if error is not None:
                failures.append((block, error))
    return checked, skipped, failures


def main(argv: Optional[Sequence[str]] = None) -> int:
    parser = argparse.ArgumentParser(description="Verify Solix doc examples.")
    parser.add_argument(
        "paths",
        nargs="*",
        default=["docs/guide", "docs/spec"],
        help="Markdown files or directories to scan.",
    )
    parser.add_argument(
        "--solix-bin",
        default="solix",
        help="Path to the solix CLI binary.",
    )
    parser.add_argument(
        "--check-fragments",
        action="store_true",
        help="Also attempt to compile-check non-entrypoint snippets.",
    )
    args = parser.parse_args(argv)

    solix_bin = shutil.which(args.solix_bin) or args.solix_bin
    if not pathlib.Path(solix_bin).exists() and shutil.which(solix_bin) is None:
        print(f"[SKIP] solix binary not found: {args.solix_bin}")
        return 0

    roots = [pathlib.Path(item) for item in args.paths]
    checked, skipped, failures = verify_examples(
        roots=roots,
        solix_bin=solix_bin,
        check_fragments=args.check_fragments,
    )
    if failures:
        print(
            f"[FAIL] Doc example verification failed: "
            f"{len(failures)} error(s), {checked} checked, {skipped} skipped."
        )
        for block, error in failures:
            print(f"  - {block.path}:{block.line_number}:\n{error}\n")
        return 1

    print(
        f"[PASS] Verified {checked} Solix doc example(s) "
        f"({skipped} fragment/opt-out block(s) skipped)."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
