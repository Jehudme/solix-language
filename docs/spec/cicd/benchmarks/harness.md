# Benchmark Runner Harness (`solix_bench.py`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/bench/solix_bench.py`](../../../../scripts/bench/solix_bench.py), [`benchmarks/config.json`](../../../../benchmarks/config.json) |
| **Last Verified** | `2026-12-03` |

## Summary

[`scripts/bench/solix_bench.py`](../../../../scripts/bench/solix_bench.py) is the standalone Python 3 benchmark harness and telemetry CLI for the Solix toolchain. It orchestrates correctness verification (`verify`), timed multi-engine benchmarking (`run`), and regression analysis (`compare`) across Linux, macOS, and Windows without requiring third-party Python packages beyond the standard library (using `psutil` opportunistically if installed). Every timed invocation executes in an isolated child process so heap state, JIT caches, and OS page tables start cleanly on each sample.

To separate compilation overhead from VM execution throughput, the harness precompiles Solix workloads into `.slxb` bytecode via `solix compile --profile release` before timing `solix run`, unless `--no-precompile` is explicitly passed. Comparative native and bytecode engines—C (`gcc -O3 -lm`), Lua 5.4 (`luac` bytecode), and Java (`javac` classfiles)—are similarly compiled once into a temporary build cache (`solix_bench_build`) before timed runs begin, while CPython 3 and LuaJIT execute directly from source. For exact workload definitions and checksum invariants, see [Benchmark Workloads & Scenarios](workloads.md).

Because virtualized CI runners introduce scheduling jitter and noisy-neighbor contention, `BenchmarkRunner` supports Linux CPU core pinning via `taskset -c 0` (`--pin-cpu`), performs an unmeasured cold-start pass plus configurable warmup iterations before sampling, and summarizes timings using median wall-clock latency alongside minimum, maximum, standard deviation, and peak resident set size (RSS). Downstream baseline math and Markdown report schemas are specified in [Cross-Language & PR Baseline Reporting](comparison.md).

> [!NOTE]
> While `solix_bench.py` measures external wall-clock subprocess latency and OS peak RSS, fine-grained internal compiler phase timings and VM allocation counters are emitted by the `solix` binary itself via `--metrics` and `--time`, documented in [Telemetry Reporter (`--metrics` & `--time`)](../../toolchain/cli/telemetry.md).

## Engine Discovery & Compilation Caching

Engine commands and default iteration counts (`warmup: 3`, `iterations: 11`) are loaded from [`benchmarks/config.json`](../../../../benchmarks/config.json), with built-in fallbacks if the configuration file is absent. `BenchmarkRunner.resolve_engine` resolves the `solix` binary in strict precedence order: an explicit `--solix-bin` CLI path if it exists, the `SOLIX_BIN` environment variable if it exists, the configured relative path (`./target/release/solix`, appending `.exe` on Windows), and finally `target/debug/solix` as a fallback when no release binary is present. For `python3`, `resolve_engine` skips Microsoft Store `WindowsApps` shims and falls back to `sys.executable`; for `luac`, it probes `luac`, `luac5.4`, and `luac` on `PATH`.

Before timing Solix execution, `compile_solix_workload` invokes `[solix_bin, "compile", *slx_files, "-o", out_binary, "--profile", "release"]` into the system temporary directory under `solix_bench_build/<workload>_release.slxb`. To eliminate cold filesystem-cache variance from compilation telemetry, it executes one unmeasured warmup compilation pass followed by three timed passes, recording the rounded median in milliseconds as `compile_ms` and caching the compiled `.slxb` path for subsequent `solix_fast` and `solix_safe` runs. Comparative compilation helpers operate analogously: `compile_c_workload` invokes `gcc -O3 <file.c> -o <bin> -lm`, `compile_lua_workload` precompiles `.lua` sources via `luac -o`, and `compile_java_workload` compiles `.java` sources into class directories via `javac -d`.

## Process Isolation, Timing & Memory Telemetry

Every timed execution passes through `BenchmarkRunner.execute_command`, which spawns a fresh `subprocess.Popen` child process rooted at the repository directory and measures wall-clock duration in milliseconds using `time.perf_counter()`. When `--pin-cpu` is enabled on Linux and `taskset` is available, the command is prefixed with `taskset -c 0` to bind execution to logical core 0 and reduce cross-core migration noise.

Active memory consumption is sampled concurrently rather than relying solely on post-exit child rusage. On Linux, `execute_command` launches a daemon `threading.Thread` that polls `/proc/{pid}/status` every `1 ms` (`time.sleep(0.001)`) and tracks the maximum observed `VmHWM:` or `VmRSS:` value in kilobytes. If the process exits faster than the 1 ms polling interval or runs on another operating system, `get_peak_rss_kb` falls back to `psutil.Process(pid).memory_info().rss // 1024`, `resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss` (in KB on Linux, divided by `1024` on macOS where `ru_maxrss` reports bytes), or Windows `GetProcessMemoryInfo` (`PeakWorkingSetSize // 1024`) via `ctypes`.

`benchmark_workload_engine` structures each workload-engine measurement into three phases:

1. **Cold-Start Sample:** Executes the command once and records its duration as `cold_start_ms` (counting toward the total `warmup_runs` budget).
2. **Remaining Warmup Passes:** Executes `max(0, warmup_runs - 1)` additional unmeasured passes to stabilize OS page caches and CPU frequency scaling.
3. **Timed Sampling Loop:** Collects at least `max(1, timed_runs)` samples, continuing until both the sample count and any optional `--benchmark-duration-ms` floor are satisfied (capped at `500` iterations to prevent runaway runs). If `--scale-iterations` (`N > 1`) is set, each sample executes the command `N` times sequentially and divides total elapsed wall time by `N` while taking the maximum peak RSS across the batch.

From the collected samples, the harness computes `median_ms`, `min_ms`, `max_ms`, `stdev_ms`, `rss_kb` (median peak RSS), and `samples`. Host hardware metadata is captured once per run by `get_hardware_telemetry()`, which reads `cpu_model` (`/proc/cpuinfo` on Linux, `sysctl -n machdep.cpu.brand_string` on macOS, `wmic cpu get name` on Windows), `cpu_cores` (`os.cpu_count()`), `total_ram_mb` (`psutil` or `/proc/meminfo` / `sysctl hw.memsize` / `wmic`), `os_name`, `os_kernel` (`platform.platform()`), and `arch` (`platform.machine()`).

## CLI Subcommands & Flag Contracts

`solix_bench.py` exposes three subcommands via `build_parser()`:

### `verify`
Runs the cross-engine output checksum parity gate across all matching workloads. Accepts `--workload <substr>` to filter workload directories by substring, `--solix-bin <path>` to override the Solix binary, and `--pin-cpu` to bind processes to CPU core 0 on Linux. Returns exit code `0` when Solix and every available comparative engine produce identical `RESULT:<value>` lines, or `1` if Solix fails or any engine diverges.

### `run`
Executes timed benchmarks across matching workloads and active engines, emitting console ASCII tables, GitHub Flavored Markdown, and/or structured JSON baselines:

* **Execution & Engine Scope:** `--mode {fast,safe,parity}` (default `fast`) controls whether only `solix_fast` runs (`fast`), both `solix_fast` and `solix_safe` (`solix run --safe`) run (`safe`), or both Solix modes run without comparative languages (`parity`). `--solix-only` skips all comparative engines (`python3`, `lua`, `luajit`, `c`, `java`). `--no-precompile` runs `solix run` directly on `.slx` source files instead of precompiling to `.slxb`.
* **Sampling & Affinity:** `--warmup <int>` (default `3`), `--iterations <int>` (default `11`), `--scale-iterations` / `--inner-loop <int>` (default `1`), `--benchmark-duration-ms <float>` (optional minimum total sample duration), `--workload <substr>`, `--solix-bin <path>`, `--pin-cpu`, and `--label <str>` (stored in `metadata.label`).
* **Output & Artifacts:** `--format {table,markdown,json}` (default `table`, with `--markdown` and `--json` convenience aliases), `--cross-language` (appends comparative language table to Markdown output), `--save-baseline` / `--json-output <path>` (writes the full JSON baseline), `--markdown-output <path>` (writes rendered Markdown), and `--quiet` (suppresses stdout).

### `compare`
Compares two baselines (`--current` and `--previous`) or two or more positional/--baselines JSON files side-by-side. Supports `--labels`, `--download-previous`, `--no-fallback`, `--engine` (default `solix_fast`), `--threshold-pct` (default `5.0`), `--min-delta-ms` (default `0.5`), `--same-host`, `--cross-language`, `--current-tag`, `--previous-tag`, `--format {auto,console,markdown,json}`, `--markdown-output`, `--json-output`, `--inject-notes`, `--fail-on-regression`, and `--quiet`. All comparison math and report formats are specified in [Cross-Language & PR Baseline Reporting](comparison.md).

## Correctness Verification Gate

`run_workload_verification` executes each workload on Solix (precompiled via `compile_solix_workload` when possible) and on every available comparative engine (`python3`, `lua` via `luac`, `luajit`, `c` via `gcc -O3`, and `java` via `javac`/`java`). It parses stdout with `extract_result_checksum`, scanning for a line beginning with `RESULT:` and comparing the trailing payload.

> [!IMPORTANT]
> The `test-matrix` job in [CI Workflow](../workflows/ci.md) executes `python3 scripts/bench/solix_bench.py verify` against the debug `solix` binary on both Linux and Windows. Any workload whose Solix output is missing or differs from any comparative engine immediately fails CI.

> [!WARNING]
> Because `solix_bench.py` caches compiled `.slxb`, C, Lua, and Java artifacts in the shared temporary directory `solix_bench_build` keyed by workload name and profile, switching `--solix-bin` within the same Python process does not happen across CLI invocations, but stale artifacts from manual runs may persist in `/tmp/solix_bench_build` if not cleared.

---

## References

### Uses / Redirects To
- [Performance Benchmarks Index](README.md) — Parent category overview summarizing the three benchmark specifications and CI workflow roles.
- [Benchmark Workloads & Scenarios](workloads.md) — Catalogs the sixteen standardized workloads and their `RESULT:<value>` checksum contract.
- [Cross-Language & PR Baseline Reporting](comparison.md) — Specifies `compare` regression math, baseline fallback resolution, and Markdown rendering.
- [Telemetry Reporter (`--metrics` & `--time`)](../../toolchain/cli/telemetry.md) — Documents internal `solix` binary telemetry flags complementary to external harness timings.

### Used By / Referenced From
- [Performance Benchmarks Index](README.md) — Indexes this harness specification as the core execution engine.
- [CICD Architecture](../../../architecture/cicd.md) — References `solix_bench.py` subcommands and engine configuration in the CI/CD overview.
- [Toolchain Architecture](../../../architecture/toolchain.md) — Links compiler/VM telemetry output to the CI benchmark harness.
- [CI Workflow](../workflows/ci.md) — Invokes `solix_bench.py verify` in `test-matrix` and `solix_bench.py run` / `compare` in `pr-benchmark`.
- [Dev Release Workflow](../workflows/dev_release.md) — Runs `solix_bench.py` to generate rolling `dev` benchmark reports.
- [Production Release Workflow](../workflows/production_release.md) — Runs `solix_bench.py run --pin-cpu` and `compare --same-host --cross-language` in `benchmark-release`.
