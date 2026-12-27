# CLI Core Specifications Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/main.rs`](../../../../crates/solix-toolchain/src/main.rs), [`crates/solix-toolchain/src/lib.rs`](../../../../crates/solix-toolchain/src/lib.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs), [`crates/solix-toolchain/src/assets.rs`](../../../../crates/solix-toolchain/src/assets.rs), [`crates/solix-toolchain/src/process.rs`](../../../../crates/solix-toolchain/src/process.rs), [`crates/solix-toolchain/src/telemetry.rs`](../../../../crates/solix-toolchain/src/telemetry.rs), [`crates/solix-toolchain/src/diagnostics.rs`](../../../../crates/solix-toolchain/src/diagnostics.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The CLI Core subsystem forms the foundational runtime harness of the `solix` binary in `crates/solix-toolchain`. Every command invocation enters through this layer, which parses arguments, renders compiler diagnostics via `miette`, resolves and materializes self-contained toolchain assets, locates external host executables safely across operating systems, and collects execution and compilation telemetry. Isolating these cross-cutting concerns from individual subcommand implementations ensures consistent exit-code handling, deterministic error formatting, and uniform platform behavior across Linux, macOS, and Windows.

When `solix` starts, the [CLI Argument Dispatcher](dispatcher.md) first attempts a zero-allocation-overhead fast path (`try_parse_fast_run_args`) for direct `solix run` invocations before falling back to full `clap` parsing and subcommand routing in `lib.rs::run`. Commands that compile or execute programs rely on [Compile & Run Telemetry](telemetry.md) to sample OS resource usage and serialize `--metrics` reports, while commands that invoke external tools such as Cargo, CMake, Docker, or VS Code delegate binary discovery and command construction to the [Subprocess Execution Helper](process_runner.md).

> [!NOTE]
> Self-contained distribution of the `solix` binary depends on [Compile-Time Embedded Assets](embedded_assets.md), which packs the standard library (`solixlib`), Python scaffolding/build scripts, the VS Code `.vsix` extension, and the offline HTML wiki portal into the executable via `build.rs` and materializes them on demand into `$SOLIX_HOME/cache/`.

## CLI Core Modules

| Component | Focus |
| :--- | :--- |
| [Dispatcher](dispatcher.md) | `try_parse_fast_run_args` fast path, `clap` routing for 19 subcommands, and `miette` diagnostics |
| [Process Runner](process_runner.md) | Cross-platform `PATH` discovery (`PATHEXT` / Windows safety) and `Command` construction |
| [Telemetry](telemetry.md) | Linux `/proc/self` resource sampling, `CompileMetricsReport`, and `RunMetricsReport` |
| [Embedded Assets](embedded_assets.md) | Compile-time packed assets, `SOLIX_FORCE_EMBEDDED_ASSETS`, and `$SOLIX_HOME/cache/` materialization |
| [Structured Logging](logging.md) | `SolixLogSubscriber` console + text/JSON file sinks, `--log-level`, `--log-file`, `--log-format`, `--deny-warnings` |

---

## References

### Uses / Redirects To
- [CLI Argument Dispatcher](dispatcher.md) — Specifies `try_parse_fast_run_args`, `Cli` / `Commands` `clap` parsing, `lib.rs::run` routing, and `render_diagnostics`.
- [Subprocess Execution Helper](process_runner.md) — Specifies `find_executable_in_search_paths`, `find_executable_in_path`, and `create_process_command` cross-platform wrapping.
- [Compile & Run Telemetry Reporter](telemetry.md) — Specifies `ProcessTelemetry`, `capture_process_telemetry`, `CompileMetricsReport`, and `RunMetricsReport`.
- [Compile-Time Embedded Assets](embedded_assets.md) — Specifies `build.rs` asset packing, `SOLIX_FORCE_EMBEDDED_ASSETS`, cache materialization, and first-run bootstrap triggers.
- [Commands Index](../commands/README.md) — Documents the 19 subcommands routed by the dispatcher.
- [Wiki Generator](../tools/wiki_generator.md) — Explains how static HTML documentation is staged for embedding and served by `solix wiki`.

### Used By / Referenced From
- [Toolchain Index](../README.md) — Parent toolchain specification index categorizing CLI Core alongside store, commands, tools, and services.
- [Commands Index](../commands/README.md) — References CLI Core helpers used across all 19 subcommand executors.
- [Installation Guide](../../../guide/01_installation.md) — Uses `solix --version` and bundled asset verification handled by the CLI entrypoint.
