# Compile & Run Telemetry Reporter

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/telemetry.rs`](../../../../crates/solix-toolchain/src/telemetry.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The Telemetry Reporter (`crates/solix-toolchain/src/telemetry.rs`) defines the data structures and safe OS resource-sampling routines used by `solix compile` and `solix run` to report compiler phase timings, throughput, VM execution counters, JIT statistics, and process memory footprints. Both human-readable text summaries (`--time`, `--metrics text`, `--verbose`) and machine-readable JSON payloads (`--metrics json`) are backed by `CompileMetricsReport`, `RunMetricsReport`, and `ProcessTelemetry`.

Because `crates/solix-toolchain` enforces `#![forbid(unsafe_code)]`, OS-level process telemetry is gathered without calling `libc::getrusage` or platform FFI APIs. Instead, `capture_process_telemetry()` samples `/proc/self/status` and `/proc/self/stat` directly on Linux and returns zeroed defaults on non-Linux hosts, while VM heap, allocation, and JIT counters are supplied directly by the runtime execution engine.

> [!NOTE]
> For exact flag syntax and invocation behavior, see the [Compile Command](../commands/compile.md) and [Run Command](../commands/run.md) specifications. For how `solix-compilation` records `PhaseMetric` entries and how `solix-runtime` tracks heap and JIT counters, consult the [Compilation Specifications](../../compilation/README.md) and [Runtime Specifications](../../runtime/README.md).

## OS Process Resource Sampling (`ProcessTelemetry`)

The `ProcessTelemetry` struct derives `Debug`, `Clone`, `Copy`, `Default`, `PartialEq`, `Eq`, `serde::Serialize`, and `serde::Deserialize` and records three `u64` fields: `peak_rss_kb` (peak resident set size in kilobytes), `user_cpu_time_us` (user-mode CPU time in microseconds), and `system_cpu_time_us` (kernel-mode CPU time in microseconds).

On Linux (`#[cfg(target_os = "linux")]`), `capture_process_telemetry()` reads `/proc/self/status` line by line, preferring `VmHWM:` (high-water mark resident set size) and falling back to `VmRSS:` if `VmHWM:` is absent. It then reads `/proc/self/stat`, locates the final `)` closing the process `comm` field so process names containing spaces or parentheses cannot shift token indices, splits the remaining whitespace-delimited fields, and extracts token index `11` (`utime`, field 14) and token index `12` (`stime`, field 15). Both tick counts are multiplied by `10_000` (using `saturating_mul`) to convert standard 100 Hz kernel ticks into microseconds. On non-Linux platforms, `capture_process_telemetry()` returns `ProcessTelemetry::default()` with all fields set to `0`.

## Compilation Telemetry (`CompileMetricsReport`)

When `solix compile` runs with `--metrics` (supporting `text` or `json` formats) or `--time`, the compiler driver populates `CompileMetricsReport` (`serde::Serialize`, `serde::Deserialize`). Its top-level fields record `package_name: String`, `status: String`, `total_time_us: u64`, `throughput_mb_s: f64`, `source_bytes: usize`, `total_tokens: usize`, `total_instructions: usize`, `binary_size_bytes: usize`, and `phases: Vec<solix_compilation::PhaseMetric>`. Each `PhaseMetric` captures the wall-clock duration of an individual compilation stage (lexing, parsing, binding, optimization, emission, linking), enabling CI benchmark workflows to detect regressions per phase without re-running instrumentation.

## Execution Telemetry (`RunMetricsReport`)

When `solix run` executes with `--metrics` or `--verbose`, the runner combines VM execution statistics with `capture_process_telemetry()` into `RunMetricsReport`. At the top level, `RunMetricsReport` records `workload: String`, `status: String`, `exit_code: i32`, and three nested telemetry structs:

- **`TimingsTelemetry`:** Breaks wall-clock execution into `total_process_wall_time_us`, `pure_vm_execution_time_us`, `binary_load_time_us`, and `static_init_time_us` (all `u64` microseconds), separating `.slxb`/`.slxp` loading and static initialization overhead from bytecode/JIT execution.
- **`MemoryTelemetry`:** Records `peak_virtual_heap_bytes: usize`, `peak_os_rss_kb: u64` (populated from `ProcessTelemetry::peak_rss_kb`), `heap_amplification_ratio: f64`, `total_allocations: u64`, `total_deallocations: u64`, and `active_leaks: usize` for ARC and cycle-collector diagnostics.
- **`ExecutionTelemetry`:** Records `instructions_dispatched: u64`, `peak_stack_depth: usize`, `quickened_calls: u64`, `jit_compiled_functions: u64`, `jit_compile_time_ns: u64`, and `jit_unsupported_functions: u64`, exposing both interpreter quickening and Cranelift JIT compilation activity.

---

## References

### Uses / Redirects To
- [Compile Command](../commands/compile.md) — Documents `--time` and `--metrics [text|json]` flags that emit `CompileMetricsReport`.
- [Run Command](../commands/run.md) — Documents `--verbose` and `--metrics [text|json]` flags that emit `RunMetricsReport`.
- [Compilation Specifications](../../compilation/README.md) — Defines `solix_compilation::PhaseMetric` and compiler phase boundaries measured in `CompileMetricsReport`.
- [Runtime Specifications](../../runtime/README.md) — Defines VM instruction dispatch, ARC heap tracking, quickening, and Cranelift JIT counters surfaced in `RunMetricsReport`.

### Used By / Referenced From
- [CLI Core Index](README.md) — Parent index categorizing telemetry reporting as a core CLI infrastructure module.
- [CLI Argument Dispatcher](dispatcher.md) — Parses `--metrics` on both the fast-path `solix run` parser and `clap` subcommands.
