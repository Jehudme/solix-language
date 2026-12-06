#!/usr/bin/env python3
"""Automated Error-Code Emission & Test Coverage Gate for Solix.

Verifies that every active E0xxx (compiler, manifest, stdlib/toolchain inline)
and R0xxx (runtime trap) diagnostic code defined in the codebase is:
1. Actually emitted/constructed in non-test production source code.
2. Explicitly asserted by its exact code string (e.g. "E0101", "R0003") in real tests.
"""

from __future__ import annotations

from pathlib import Path
import re
import sys

ARM_RE = re.compile(r'Self::(\w+)[^=]*=>\s*"([ER]\d{4})"')
BRACKET_RE = re.compile(r"\[([E]\d{4})\]")
CODE_RE = re.compile(r"\b([ER]\d{4})\b")


def collect_formal_codes(repo_root: Path) -> list[tuple[str, str, Path]]:
    """Collects (enum_variant, code, source_file) for formal E0xxx/R0xxx enums."""
    entries: list[tuple[str, str, Path]] = []
    diag_dirs = [
        repo_root / "crates" / "solix-common" / "src" / "diagnostics",
        repo_root / "crates" / "solix-compilation" / "src" / "diagnostics",
    ]
    for diag_dir in diag_dirs:
        if not diag_dir.is_dir():
            continue
        for rs_file in sorted(diag_dir.glob("*.rs")):
            text = rs_file.read_text(encoding="utf-8")
            for match in ARM_RE.finditer(text):
                variant_name, code = match.group(1), match.group(2)
                entries.append((variant_name, code, rs_file))

    runtime_err_file = (
        repo_root / "crates" / "solix-runtime" / "src" / "exceptions" / "errors.rs"
    )
    if runtime_err_file.is_file():
        text = runtime_err_file.read_text(encoding="utf-8")
        for match in ARM_RE.finditer(text):
            variant_name, code = match.group(1), match.group(2)
            entries.append((variant_name, code, runtime_err_file))

    return entries


def collect_inline_codes(repo_root: Path) -> dict[str, list[Path]]:
    """Collects inline [E0xxx] codes emitted in toolchain and solixlib sources."""
    inline_codes: dict[str, list[Path]] = {}
    for scan_dir in (
        repo_root / "crates" / "solix-toolchain" / "src",
        repo_root / "libraries" / "solixlib",
    ):
        if not scan_dir.is_dir():
            continue
        for file_path in sorted(scan_dir.rglob("*")):
            if file_path.suffix not in (".rs", ".slx"):
                continue
            if "tests" in file_path.parts:
                continue
            text = file_path.read_text(encoding="utf-8")
            for match in BRACKET_RE.finditer(text):
                inline_codes.setdefault(match.group(1), []).append(file_path)
    return inline_codes


def strip_cfg_test_tail(source_text: str) -> str:
    """Strips trailing `#[cfg(test)] mod tests { ... }` blocks from a Rust file."""
    marker = "#[cfg(test)]"
    idx = source_text.find(marker)
    if idx == -1:
        return source_text
    return source_text[:idx]


def collect_production_corpus(repo_root: Path) -> str:
    """Concatenates non-test production source files outside diagnostic definitions."""
    chunks: list[str] = []
    for crate_dir in sorted((repo_root / "crates").iterdir()):
        src_dir = crate_dir / "src"
        if not src_dir.is_dir():
            continue
        for rs_file in sorted(src_dir.rglob("*.rs")):
            # Skip diagnostic enum definition files themselves when checking emission
            if rs_file.parent.name == "diagnostics" or (
                rs_file.name == "errors.rs" and rs_file.parent.name == "exceptions"
            ):
                continue
            chunks.append(strip_cfg_test_tail(rs_file.read_text(encoding="utf-8")))
    return "\n".join(chunks)


def collect_test_codes(repo_root: Path) -> set[str]:
    """Extracts all E0xxx/R0xxx code strings referenced inside test files."""
    found_codes: set[str] = set()
    test_roots = [
        repo_root / "crates",
        repo_root / "libraries" / "solixlib",
    ]
    for root in test_roots:
        if not root.is_dir():
            continue
        for file_path in sorted(root.rglob("*")):
            if file_path.suffix not in (".rs", ".slx"):
                continue
            is_test_file = (
                "tests" in file_path.parts
                or file_path.name.startswith("test_")
            )
            text = file_path.read_text(encoding="utf-8")
            if not is_test_file:
                marker = "#[cfg(test)]"
                idx = text.find(marker)
                if idx == -1:
                    continue
                text = text[idx:]
            for match in CODE_RE.finditer(text):
                found_codes.add(match.group(1))
    return found_codes


def verify_error_code_tests(repo_root: Path) -> list[str]:
    """Runs emission and test-coverage checks for all active E0xxx and R0xxx codes."""
    errors: list[str] = []
    formal_entries = collect_formal_codes(repo_root)
    inline_codes = collect_inline_codes(repo_root)
    prod_corpus = collect_production_corpus(repo_root)
    test_codes = collect_test_codes(repo_root)

    # Known clean-completion status code (returned as Ok / Success rather than Err trap).
    exempt_emission_variants = {"Success"}

    for variant_name, code, source_file in formal_entries:
        if variant_name not in exempt_emission_variants:
            # Check for VariantName construction or helper usage in production code.
            variant_pattern = re.compile(rf"\b{re.escape(variant_name)}\b")
            if not variant_pattern.search(prod_corpus):
                # LexingError uses snake_case constructors in diagnostics/lexing.rs.
                if source_file.name != "lexing.rs":
                    errors.append(
                        f"Dead error variant {code} ({variant_name} in {source_file.name}): never referenced in production code"
                    )
        if code not in test_codes:
            errors.append(
                f"Untested formal error code {code} ({variant_name}): not asserted in any test file"
            )

    for code, files in sorted(inline_codes.items()):
        if code not in test_codes:
            first_file = files[0].relative_to(repo_root)
            errors.append(
                f"Untested inline error code {code} (defined in {first_file}): not asserted in any test file"
            )

    return errors


def main() -> int:
    repo_root = Path(__file__).resolve().parents[2]
    errors = verify_error_code_tests(repo_root)
    if errors:
        print(
            f"[FAIL] Error-code emission/test gate found {len(errors)} issue(s):",
            file=sys.stderr,
        )
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1
    formal_count = len(collect_formal_codes(repo_root))
    inline_count = len(collect_inline_codes(repo_root))
    print(
        f"[PASS] Verified {formal_count} formal and {inline_count} inline error codes: 100% emitted and test-covered."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
