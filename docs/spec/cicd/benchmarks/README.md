# Performance Benchmarks Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/bench/solix_bench.py`](../../../../scripts/bench/solix_bench.py), [`benchmarks/config.json`](../../../../benchmarks/config.json), [`benchmarks/workloads/`](../../../../benchmarks/workloads/) |
| **Last Verified** | `2026-12-03` |

## Summary

The Solix performance benchmarking subsystem provides a unified, cross-platform framework for verifying cross-language algorithmic parity, measuring compiler and runtime performance, and gating pull requests and releases against regressions. Orchestrated by [`scripts/bench/solix_bench.py`](../../../../scripts/bench/solix_bench.py), the suite executes isolated child-process benchmarks across sixteen standardized workloads, capturing precompilation latency (`solix compile`), VM/JIT execution throughput, cold-start overhead, and active peak resident set size (RSS) alongside host hardware telemetry.

Rather than mixing harness mechanics, workload algorithms, and report generation into a single monolithic document, this category separates the subsystem into three focused specifications. The [Benchmark Runner Harness (`solix_bench.py`)](harness.md) defines engine discovery, process isolation, Linux CPU core pinning, 1 ms `/proc` memory polling, and CLI subcommands (`verify`, `run`, `compare`). The [Benchmark Workloads & Scenarios](workloads.md) specification catalogs all sixteen workloads (`01_fib_recursive` through `16_multi_binary_link`) and their `RESULT:<value>` checksum parity contract across Solix, Python 3, Lua 5.4, LuaJIT, C (`-O3`), and Java. Finally, [Cross-Language & PR Baseline Reporting](comparison.md) details geometric-mean regression math, multi-baseline trend tables, and the GitHub Actions reporting pipelines that publish sticky `<!-- solix-pr-benchmark -->` pull-request comments and release notes.

Across CI/CD automation, the benchmark suite serves three distinct operational roles. During standard pull requests and pushes, the `test-matrix` job in [CI Workflow](../workflows/ci.md) invokes `solix_bench.py verify` on both Linux and Windows to guarantee that compiler or VM changes never alter workload output checksums. When a pull request targeting `dev` modifies compiler, runtime, or FFI crates (`benchmarks_needed == 'true'`), the `pr-benchmark` job executes a same-host A/B comparison against `origin/dev`. On `dev` merges and production releases, [Dev Release Workflow](../workflows/dev_release.md) and [Production Release Workflow](../workflows/production_release.md) run cross-language and release-to-release benchmarks to embed verified performance tables directly into release notes.

> [!NOTE]
> For the end-to-end CI/CD architecture—including path-based subsystem gating, runner security boundaries, and release orchestration—see the [CICD Architecture](../../../architecture/cicd.md) monograph.

## Benchmark Pipeline Overview

```mermaid
flowchart LR
    Config["benchmarks/config.json"] --> Harness["solix_bench.py"]
    Workloads["benchmarks/workloads/ (16 Suites)"] --> Harness
    Harness -->|"verify"| Gate["Checksum Parity Gate (RESULT:)"]
    Harness -->|"run"| Baseline["JSON Baseline + Host Telemetry"]
    Baseline -->|"compare"| Reports["Markdown & Console Reports"]
    Reports -->|"pr-benchmark"| PR["Sticky PR Comment (<!-- solix-pr-benchmark -->)"]
    Reports -->|"dev-release / release"| Notes["Release Notes & Artifacts"]
```

## Benchmark Specifications

| Specification | Scope | Link |
| :--- | :--- | :--- |
| **Harness & Telemetry** | Engine resolution, precompilation caching, process isolation, RSS polling, and `verify`/`run`/`compare` CLI flags | [harness.md](harness.md) |
| **Workloads & Scenarios** | Sixteen cross-language workloads (`01`–`16`), multi-file `.slx` ordering, and `RESULT:<value>` checksum parity | [workloads.md](workloads.md) |
| **Comparison & Reporting** | Cross-language matrices, 2-way & multi-baseline regression math, Markdown rendering, and CI PR/release integration | [comparison.md](comparison.md) |

---

## References

### Uses / Redirects To
- [Benchmark Runner Harness (`solix_bench.py`)](harness.md) — Specifies engine discovery, child-process timing, 1 ms RSS memory sampling, hardware telemetry, and CLI options.
- [Benchmark Workloads & Scenarios](workloads.md) — Documents all sixteen micro- and macro-workloads and their cross-language `RESULT:<value>` verification contract.
- [Cross-Language & PR Baseline Reporting](comparison.md) — Defines regression thresholds, geometric mean calculations, cross-language tables, and sticky PR comment integration.
- [Compilation Architecture](../../../architecture/compilation.md) — Describes the `solix compile` pipeline and `.slxb` emission stages whose latency is measured by the harness.
- [Runtime Architecture](../../../architecture/runtime.md) — Details the register VM, quickening, Cranelift JIT, and ARC memory subsystem exercised by the benchmark workloads.
- [Telemetry Reporter (`--metrics` & `--time`)](../../toolchain/cli/telemetry.md) — Specifies in-process compiler and VM telemetry flags complementary to external harness measurements.

### Used By / Referenced From
- [CICD Specifications Index](../README.md) — Parent CICD specification tree indexing workflows, verification, benchmarks, and publishing.
- [CICD Architecture](../../../architecture/cicd.md) — Domain architecture monograph routing readers to these benchmark specifications.
- [Workflows Index](../workflows/README.md) — Summarizes the CI and release workflows that invoke `solix_bench.py`.
- [CI Workflow](../workflows/ci.md) — Runs `solix_bench.py verify` in `test-matrix` and same-host A/B comparisons in `pr-benchmark`.
- [Dev Release Workflow](../workflows/dev_release.md) — Executes rolling `dev` benchmarks and attaches comparison tables to pre-release notes.
- [Production Release Workflow](../workflows/production_release.md) — Runs same-host `benchmark-release` A/B comparisons against the previous release binary.
- [PR Discussion Sync Workflow](../workflows/pr_discussion_sync.md) — Consumes `pr-benchmark-report` artifacts to upsert sticky `<!-- solix-pr-benchmark -->` comments for forked pull requests.
