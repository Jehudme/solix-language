# Cross-Language & PR Baseline Reporting

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/bench/solix_bench.py`](../../../../scripts/bench/solix_bench.py), [`.github/workflows/ci.yml`](../../../../.github/workflows/ci.yml), [`.github/workflows/release.yml`](../../../../.github/workflows/release.yml) |
| **Last Verified** | `2026-12-03` |

## Summary

The comparison and reporting subsystem in [`scripts/bench/solix_bench.py`](../../../../scripts/bench/solix_bench.py) transforms raw JSON baselines produced by `solix_bench.py run` into regression gates, multi-release trend tables, and cross-language performance matrices. It powers both local developer comparisons and automated CI/CD telemetry across pull requests, rolling `dev` pre-releases, and production releases.

Under `solix_bench.py compare`, the tool supports two primary modes: a **2-way CI gate** (`--current` vs `--previous`, `--download-previous`, or local fallback) that evaluates per-workload execution deltas, compile-time deltas, and peak RSS deltas; and a **multi-baseline comparison** (`compare <b1> <b2> ...` or `--baselines`) that tracks latency progression across two or more labeled releases or branches side-by-side. When `--cross-language` is enabled, rendered Markdown reports also append a comparative table contrasting Solix VM (`solix_fast`) against Python 3, `luac`-precompiled Lua 5.4, LuaJIT, C (`gcc -O3`), and Java OpenJDK HotSpot.

In GitHub Actions, [CI Workflow](../workflows/ci.md) (`pr-benchmark`) and [PR Discussion Sync Workflow](../workflows/pr_discussion_sync.md) publish 2-way `PR #<N>` vs `origin/dev` reports as sticky `<!-- solix-pr-benchmark -->` pull-request comments, while [Dev Release Workflow](../workflows/dev_release.md) and [Production Release Workflow](../workflows/production_release.md) (`benchmark-release`) embed same-host A/B and cross-language tables directly into release notes alongside hardware variance advisories. For how raw timings and RSS samples are collected, see [Benchmark Runner Harness (`solix_bench.py`)](harness.md).

## Cross-Language Engine Comparison

When `solix_bench.py run` executes without `--solix-only` (and outside `--mode parity`), `extract_cross_language_rows` extracts median execution times for six runtime configurations: `solix_fast` (Solix VM/JIT), `python3` (CPython 3), `lua` (`luac`-precompiled Lua 5.4 bytecode), `luajit` (LuaJIT 2.1), `c` (`gcc -O3 -lm`), and `java` (OpenJDK compiled via `javac`). `render_cross_language_markdown` omits any workload where no engine recorded a positive timing and renders a Markdown table highlighting Solix VM timings in bold alongside a `> [!TIP]` column glossary.

In `--mode parity`, `run` benchmarks `solix_fast` against `solix_safe` (`solix run --safe`) and skips external languages. Both `render_run_console_table` and `render_run_markdown_table` compute the safety-check overhead percentage as `((safe_ms - fast_ms) / fast_ms) * 100.0` alongside separate `Fast RSS (KB)` and `Safe RSS (KB)` columns. For details on the workloads executed across these engines, see [Benchmark Workloads & Scenarios](workloads.md).

## Two-Way Baseline Comparison & Regression Gate

For 2-way comparisons (`--current`), `solix_bench.py compare` resolves the previous baseline in a three-step chain:

1. **Explicit Baseline (`--previous`):** Loads a JSON file path or raw JSON string via `load_benchmark_data`.
2. **GitHub Release Asset (`--download-previous`):** Invokes `fetch_previous_release_baseline_from_github`, which queries `gh release list --limit 10` (excluding drafts and `--current-tag`) and downloads `release_baseline.json` from the resolved tag.
3. **Local Fallback:** Unless `--no-fallback` is set, `find_local_baseline_fallback` selects the most recently modified `*_baseline.json`, `ms*.json`, or `release_baseline.json` file under `benchmarks/baselines/`.

`compare_benchmarks` evaluates every workload present in either dataset for `--engine` (default `solix_fast`). For each workload with positive previous and current `median_ms`, it computes `speedup_ratio = previous_ms / current_ms`, `speedup_pct = ((previous_ms - current_ms) / previous_ms) * 100.0`, `abs_delta_ms = abs(current_ms - previous_ms)`, `compile_diff_ms = current_compile_ms - previous_compile_ms` (when both compile timings are positive), and `memory_diff_mb = round((current_rss_kb - previous_rss_kb) / 1024.0, 2)`.

Classification obeys a dual threshold to filter sub-millisecond noise. Passing `--fail-on-regression` causes `compare` to exit with status `1` whenever `regressed_count > 0`.

| Status | Classification Condition | Exit Impact (`--fail-on-regression`) |
| :--- | :--- | :--- |
| `FASTER` | `speedup_pct > threshold_pct` (default `5.0%`) **and** `abs_delta_ms >= min_delta_ms` (default `0.5 ms`) | Pass (`0`) |
| `REGRESSION` (`SLOWER`) | `speedup_pct < -threshold_pct` **and** `abs_delta_ms >= min_delta_ms` | Fail (`1`) |
| `STABLE` | Paired workload within percentage or millisecond tolerance | Pass (`0`) |
| `NEW` / `REMOVED` | Present only in current or only in previous baseline | Pass (`0`) |

Across all paired workloads, `calculate_geometric_mean` computes the geometric mean speedup (`exp(sum(ln(r)) / N)`).

```bash
# 2-way same-host comparison with Markdown report and regression gate
python3 scripts/bench/solix_bench.py compare \
  --previous /tmp/dev_baseline.json \
  --current /tmp/pr_baseline.json \
  --previous-tag "dev" \
  --current-tag "PR #42" \
  --same-host --min-delta-ms 0.5 \
  --markdown-output /tmp/pr_report.md \
  --fail-on-regression

# Multi-baseline side-by-side trend comparison across releases
python3 scripts/bench/solix_bench.py compare \
  benchmarks/baselines/v3.0_baseline.json \
  benchmarks/baselines/v3.1_baseline.json \
  --labels "v3.0" "v3.1" --format markdown
```

## Multi-Baseline Trend Comparison

When two or more positional baselines (or `--baselines`) are supplied without `--current`, `_handle_compare` enters multi-baseline mode via `compare_multiple_baselines`. Each baseline receives a display label from `--labels`, `metadata.label`, or its filename stem. For each workload, the comparison aligns `median_ms` across all baselines, computes net speedup and percentage delta relative to the first baseline, classifies the latest step (`prev_ms` vs `last_ms`) using the same `threshold_pct` and `min_delta_ms` rules, and computes `geomean_vs_first` for each subsequent column. `render_multi_baseline_console` and `render_multi_baseline_markdown` format the resulting matrix for terminal inspection or release-note injection (`--inject-notes` / `inject_into_release_notes`).

## Markdown Report Structure & Sticky PR Comments

`render_markdown_comparison_table` opens every report with `render_benchmark_environment_markdown`, which tabulates host `CPU Model` (with core count), `Physical Memory`, and `Operating System` from `metadata.telemetry`. When a previous baseline exists, it renders an 11-column comparison table (`Workload`, `Prev VM (ms)`, `Curr VM (ms)`, `VM Speedup`, `Prev Compile (ms)`, `Curr Compile (ms)`, `Compile Diff`, `Prev RSS (KB)`, `Curr RSS (KB)`, `RSS Diff`, `Status`) followed by a `> [!NOTE]` summary block (annotated with *"Measured back-to-back on the same CI runner."* when `--same-host` is passed) and a `> [!TIP]` column glossary. If no previous baseline is available, it emits an initial baseline table marking each workload `BASELINE`.

In `.github/workflows/ci.yml`, `pr-benchmark` activates on PRs targeting `dev` when `benchmarks_needed == 'true'`. It builds the PR head release binary, restores or builds the `origin/dev` release binary via a temporary `git worktree`, runs `solix_bench.py run --pin-cpu --warmup 2 --iterations 5 --solix-only` on both binaries back-to-back, and invokes `compare --same-host --min-delta-ms 0.5`.

The workflow appends the **CI Benchmark Hardware Variance Notice**, writes to `$GITHUB_STEP_SUMMARY`, uploads `pr-benchmark-report`, and—for same-repo PRs—upserts a sticky PR comment keyed by `<!-- solix-pr-benchmark -->` via `gh api`. For forked PRs, [PR Discussion Sync Workflow](../workflows/pr_discussion_sync.md) downloads `pr-benchmark-report` and upserts the same comment safely.

In `.github/workflows/release.yml`, the `benchmark-release` job downloads the previous non-draft release's Linux tarball (`solix-toolchain-x86_64-unknown-linux-gnu.tar.xz` or `.tar.gz`), runs `solix_bench.py run --pin-cpu --solix-only` on the previous binary followed by a full cross-language `run --pin-cpu` on the new release binary, and generates `staging-benchmarks/benchmark_comparison.md` using `compare --same-host --cross-language --min-delta-ms 0.5` (falling back to `--download-previous` if the previous Linux tarball is unavailable). That file is uploaded as `artifacts-benchmarks` and appended to the final GitHub Release notes alongside the hardware variance warning.

> [!WARNING]
> Benchmark measurements executed on shared virtualized GitHub Actions runners are subject to CPU throttling, noisy neighbors, and hyperthread contention. CI comparison tables provide directional guidance rather than absolute bare-metal performance metrics.

---

## References

### Uses / Redirects To
- [Performance Benchmarks Index](README.md) — Parent category overview summarizing the benchmark subsystem and workflow entrypoints.
- [Benchmark Runner Harness (`solix_bench.py`)](harness.md) — Specifies how `run` collects the JSON baselines, `compile_ms`, `median_ms`, `rss_kb`, and host telemetry consumed by `compare`.
- [Benchmark Workloads & Scenarios](workloads.md) — Defines the sixteen standardized workloads evaluated in comparison and cross-language tables.

### Used By / Referenced From
- [Performance Benchmarks Index](README.md) — Indexes this specification as the reporting and regression-gate contract.
- [CICD Architecture](../../../architecture/cicd.md) — Summarizes PR benchmark gating, sticky comments, and release comparison generation.
- [CI Workflow](../workflows/ci.md) — Executes `pr-benchmark` and posts sticky `<!-- solix-pr-benchmark -->` pull-request comments.
- [PR Discussion Sync Workflow](../workflows/pr_discussion_sync.md) — Upserts `<!-- solix-pr-benchmark -->` comments from `pr-benchmark-report` artifacts for forked PRs.
- [Dev Release Workflow](../workflows/dev_release.md) — Embeds `solix_bench.py` comparison reports into rolling `dev` pre-release notes.
- [Production Release Workflow](../workflows/production_release.md) — Executes `benchmark-release` same-host A/B comparisons and appends `benchmark_comparison.md` to release notes.
