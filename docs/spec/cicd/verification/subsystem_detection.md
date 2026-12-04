# Changed Subsystem Detector (`detect_changed_subsystems.py`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/ci/detect_changed_subsystems.py`](../../../../scripts/ci/detect_changed_subsystems.py) |
| **Last Verified** | `2026-12-03` |

## Summary

The Changed Subsystem Detector ([`scripts/ci/detect_changed_subsystems.py`](../../../../scripts/ci/detect_changed_subsystems.py)) is the path-gating front door for Solix's [CI Workflow](../workflows/ci.md). It inspects the set of files modified in a pull request or branch run and classifies them into coarse subsystem flags—`has_crates`, `has_libraries`, `has_vscode`, `has_docs`, `benchmarks_needed`, and `docs_only`—so downstream workflow jobs can skip expensive Rust compilation, standard library testing, VS Code packaging, and benchmark comparisons when a change only touches documentation.

By default, the detector compares `HEAD` against `origin/dev` via `git diff --name-only`, falling back cleanly when a three-dot diff is unavailable or accepting an explicit JSON file list via `--files-json`. When no changed files are detected (such as on scheduled runs or manual `workflow_dispatch` invocations), it fails open by enabling every build and test flag (`has_crates: True`, `has_libraries: True`, `has_vscode: True`, `has_docs: True`, `benchmarks_needed: True`, `docs_only: False`), ensuring manual or nightly runs always exercise the full suite.

> [!NOTE]
> While `detect_changed_subsystems.py` controls *which* CI jobs execute, documentation-to-code synchronization is enforced independently by the [Code-to-Doc Sync & `GL-0011` Gate](doc_sync_gate.md), and sensitive-path labeling is handled by the [Non-Blocking CODEOWNERS Risk Auditor](pr_risk_audit.md).

## CLI Interface and Input Resolution

The script accepts three optional command-line flags and always exits `0` after emitting its summary to stdout, an optional JSON artifact, and GitHub Actions step outputs:

```bash
# Detect changed subsystems against origin/dev and save JSON output
python3 scripts/ci/detect_changed_subsystems.py \
  --base origin/dev \
  --output-json /tmp/subsystems.json
```

```text
[detect_subsystems] Subsystem Change Detection:
  has_crates: False
  has_libraries: False
  has_vscode: False
  has_docs: True
  benchmarks_needed: False
  docs_only: True
  changed_files_count: 3
```

| Flag | Default | Behavior |
| :--- | :--- | :--- |
| `--base` | `origin/dev` | Base git reference used for `git diff --name-only <base>...HEAD`, falling back to `git diff --name-only <base>` if the three-dot merge-base diff fails. |
| `--files-json` | `None` | Path to a JSON file containing either a list of relative path strings or a list of objects with a `"filename"` key (matching GitHub REST PR file payloads). |
| `--output-json` | `None` | Optional filesystem path where the computed summary dictionary is written as formatted JSON. |

If `--files-json` points to an existing file and yields a non-empty list, git diff discovery is skipped; otherwise, `get_changed_files_git` queries git. Whenever the `GITHUB_OUTPUT` environment variable is set, every key-value pair in the summary dictionary is appended in `key=value` format with lowercase booleans (`true`/`false`) for direct consumption by workflow `if:` expressions.

## Subsystem Classification Rules

The function `analyze_changed_subsystems` evaluates path prefixes and extensions to determine which subsystems are dirty:

| Output Key | Triggering Paths | Notes |
| :--- | :--- | :--- |
| `has_crates` | `crates/`, `Cargo.toml`, `Cargo.lock`, `ffi/`, or `has_other_code` | Also enabled when `scripts/` or `.github/` changes (`has_other_code`). |
| `has_libraries` | `libraries/`, or `has_other_code` | Triggers standard library verification in [library_test_runner.md](library_test_runner.md). |
| `has_vscode` | `editors/vscode/`, or `has_other_code` | Triggers VS Code extension build and lint checks. |
| `has_docs` | `docs/`, `*.md`, or `.github/ISSUE_TEMPLATE/` | Indicates documentation or issue-template modifications. |
| `benchmarks_needed` | `crates/`, `Cargo.toml`, `Cargo.lock`, or `ffi/` | Strictly requires Rust/FFI source or Cargo manifest changes; `scripts/` or `.github/` alone do not set `benchmarks_needed`. |
| `docs_only` | `has_docs` is `True` and none of `has_crates`, `has_libraries`, `has_vscode`, or `has_other_code` are `True` | Allows documentation-only PRs to run doc gates without full Rust/library/VS Code builds. |
| `changed_files_count` | Count of discovered changed files | `0` when fallback full-build mode is triggered. |

Notice the intentional distinction between `has_crates` and `benchmarks_needed`: modifying `scripts/` or `.github/` sets `has_other_code` to `True`, which activates `has_crates`, `has_libraries`, and `has_vscode` so CI scripts and workflows are tested against all codebases, whereas `benchmarks_needed` remains `False` unless `crates/`, `Cargo.toml`, `Cargo.lock`, or `ffi/` actually changed.

> [!IMPORTANT]
> Because `.github/` sets `has_other_code`, changes to workflows or Dependabot configuration are never treated as `docs_only`, ensuring CI pipeline edits always trigger full code verification.

---

## References

### Uses / Redirects To
- [Verification Index](README.md) — Parent verification category overview indexing all CI gates.
- [Code-to-Doc Sync & `GL-0011` Gate](doc_sync_gate.md) — Companion diff-inspection gate that validates `GL-0013` Trigger Matrix synchronization rather than job skipping.
- [Non-Blocking CODEOWNERS Risk Auditor](pr_risk_audit.md) — Companion diff-inspection script that classifies sensitive paths and applies the `sensitive` label.
- [Standard Library Test Runner](library_test_runner.md) — Downstream library test gate triggered when `has_libraries` is `true`.

### Used By / Referenced From
- [Verification Index](README.md) — Lists the subsystem detector as the initial path-gating stage of CI verification.
- [CI Workflow](../workflows/ci.md) — Consumes `GITHUB_OUTPUT` flags from this script to gate Rust, library, VS Code, and benchmark jobs.
