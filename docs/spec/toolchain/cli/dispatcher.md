# CLI Argument Dispatcher

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/main.rs`](../../../../crates/solix-toolchain/src/main.rs), [`crates/solix-toolchain/src/lib.rs`](../../../../crates/solix-toolchain/src/lib.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs), [`crates/solix-toolchain/src/diagnostics.rs`](../../../../crates/solix-toolchain/src/diagnostics.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The CLI Argument Dispatcher is the primary process entrypoint for the `solix` binary, responsible for parsing command-line invocations, routing all 19 subcommands to their Rust executors, propagating process exit codes, and rendering structured compiler diagnostics to standard error. Every invocation begins in `crates/solix-toolchain/src/main.rs`, which first attempts a lightweight fast-path parse for direct `solix run` calls via `try_parse_fast_run_args` before falling back to the full `clap` parser defined in `crates/solix-toolchain/src/cli.rs`.

This dual-path design exists to minimize startup latency for tight edit-compile-run loops and benchmarked VM executions without sacrificing the rich help text, conflict validation, and nested subcommand ergonomics provided by `clap`. When `try_parse_fast_run_args` declines an invocation—such as for `--help`, `--version`, nested `run package`/`run source` forms, or any other subcommand—`Cli::parse()` constructs the strongly typed `Commands` enum and hands it to `solix_toolchain::run` in `crates/solix-toolchain/src/lib.rs`.

> [!NOTE]
> Individual flag contracts and execution semantics for each of the 19 `Commands` variants are documented in the [Commands Index](../commands/README.md). Compilation and VM execution internals are delegated to the [Compilation Specifications](../../compilation/README.md) and [Runtime Specifications](../../runtime/README.md).

Across both paths, `main` enforces uniform process termination semantics: returning `Ok(exit_code)` exits immediately via `std::process::exit(exit_code)`, whereas any `Err(error)` prints `Error: {error:?}` to standard error and terminates with exit code `1`. Compiler diagnostics encountered during `compile`, `build`, `check`, `test`, or `run` are formatted prior to error return by `render_diagnostics` in `crates/solix-toolchain/src/diagnostics.rs`.

## Fast-Path Execution Dispatch (`try_parse_fast_run_args`)

Before initializing `clap::Parser`, `main` calls `try_parse_fast_run_args()`, which iterates over `std::env::args_os()` with a `peekable` cursor. The fast path immediately returns `None` if the executable name is missing, if the first argument is not `"run"`, or if any argument fails UTF-8 conversion via `to_str()`. It initializes a `RunArgs` struct with canonical VM defaults (`heap_size = "32MB"`, `max_stack = 1024`, `inline_threshold = 8`, `cycle_collector = "on"`, and `cycle_threshold = 1024`) and scans remaining tokens linearly.

Positional arguments encountered before `--` are appended to `run_args.binaries`, unless the token equals `"package"` or `"source"`, in which case `try_parse_fast_run_args` returns `None` so `clap` can dispatch the nested `RunSubcommand::Package` or `RunSubcommand::Source` parser. Once `--` is encountered, all subsequent arguments are pushed verbatim into `run_args.args` and forwarded to the Solix application entrypoint.

> [!IMPORTANT]
> The fast-path parser enforces mutual exclusion among `--test`, `--debug`, and `--release` shorthand flags, returning `None` if more than one is supplied so `clap` emits its standard conflict diagnostic. It likewise returns `None` if `run_args.binaries` remains empty at the end of the scan, ensuring `solix run` with no targets falls through to `clap` usage output.

Option flags are accepted in both `--flag=value` and `--flag value` forms for `--lib` (`-l`), `--entry` (`-e`), `--profile` (`-p`), `--inline-threshold`, `--heap-size`, `--max-stack`, `--cycle-collector` (`on`, `off`, `true`, `false`, `1`, `0`), `--cycle-threshold`, `--cycle-budget-us`, `--jit` (`off`, `tiered`, `eager`), `--metrics` (optional `text` or `json`, defaulting to `"text"` when omitted or followed by a non-format token), and `--pkg-dir`. Boolean switches handled directly include `--safe`, `--jit-strict`, `--verbose` (`-v`, `--gc-stats`), and `--no-verify` (`--ignore-checksum`). Any unrecognized flag—including `--help` and `--version`—returns `None` and delegates seamlessly to `Cli::parse()`.

## Root `clap` Parser & Subcommand Routing

When `try_parse_fast_run_args()` returns `None`, `main` invokes `Cli::parse()` on the root `Cli` struct (`name = "solix"`, `version` from `Cargo.toml`, `author = "Jehud Metellus"`). The `Commands` enum defines 19 top-level variants: `New`, `Compile`, `Build`, `Run`, `Info`, `Install`, `Uninstall`, `List`, `Export`, `Lsp`, `Dap`, `Fmt`, `Doc`, `Wiki`, `Clean`, `Check`, `Test`, `Init`, and `Add`. Several variants (`New`, `Compile`, `Run`, `Install`, `Uninstall`, `Export`) use `#[command(args_conflicts_with_subcommands = true)]` or nested `#[command(subcommand)]` enums (`NewSubcommand`, `CompileSubcommand`, `RunSubcommand`, `InstallSubcommand`, `UninstallSubcommand`, `ExportSubcommand`) to support both direct positional targets and explicit `package`/`source`/`binaries`/`native` sub-workflows.

The library entrypoint `solix_toolchain::run(cli: Cli) -> anyhow::Result<i32>` matches `cli.command` and invokes the corresponding `execute_*` function in `commands/`. Subcommands whose operational result carries a meaningful process exit status—specifically `Commands::Run`, `Commands::Fmt` (exiting `1` under `--check` when files need formatting), `Commands::Check`, and `Commands::Test`—return their `i32` status code directly. All other subcommands return `Ok(0)` upon completing without error.

## Diagnostic Rendering & Cross-Architecture Delegation

When compilation-backed commands encounter syntax, semantic, or linking errors, they invoke `render_diagnostics(source_names, sources, diagnostics)` from `crates/solix-toolchain/src/diagnostics.rs`. For each `CompilationDiagnostic`, `render_diagnostics` inspects `diagnostic.source_id()` to look up the corresponding file name and source text in `source_names` and `sources`, falling back to the first entry in those slices when no specific `source_id` is present.

If a non-empty file name is resolved, the diagnostic is wrapped in `miette::Report::new(diagnostic.clone()).with_source_code(NamedSource::new(file_name, file_src.to_string()))` and printed to standard error; otherwise it is printed as a standalone `miette::Report`. Diagnostic codes, span generation, and phase invariants are specified in the [Compilation Specifications](../../compilation/README.md), while execution-time traps and exit semantics are governed by the [Runtime Specifications](../../runtime/README.md).

---

## References

### Uses / Redirects To
- [Commands Index](../commands/README.md) — Documents the 19 `Commands` variants, nested subcommands, and per-command flags parsed by `cli.rs`.
- [Run Command](../commands/run.md) — Details `RunArgs`, `RunPackageArgs`, and `RunSourceArgs` executed by both `try_parse_fast_run_args` and `Cli::parse()`.
- [Compile & Run Telemetry Reporter](telemetry.md) — Explains the `--time` and `--metrics [text|json]` structures populated by `compile` and `run`.
- [Compile-Time Embedded Assets](embedded_assets.md) — Explains first-run bundled package bootstrapping and offline asset resolution invoked by toolchain commands.
- [Compilation Specifications](../../compilation/README.md) — Defines `CompilationDiagnostic` codes and compiler pipeline stages invoked by `compile`, `build`, `check`, and `test`.
- [Runtime Specifications](../../runtime/README.md) — Defines VM execution semantics, heap limits, cycle collector flags, and JIT modes passed through `RunArgs`.

### Used By / Referenced From
- [CLI Core Index](README.md) — Parent index grouping the dispatcher with process execution, telemetry, and embedded asset modules.
- [Commands Index](../commands/README.md) — Relies on the dispatcher for argument parsing, subcommand routing, and exit-code propagation.
- [Installation Guide](../../../guide/01_installation.md) — References `solix --version` handled by the root `Cli` parser.
