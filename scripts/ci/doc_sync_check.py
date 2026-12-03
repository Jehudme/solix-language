#!/usr/bin/env python3
"""Automated Documentation Synchronization & Quality Gate Checker.

Enforces GL-0011 (no single-letter variables) and GL-0013 (Trigger Matrix sync)
by analyzing git diff against a base commit/branch.
"""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tomllib

# Subsystem Trigger Matrix (Pattern -> Required Documentation Paths)
TRIGGER_MATRIX = [
    {
        "name": "CLI Subsystem",
        "pattern": r"^crates/solix-toolchain/src/(cli|commands)/",
        "required_docs": [
            "docs/spec/toolchain/cli/",
            "docs/spec/toolchain/commands/",
            "docs/guide/02_cli_overview.md",
        ],
    },
    {
        "name": "Lexer & Tokens",
        "pattern": r"^crates/solix-compilation/src/phases/lexing/",
        "required_docs": [
            "docs/spec/compilation/pipeline/lexer.md",
            "docs/spec/language/primitives/",
            "docs/spec/compilation/diagnostics/",
        ],
    },
    {
        "name": "Parser & AST",
        "pattern": r"^crates/solix-compilation/src/phases/parser/",
        "required_docs": [
            "docs/spec/compilation/pipeline/parser.md",
            "docs/spec/language/statements/",
            "docs/spec/language/expressions/",
            "docs/spec/compilation/diagnostics/",
        ],
    },
    {
        "name": "Type Binder",
        "pattern": r"^crates/solix-compilation/src/phases/binder/",
        "required_docs": [
            "docs/spec/compilation/pipeline/binder/",
            "docs/spec/language/modifiers/",
            "docs/spec/compilation/diagnostics/",
        ],
    },
    {
        "name": "Bytecode Optimizer & Escape Analysis",
        "pattern": r"^crates/solix-compilation/src/phases/optimizer/",
        "required_docs": [
            "docs/spec/compilation/pipeline/optimizer/",
            "docs/spec/runtime/memory/arc.md",
            "docs/spec/runtime/execution/isa.md",
        ],
    },
    {
        "name": "Bytecode Emitter",
        "pattern": r"^crates/solix-compilation/src/phases/emitter/",
        "required_docs": [
            "docs/spec/compilation/pipeline/emitter/",
            "docs/spec/runtime/execution/isa.md",
        ],
    },
    {
        "name": "Register VM & Bytecode Opcodes",
        "pattern": r"^(crates/solix-runtime/src/vm/|crates/solix-common/src/bytecode/)",
        "required_docs": [
            "docs/spec/runtime/execution/",
            "docs/spec/runtime/memory/",
            "docs/spec/runtime/errors/",
        ],
    },
    {
        "name": "Native Interop & FFI",
        "pattern": r"^(crates/solix-runtime/src/native/|ffi/)",
        "required_docs": [
            "docs/spec/runtime/ffi/",
            "docs/guide/11_native_rust.md",
            "docs/guide/12_native_c.md",
        ],
    },
    {
        "name": "Standard Library",
        "pattern": r"^libraries/solixlib/src/",
        "required_docs": [
            "docs/spec/solixlib/",
        ],
    },
    {
        "name": "Project Manifest & Scaffolding",
        "pattern": r"^(crates/solix-toolchain/assets/scripts/(solix_scaffold|solix_build)\.py|crates/solix-toolchain/src/commands/new\.rs|crates/solix-common/src/project\.rs)$",
        "required_docs": [
            "docs/spec/toolchain/commands/new.md",
            "docs/spec/compilation/project_config/",
            "docs/guide/03_hello_world.md",
        ],
    },
    {
        "name": "Diagnostics & Error Codes",
        "pattern": r"^crates/(solix-common|solix-compilation|solix-runtime)/src/(diagnostics/|exceptions/errors\.rs)",
        "required_docs": [
            "docs/spec/compilation/diagnostics/",
            "docs/spec/runtime/errors/",
            "docs/spec/solixlib/errors/",
        ],
    },
    {
        "name": "VS Code Extension & Grammars",
        "pattern": r"^editors/vscode/(src/|syntaxes/|package\.json|README\.md)",
        "required_docs": [
            "docs/spec/toolchain/services/vscode/",
            "editors/vscode/README.md",
        ],
    },
    {
        "name": "LSP & Formatting Subsystem",
        "pattern": r"^(crates/solix-lsp/src/|crates/solix-toolchain/src/commands/(lsp|fmt)\.rs)",
        "required_docs": [
            "docs/spec/toolchain/commands/lsp.md",
            "docs/spec/toolchain/commands/fmt.md",
            "docs/spec/toolchain/services/lsp/protocol.md",
        ],
    },
    {
        "name": "CI Workflows & Release Governance",
        "pattern": r"^\.github/(workflows|actions)/",
        "required_docs": [
            "docs/guidelines/pr-and-release-governance.md",
            "docs/guidelines/branching-conventions.md",
            "CONTRIBUTING.md",
            "docs/spec/cicd/workflows/",
        ],
    },
    {
        "name": "Benchmarks & Telemetry",
        "pattern": r"^scripts/bench/.*\.py$",
        "required_docs": [
            "docs/spec/cicd/benchmarks/",
        ],
    },
    {
        "name": "Governance & Offline Docs Scripts",
        "pattern": r"^scripts/(ci|docs|release)/.*\.py$",
        "required_docs": [
            "docs/guidelines/pr-and-release-governance.md",
            "docs/guidelines/documentation-update-protocol.md",
            "docs/guidelines/authoring-docs.md",
            "CONTRIBUTING.md",
            "docs/spec/toolchain/commands/wiki.md",
            "docs/spec/cicd/verification/",
            "docs/spec/cicd/publishing/",
        ],
    },
]

# Regex for detecting single-letter variable declarations in Solix/Rust code blocks
SINGLE_LETTER_VAR_REGEX = re.compile(
    r"\b(int32|int64|float32|float64|bool|string|let|var|mut)\s+([a-zA-Z])\s*[:=;,)]"
)

_LOCKFILE_NAMES = {"Cargo.lock", "package-lock.json", "yarn.lock", "pnpm-lock.yaml"}
_NPM_DEP_KEYS = {
    "dependencies",
    "devDependencies",
    "peerDependencies",
    "optionalDependencies",
    "overrides",
    "resolutions",
}
_CARGO_DEP_KEYS = {"dependencies", "dev-dependencies", "build-dependencies"}
_ACTION_USES_LINE_RE = re.compile(
    r"^\s*uses:\s*([A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+(?:/[A-Za-z0-9_.-]+)?)@[0-9a-fA-F]{40}(?:\s+#.*)?$"
)


def _strip_cargo_dependencies(parsed_toml: dict) -> dict:
    """Returns a copy of parsed Cargo.toml data without dependency specifier tables."""
    stripped = {
        key: value
        for key, value in parsed_toml.items()
        if key not in _CARGO_DEP_KEYS
    }
    workspace_table = stripped.get("workspace")
    if isinstance(workspace_table, dict) and "dependencies" in workspace_table:
        stripped["workspace"] = {
            key: value for key, value in workspace_table.items() if key != "dependencies"
        }
    target_table = stripped.get("target")
    if isinstance(target_table, dict):
        cleaned_targets = {}
        for cfg_key, cfg_value in target_table.items():
            if isinstance(cfg_value, dict):
                cleaned_targets[cfg_key] = {
                    key: value
                    for key, value in cfg_value.items()
                    if key not in _CARGO_DEP_KEYS
                }
            else:
                cleaned_targets[cfg_key] = cfg_value
        stripped["target"] = cleaned_targets
    return stripped


def is_pure_dependency_bump_diff(
    file_path: str,
    old_content: str | None = None,
    new_content: str | None = None,
    unified_diff: str = "",
) -> bool:
    """Returns True when a modified file contains strictly dependency/action version bumps."""
    normalized_path = file_path.replace("\\", "/")
    if Path(normalized_path).name in _LOCKFILE_NAMES:
        return True

    if normalized_path == "package.json" or normalized_path.endswith("/package.json"):
        if old_content is None or new_content is None:
            return False
        try:
            old_json = json.loads(old_content)
            new_json = json.loads(new_content)
        except json.JSONDecodeError:
            return False
        if not isinstance(old_json, dict) or not isinstance(new_json, dict):
            return False
        old_non_dep = {key: val for key, val in old_json.items() if key not in _NPM_DEP_KEYS}
        new_non_dep = {key: val for key, val in new_json.items() if key not in _NPM_DEP_KEYS}
        return old_non_dep == new_non_dep

    if normalized_path == "Cargo.toml" or normalized_path.endswith("/Cargo.toml"):
        if old_content is None or new_content is None:
            return False
        try:
            old_toml = tomllib.loads(old_content)
            new_toml = tomllib.loads(new_content)
        except tomllib.TOMLDecodeError:
            return False
        return _strip_cargo_dependencies(old_toml) == _strip_cargo_dependencies(new_toml)

    is_workflow_file = (
        normalized_path.startswith(".github/workflows/")
        or (normalized_path.startswith(".github/actions/") and normalized_path.endswith((".yml", ".yaml")))
    )
    if is_workflow_file and normalized_path.endswith((".yml", ".yaml")):
        removed_actions: list[str] = []
        added_actions: list[str] = []
        for raw_line in unified_diff.splitlines():
            if raw_line.startswith(("---", "+++", "@@", "diff ", "index ")):
                continue
            if raw_line.startswith("-"):
                candidate = raw_line[1:]
                if not candidate.strip():
                    continue
                match = _ACTION_USES_LINE_RE.match(candidate)
                if not match:
                    return False
                removed_actions.append(match.group(1))
            elif raw_line.startswith("+"):
                candidate = raw_line[1:]
                if not candidate.strip():
                    continue
                match = _ACTION_USES_LINE_RE.match(candidate)
                if not match:
                    return False
                added_actions.append(match.group(1))
        return bool(removed_actions) and sorted(removed_actions) == sorted(added_actions)

    return False


def _resolve_base_revision(base_ref: str | None) -> str:
    """Resolves the comparison revision corresponding to git diff <base>...HEAD."""
    if not base_ref or set(base_ref) == {"0"}:
        return "HEAD~1"
    clean_ref = base_ref.split("...", 1)[0]
    try:
        merge_base = subprocess.run(
            ["git", "merge-base", clean_ref, "HEAD"],
            capture_output=True,
            text=True,
            check=True,
        )
        resolved = merge_base.stdout.strip()
        if resolved:
            return resolved
    except subprocess.CalledProcessError:
        pass
    return clean_ref


def _read_git_blob(revision: str, file_path: str) -> str | None:
    """Reads file contents at a git revision, returning None if unavailable."""
    try:
        result = subprocess.run(
            ["git", "show", f"{revision}:{file_path}"],
            capture_output=True,
            text=True,
            check=True,
        )
        return result.stdout
    except subprocess.CalledProcessError:
        return None


def _read_git_file_diff(base_revision: str, file_path: str) -> str:
    """Reads the unified git diff for a single file against HEAD or working tree."""
    for diff_args in (
        ["git", "diff", base_revision, "HEAD", "--", file_path],
        ["git", "diff", base_revision, "--", file_path],
    ):
        try:
            result = subprocess.run(diff_args, capture_output=True, text=True, check=True)
            if result.stdout.strip():
                return result.stdout
        except subprocess.CalledProcessError:
            continue
    return ""


def filter_non_dependency_files(
    modified_files: list[str],
    base_ref: str | None,
    repo_root: Path,
) -> list[str]:
    """Filters out files whose diffs consist strictly of dependency/action version bumps."""
    base_revision = _resolve_base_revision(base_ref)
    kept_files: list[str] = []
    for file_path in modified_files:
        old_content = _read_git_blob(base_revision, file_path)
        current_file = repo_root / file_path
        new_content = (
            current_file.read_text(encoding="utf-8")
            if current_file.is_file()
            else None
        )
        unified_diff = _read_git_file_diff(base_revision, file_path)
        if is_pure_dependency_bump_diff(file_path, old_content, new_content, unified_diff):
            continue
        kept_files.append(file_path)
    return kept_files


def get_git_diff_files(base_ref: str | None) -> list[str]:
    """Retrieves the list of modified files relative to the base ref or working tree."""
    if base_ref and set(base_ref) == {"0"}:
        base_ref = "HEAD~1"
    cmd = ["git", "diff", "--name-only"]
    if base_ref:
        cmd.append(f"{base_ref}...HEAD" if "..." not in base_ref else base_ref)
    
    try:
        result = subprocess.run(cmd, capture_output=True, text=True, check=True)
        files = [line.strip() for line in result.stdout.splitlines() if line.strip()]
        if not files and base_ref:
            # Fall back to direct diff against base_ref
            fallback_cmd = ["git", "diff", "--name-only", base_ref]
            fb_result = subprocess.run(fallback_cmd, capture_output=True, text=True, check=True)
            files = [line.strip() for line in fb_result.stdout.splitlines() if line.strip()]
        return files
    except subprocess.CalledProcessError:
        # Fall back to status if base_ref fails (e.g. shallow clone or initial repo)
        status_result = subprocess.run(
            ["git", "status", "--porcelain"], capture_output=True, text=True, check=True
        )
        files = []
        for line in status_result.stdout.splitlines():
            if len(line) > 3:
                files.append(line[3:].strip())
        return files


def check_trigger_matrix(modified_files: list[str]) -> list[str]:
    """Validates that modified code files have matching documentation changes."""
    violations = []
    
    for rule in TRIGGER_MATRIX:
        pattern = re.compile(rule["pattern"])
        matching_code_files = [f for f in modified_files if pattern.search(f)]
        
        if not matching_code_files:
            continue
            
        # Check if any required documentation path was also modified
        doc_updated = False
        for req in rule["required_docs"]:
            for modified in modified_files:
                if modified.startswith(req) or modified == req:
                    doc_updated = True
                    break
            if doc_updated:
                break
                
        if not doc_updated:
            violations.append(
                f"Subsystem '{rule['name']}' modified in: {', '.join(matching_code_files[:3])}\n"
                f"  Missing required documentation update in at least one of: {', '.join(rule['required_docs'])}"
            )
            
    return violations


def check_single_letter_variables(doc_files: list[Path]) -> list[str]:
    """Inspects markdown files for single-letter variable declarations in code blocks."""
    violations = []
    
    for doc_path in doc_files:
        if not doc_path.exists() or not doc_path.is_file():
            continue
            
        content = doc_path.read_text(encoding="utf-8")
        in_code_block = False
        code_lang = ""
        
        is_counter_example = False
        for line_number, line in enumerate(content.splitlines(), start=1):
            stripped = line.strip()
            if stripped.startswith("```"):
                if in_code_block:
                    in_code_block = False
                    code_lang = ""
                    is_counter_example = False
                else:
                    in_code_block = True
                    code_lang = stripped[3:].strip().lower()
                continue
                
            if in_code_block and code_lang in ("solix", "rust", ""):
                if "// FLAWED" in line or "// BAD" in line or "// Anti-Pattern" in line:
                    is_counter_example = True
                    continue
                if is_counter_example:
                    continue

                match = SINGLE_LETTER_VAR_REGEX.search(line)
                if match:
                    var_name = match.group(2)
                    violations.append(
                        f"{doc_path}:{line_number}: Single-letter variable '{var_name}' prohibited by GL-0011: '{line.strip()}'"
                    )
                    
    return violations


def main():
    parser = argparse.ArgumentParser(description="Solix Documentation Synchronization & Quality Gate")
    parser.add_argument("--base", default=None, help="Base git commit or branch to compare against (e.g. main)")
    parser.add_argument("--all-docs", action="store_true", help="Audit all documentation files for GL-0011")
    args = parser.parse_args()

    repo_root = Path(__file__).resolve().parent.parent.parent
    os.chdir(repo_root)

    print("=== Solix Documentation Synchronization & Quality Gate ===")
    
    modified_files = get_git_diff_files(args.base)
    print(f"Discovered {len(modified_files)} modified file(s).")
    substantive_files = filter_non_dependency_files(modified_files, args.base, repo_root)
    skipped_dep_count = len(modified_files) - len(substantive_files)
    if skipped_dep_count:
        print(f"Exempted {skipped_dep_count} pure dependency/action bump file(s) from Trigger Matrix.")

    # 1. Check Trigger Matrix
    trigger_violations = check_trigger_matrix(substantive_files)
    if trigger_violations:
        print("\n[FAIL] Trigger Matrix Violations (Documentation Drift Detected):")
        for violation in trigger_violations:
            print(f"  - {violation}")
    else:
        print("[PASS] Trigger Matrix Check: All modified code subsystems have synchronized documentation.")

    # 2. Check GL-0011 Single-Letter Variables
    if args.all_docs:
        docs_to_check = list((repo_root / "docs").rglob("*.md"))
    else:
        docs_to_check = [
            repo_root / f for f in modified_files if f.startswith("docs/") and f.endswith(".md")
        ]
        
    print(f"Auditing {len(docs_to_check)} markdown file(s) for GL-0011 compliance...")
    gl0011_violations = check_single_letter_variables(docs_to_check)
    
    if gl0011_violations:
        print("\n[FAIL] GL-0011 Single-Letter Variable Violations:")
        for violation in gl0011_violations:
            print(f"  - {violation}")
    else:
        print("[PASS] GL-0011 Check: Zero single-letter variables found.")

    if trigger_violations or gl0011_violations:
        print("\nAudit FAILED.")
        sys.exit(1)
    else:
        print("\nAudit PASSED successfully.")
        sys.exit(0)


if __name__ == "__main__":
    main()
