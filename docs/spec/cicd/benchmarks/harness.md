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

Before timing Solix execution, `compile_solix_workload` invokes `[solix_bin, "compile", *slx_files, "-o", out_binary, "--profile", "release"]` into `solix_bench_build/<workload>_release.slxb` under the system temporary directory. It runs one unmeasured warmup compile plus three timed passes, recording the rounded median as `compile_ms` and caching the `.slxb` artifact for subsequent `solix_fast` and `solix_safe` runs.

Comparative compilation helpers operate analogously: `compile_c_workload` invokes `gcc -O3 <file.c> -o <bin> -lm`, `compile_lua_workload` precompiles `.lua` sources via `luac -o`, and `compile_java_workload` compiles `.java` sources into class directories via `javac -d`.

## Process Isolation, Timing & Memory Telemetry

Every timed execution passes through `BenchmarkRunner.execute_command`, which spawns a fresh `subprocess.Popen` child process rooted at the repository directory and measures wall-clock duration in milliseconds using `time.perf_counter()`. When `--pin-cpu` is enabled on Linux and `taskset` is available, the command is prefixed with `taskset -c 0` to bind execution to logical core 0 and reduce cross-core migration noise.

Active memory consumption is sampled concurrently rather than relying solely on post-exit child rusage. On Linux, `execute_command` launches a daemon `threading.Thread` that polls `/proc/{pid}/status` every `1 ms` (`time.sleep(0.001)`) and tracks the maximum observed `VmHWM:` or `VmRSS:` value in kilobytes. If the process exits faster than the 1 ms polling interval or runs on another operating system, `get_peak_rss_kb` falls back to `psutil.Process(pid).memory_info().rss // 1024`, `resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss` (in KB on Linux, divided by `1024` on macOS where `ru_maxrss` reports bytes), or Windows `GetProcessMemoryInfo` (`PeakWorkingSetSize // 1024`) via `ctypes`.

`benchmark_workload_engine` structures each workload-engine measurement into three phases:

1. **Cold-Start Sample:** Executes the command once and records its duration as `cold_start_ms` (counting toward the total `warmup_runs` budget).
2. **Remaining Warmup Passes:** Executes `max(0, warmup_runs - 1)` additional unmeasured passes to stabilize OS page caches and CPU frequency scaling.
3. **Timed Sampling Loop:** Collects at least `max(1, timed_runs)` samples, continuing until both the sample count and any optional `--benchmark-duration-ms` floor are satisfied (capped at `500` iterations to prevent runaway runs). If `--scale-iterations` (`N > 1`) is set, each sample executes the command `N` times sequentially and divides total elapsed wall time by `N` while taking the maximum peak RSS across the batch.

From the collected samples, the harness computes `median_ms`, `min_ms`, `max_ms`, `stdev_ms`, `rss_kb` (median peak RSS), and `samples`. Host hardware metadata is captured once per run by `get_hardware_telemetry()`, which reads `cpu_model` (`/proc/cpuinfo` on Linux, `sysctl -n machdep.cpu.brand_string` on macOS, `wmic cpu get name` on Windows), `cpu_cores` (`os.cpu_count()`), `total_ram_mb` (`psutil` or `/proc/meminfo` / `sysctl hw.memsize` / `wmic`), `os_name`, `os_kernel` (`platform.platform()`), and `arch` (`platform.machine()`).

## CLI Subcommands & Flag Contracts

`solix_bench.py` exposes three subcommands (`verify`, `run`, and `compare`) via `build_parser()`.

```bash
# 1. Verify cross-engine RESULT:<value> parity across all 16 workloads
python3 scripts/bench/solix_bench.py verify --solix-bin target/debug/solix

# 2. Run timed Solix-only release benchmark pinned to CPU core 0
python3 scripts/bench/solix_bench.py run \
  --pin-cpu --warmup 2 --iterations 5 \
  --solix-bin target/release/solix --solix-only \
  --label "local-dev" --save-baseline /tmp/solix_baseline.json

# 3. Compare two baselines with regression gating
python3 scripts/bench/solix_bench.py compare \
  --previous /tmp/dev_baseline.json \
  --current /tmp/pr_baseline.json \
  --same-host --min-delta-ms 0.5 --fail-on-regression
```

### `verify`

Runs the cross-engine output checksum parity gate across matching workloads, returning exit code `0` when Solix and all available comparative engines produce identical `RESULT:<value>` lines or `1` on any failure or divergence.

| Flag | Default | Description |
| :--- | :--- | :--- |
| `--workload <substr>` | `None` | Filter workload directories by substring match |
| `--solix-bin <path>` | Auto-resolved | Explicit path to the `solix` binary |
| `--pin-cpu` | `false` | Pin execution to CPU core 0 via `taskset -c 0` on Linux |

### `run`

Executes timed benchmarks across matching workloads and active engines, emitting console tables, GitHub Flavored Markdown, and/or structured JSON baselines.

| Flag | Default | Description |
| :--- | :--- | :--- |
| `--mode {fast,safe,parity}` | `fast` | Run `solix_fast` (`fast`), both `solix_fast` and `solix_safe` (`safe`), or Solix fast-vs-safe only (`parity`) |
| `--warmup <int>` | `3` | Number of warmup passes (including cold-start pass) |
| `--iterations <int>` | `11` | Number of timed sampling iterations |
| `--workload <substr>` | `None` | Filter workloads by substring match |
| `--solix-bin <path>` | Auto-resolved | Explicit path to the `solix` binary to benchmark |
| `--label <str>` | `None` | Optional label stored in `metadata.label` (e.g., `v1.6.0` or `pr-42`) |
| `--pin-cpu` | `false` | Pin benchmark processes to CPU core 0 via `taskset` on Linux |
| `--solix-only` | `false` | Skip comparative engines (`python3`, `lua`, `luajit`, `c`, `java`) |
| `--scale-iterations`, `--inner-loop <int>` | `1` | Execute command `N` times per sample and divide elapsed wall time by `N` |
| `--benchmark-duration-ms <float>` | `None` | Minimum total sample duration in milliseconds across iterations (capped at 500) |
| `--no-precompile` | `false` | Run `solix run` directly on `.slx` source files without `.slxb` precompilation |
| `--cross-language` | `false` | Include comparative language table in Markdown output |
| `--format {table,markdown,json}` | `table` | Console stdout format (`--markdown` and `--json` are convenience aliases) |
| `--save-baseline`, `--json-output <path>` | `None` | Write full structured JSON baseline to file |
| `--markdown-output <path>` | `None` | Write rendered Markdown report to file |
| `--quiet` | `false` | Suppress stdout table output |

### `compare`

Compares two baselines (`--current` vs `--previous`) or two or more positional/`--baselines` JSON files side-by-side. Comparison math and report formats are specified in [Cross-Language & PR Baseline Reporting](comparison.md).

| Flag | Default | Description |
| :--- | :--- | :--- |
| `baselines ...` / `--baselines <paths...>` | `None` | Two or more baseline JSON paths for multi-baseline side-by-side comparison |
| `--labels <str...>` | `None` | Custom display labels for each baseline in multi-baseline mode |
| `--current <path-or-json>` | `None` | Current baseline JSON path or raw JSON string (2-way mode) |
| `--previous <path-or-json>` | `None` | Previous baseline JSON path or raw JSON string (2-way mode) |
| `--download-previous` | `false` | Attempt downloading previous release `release_baseline.json` via `gh` |
| `--no-fallback` | `false` | Disable fallback to `benchmarks/baselines/` when previous baseline is missing |
| `--engine <key>` | `solix_fast` | Engine key to compare across baselines |
| `--threshold-pct <float>` | `5.0` | Percentage threshold for flagging `FASTER` or `SLOWER` (`REGRESSION`) |
| `--min-delta-ms <float>` | `0.5` | Minimum absolute millisecond delta required before flagging `FASTER`/`SLOWER` |
| `--same-host` | `false` | Annotate summary as a back-to-back comparison on the same runner |
| `--cross-language` | `false` | Append comparative language table from the latest baseline to Markdown output |
| `--current-tag`, `--previous-tag <str>` | `None` | Display labels or tags for current and previous builds |
| `--format {auto,console,markdown,json}` | `auto` | Stdout output format |
| `--markdown-output <path>` | `None` | Write generated GitHub Flavored Markdown comparison table to file |
| `--json-output <path>` | `None` | Write structured JSON comparison results to file |
| `--inject-notes <path>` | `None` | Append generated Markdown table into a release notes file |
| `--fail-on-regression` | `false` | Exit with status `1` if `regressed_count > 0` |
| `--quiet` | `false` | Suppress stdout output |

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
