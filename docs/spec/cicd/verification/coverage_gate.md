# Code Coverage Floor & Summary (`render_coverage_summary.py`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/ci/render_coverage_summary.py`](../../../../scripts/ci/render_coverage_summary.py) |
| **Last Verified** | `2026-12-03` |

## Summary

The code coverage gate transforms raw `cargo-llvm-cov --summary-only` workspace telemetry into structured, human-readable GitHub Flavored Markdown reports and machine-readable JSON summaries for pull requests and branch pushes. Rather than exposing an undifferentiated wall of per-file percentages, [`render_coverage_summary.py`](../../../../scripts/ci/render_coverage_summary.py) aggregates line and function execution counts by repository crate and FFI boundary so reviewers can immediately see how each architectural subsystem contributes to overall test coverage.

Mechanically, the renderer parses each line of the `llvm-cov` summary table, classifies source files into canonical workspace subsystems, computes per-subsystem line and function coverage percentages, and evaluates the workspace total against a configurable minimum coverage floor defaulting to `55.0%`. When invoked for pull requests with a base-branch coverage report and a changed-files list, it also computes per-subsystem coverage deltas against `dev` and stamps the output with the sticky comment marker `<!-- solix-pr-coverage -->` so downstream workflow automation can update a single pull request comment in place.

> [!NOTE]
> For the workflow orchestration that invokes `cargo llvm-cov`, uploads base-branch artifacts, and posts or updates pull request discussion comments, see [CI Workflow](../workflows/ci.md) and [PR Discussion Sync Workflow](../workflows/pr_discussion_sync.md).

This gate enforces a deterministic quality floor across the compiler, runtime, toolchain, LSP/DAP daemons, and native FFI crates while keeping pull request feedback focused on the subsystems actually touched by a change. By decoupling raw coverage collection from Markdown rendering and JSON emission, the same formatter serves both interactive GitHub Step Summaries and automated pull request synchronization without duplicating parsing logic.

## Subsystem Classification and Summary Parsing

Every file entry emitted by `cargo llvm-cov --summary-only` is mapped to a subsystem bucket by `classify_subsystem` based on its normalized repository path prefix. Core Rust crates map directly to their crate directories (`crates/solix-common`, `crates/solix-compilation`, `crates/solix-runtime`, `crates/solix-toolchain`, `crates/solix-lsp`, `crates/solix-dap`, and `crates/solix-tests`), while native bridge code is partitioned between `ffi/rust` and general `ffi` paths. Any path outside those prefixes falls into `workspace-other` for aggregate accounting while being excluded from modified-subsystem pull request delta tables by `extract_changed_subsystems`.

During parsing, `parse_coverage_summary` skips blank lines, separator rules, and the `Filename` table header, requiring at least thirteen whitespace-delimited tokens per data row so multi-word or padded paths remain aligned with trailing numeric columns. From the trailing twelve columns, the parser extracts total and missed function counts (`tokens[-9]` and `tokens[-8]`) alongside total and missed line counts (`tokens[-6]` and `tokens[-5]`). When the leading item name is `TOTAL`, it records the authoritative workspace-wide line and function percentages (`tokens[-4]` and `tokens[-7]`) and derived executed counts; all other rows accumulate into their respective subsystem totals.

> [!IMPORTANT]
> Subsystem percentages are computed from summed line and function counts rather than unweighted averages of per-file percentages. When a subsystem reports zero total lines or zero total functions, `compute_subsystem_percentages` returns `100.0%` to avoid division-by-zero errors on header-only or empty buckets.

## Minimum Coverage Floor and Pull Request Deltas

The `render_markdown_coverage_report` formatter evaluates the workspace-wide `line_coverage_percentage` against `minimum_coverage_floor`, which defaults to `55.0` and can be overridden via `--minimum-coverage-floor`. If the workspace line coverage meets or exceeds the floor, the gate status is marked `PASSED` inside a `> [!NOTE]` callout; if it falls below the floor, the gate status is marked `FAILED` inside a `> [!CAUTION]` callout. Individual subsystems in the full breakdown table are likewise annotated as `PASS` or `WARN` against the same threshold so low-coverage crates remain visible even when the workspace average passes.

When `--base-input` supplies a reference `llvm-cov` text summary or previously emitted JSON telemetry file, the renderer calculates the overall workspace delta against `dev` and formats it with an explicit `+` or `-` sign to two decimal places. Enabling `--pr-mode` or passing `--changed-files` (comma- or newline-separated repository paths) activates the `Modified Subsystems Coverage & Delta` section. Each modified subsystem compares its current line coverage against its base line coverage and classifies the change as `IMPROVED` when the delta exceeds `+0.05%`, `REGRESSED` when it drops below `-0.05%`, or `UNCHANGED` within that band. If no core crate or FFI subsystem appears in the changed files list, the report explicitly notes that no core Rust crate subsystems were modified.

> [!TIP]
> Passing `--json-output` on branch builds produces a compact JSON snapshot of both `subsystems` and `total` metrics that can be cached as an artifact and fed directly into `--base-input` on subsequent pull request runs without re-parsing raw text.

## CLI Invocation, Outputs, and Failure Handling

Command-line execution requires `--input` pointing to the raw `cargo llvm-cov --summary-only` text file and exits with status `1` if that file does not exist on disk. Parent directories for `--output` and `--json-output` are created automatically.

```bash
# Collect summary locally and render Markdown + JSON telemetry
cargo llvm-cov --workspace --all-targets \
  --ignore-filename-regex '(/rustc/|/tests/)' \
  --fail-under-lines 55 --summary-only | tee /tmp/coverage_summary.txt

python3 scripts/ci/render_coverage_summary.py \
  --input /tmp/coverage_summary.txt \
  --output /tmp/coverage.md \
  --json-output /tmp/coverage.json \
  --changed-files "crates/solix-runtime/src/vm/fast.rs" \
  --pr-mode
```

| Flag / Exit Code | Default | Behavior |
| :--- | :--- | :--- |
| `--input <path>` | Required | Raw `cargo llvm-cov --summary-only` text file; missing file exits `1`. |
| `--output <path>` | `None` | Destination path for rendered GitHub Flavored Markdown report. |
| `--json-output <path>` | `None` | Destination path for parsed JSON telemetry (`subsystems` and `total`). |
| `--base-input <path>` | `None` | Reference `llvm-cov` text or JSON file for computing coverage deltas. |
| `--changed-files <str>` | `None` | Comma- or newline-separated modified repository paths for PR delta breakdown. |
| `--pr-mode` | `false` | Focuses report on modified subsystems and base-branch deltas. |
| `--step-summary` | `false` | Appends rendered Markdown to `$GITHUB_STEP_SUMMARY` when set. |
| `--minimum-coverage-floor <float>` | `55.0` | Line coverage threshold percentage for `PASSED` / `FAILED` callout and per-crate `PASS`/`WARN` badges. |
| Exit `0` / `1` | — | Exits `0` on successful render (even if `--base-input` or `TOTAL` parsing warns); exits `1` if `--input` is missing. |

If `--base-input` cannot be read or parsed, the script prints a warning to `stderr` and continues without base deltas. If `parse_coverage_summary` cannot locate a `TOTAL` row, it emits a `> [!WARNING]` banner followed by the raw summary text in a fenced block so CI diagnostics stay intact.

## References

### Uses / Redirects To
- [Verification Index](README.md) — Indexes all verification and governance specifications, including the coverage gate.
- [CI Workflow](../workflows/ci.md) — Executes workspace `cargo llvm-cov` collection and passes summary outputs to this renderer.
- [PR Discussion Sync Workflow](../workflows/pr_discussion_sync.md) — Consumes rendered coverage artifacts and updates sticky `<!-- solix-pr-coverage -->` pull request comments.
- [Changed Subsystem Detector (`detect_changed_subsystems.py`)](subsystem_detection.md) — Determines which repository subsystems changed so pull request coverage deltas can focus on affected crates.

### Used By / Referenced From
- [Verification Index](README.md) — Lists this specification as the normative reference for `render_coverage_summary.py`.
- [Governance & Docs Unit Tests (`test_governance_and_docs.py`)](governance_tests.md) — Verifies subsystem parsing, Markdown rendering, and pull request delta classification in `CoverageSummaryRendererTests`.
- [CICD Architecture](../../../architecture/cicd.md) — Summarizes how coverage gates fit into the overall continuous integration pipeline.
