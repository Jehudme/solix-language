# `solix run` — Virtual Machine & JIT Execution

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/run.rs`](../../../../crates/solix-toolchain/src/commands/run.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix run` command is the primary execution driver of the Solix toolchain, responsible for launching compiled `.slxb` bytecode containers, packaged `.slxp` archives, project directories, installed store packages, or raw `.slx` source files inside the Solix Register Virtual Machine. Rather than forcing developers into separate compile-and-execute workflows during iteration, `solix run` unifies precompiled container loading with on-the-fly in-memory compilation and automatic archive extraction, while exposing fine-grained runtime controls over heap capacity, call-stack depth, cycle collection, Cranelift JIT tiers, and telemetry reporting.

Mechanically, the driver partitions incoming targets by file extension or package specifier, bootstraps bundled first-party packages into the local store when needed, and constructs a [`RuntimeOptions`](../../runtime/embedding/runtime_options.md) configuration before instantiating [`VirtualMachine`](../../runtime/embedding/virtual_machine.md). When given `.slxp`, `.slxarc`, or `.slxpac` containers, it extracts embedded native libraries and `resources/` assets into a temporary run directory, mounts all primary and secondary `.slxb` programs, and resolves the entrypoint from explicit flags, `manifest.yaml` profile metadata, or baked binary headers. When given `.slx` source files, it runs `CompilationPipeline::standard()` in memory—honoring any parent `manifest.yaml` dependencies and profile settings—and feeds the resulting `BinaryProgram` directly into the VM without writing intermediate binaries to disk.

> [!NOTE]
> For VM instruction dispatch, `@init` static initialization ordering, and bytecode quickening semantics once `solix run` hands off execution, see [Virtual Machine](../../runtime/embedding/virtual_machine.md) and [Runtime Options](../../runtime/embedding/runtime_options.md).

Because Solix enforces deterministic Automatic Reference Counting (ARC) paired with a configurable Bacon–Rajan cycle collector, `solix run` also acts as the operational control plane for runtime memory limits and verification gates. By default, every loaded dependency and native library undergoes SHA-256 checksum validation before execution, and any runtime trap or entrypoint mismatch surfaces structured diagnostics (`[E0301]`, `[E0341]`, `[R0008]`) alongside optional JSON or text telemetry.

## Synopsis & Execution Modes

```bash
solix run [BINARIES...] [OPTIONS] [-- <PROGRAM_ARGS>...]
solix run package <PACKAGE> [OPTIONS] [-- <PROGRAM_ARGS>...]
solix run source <SOURCES>... [OPTIONS] [-- <PROGRAM_ARGS>...]
```

`solix run` supports three invocation forms governed by `RunArgs`, `RunPackageArgs`, and `RunSourceArgs` in [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs). In direct mode (`solix run [BINARIES...]`), the driver accepts one or more `.slxb` binaries, `.slxp`/`.slxarc`/`.slxpac` archives, or `.slx` source files. If no positional targets are supplied and the current working directory contains `manifest.yaml`, `manifest.yml`, or `manifest.toml`, `solix run` automatically delegates to `solix run package .`; otherwise it aborts with an error stating that no binary container or source files were provided. If a single positional argument does not exist on disk and resembles a package specifier (containing `:`, `@`, or lacking a recognized container/source extension), the driver parses it as `<name>[:profile][@version]`, ensures bundled packages are installed, and resolves the highest matching semantic version from the local [Package Store](../store/package_store.md).

In `solix run package <PACKAGE>` mode, the `<PACKAGE>` positional argument points either to a `.slxp` archive file or to a project directory containing `manifest.yaml`. When `<PACKAGE>` is a directory, the driver checks for prebuilt artifacts under `build/<profile>/<name>.slxp`, `build/<profile>/<name>.slxarc`, or `binaries.slxb`; if none exist, it invokes `execute_build` automatically for the resolved profile (defaulting to `release`) before executing the resulting archive. The entrypoint defaults to the manifest's configured entrypoint unless overridden via `--entry`.

In `solix run source <SOURCES>...` mode, one or more `.slx` files are required and compiled on-the-fly into an in-memory `BinaryProgram` with export AST emission disabled. If a parent `manifest.yaml` is discovered above the first source file, `solix run source` inherits its package name, version, profile link mode, `inline_threshold`, debug symbols, bytecode optimization level, JIT mode, and declared dependencies. Any arguments placed after `--` (`PROGRAM_ARGS`) are forwarded verbatim to the guest program's `Main::main` entrypoint.

## Target, Compilation & Linking Flags

Several flags control how `solix run` locates, compiles, and verifies code before the VM begins executing instructions. These options bridge [CLI Dispatcher](../cli/dispatcher.md) argument parsing with both the compilation pipeline and the module solver.

The `-l, --lib <PATH>` flag (available on `run` and `run source`, and repeatable) mounts additional libraries alongside the primary target. Depending on the file extension, shared native libraries (`.so`, `.dll`, `.dylib`) are registered directly with `RuntimeOptions::with_native_library`, `.slxp`/`.slxarc`/`.slxpac` archives are extracted into a temporary run cache so both their native libraries and bytecode programs are mounted, and standalone `.slxb` containers are deserialized and added as dependency binaries. The `-e, --entry <SYMBOL>` flag (available across all three modes) overrides the default `Main::main` or manifest-configured entrypoint symbol, raising `[E0301]` if the requested symbol is absent from the loaded program.

The `-p, --profile <PROFILE>` flag selects the target build profile (such as `release`, `debug`, or `test`) when resolving installed package specs, building a package directory, or inheriting settings from a parent `manifest.yaml` in source mode; when omitted, package resolution and directory builds default to `release`. The `--inline-threshold <LIMIT>` flag (available on `run` and `run source`, defaulting to `8`) sets the statement count threshold for `AstInlinerPhase` during on-the-fly source compilation, though a parent manifest profile's `inline_threshold` takes precedence when present. The `--pkg-dir <DIR>` flag overrides the local package store root directory passed to `ClientModuleSolver` and `PackageRegistry`, allowing isolated testing against custom stores.

> [!CAUTION]
> Passing `--no-verify` (or its visible alias `--ignore-checksum`) disables cryptographic SHA-256 verification for dependencies and native libraries in both compilation and runtime loading. The driver prints a warning to `stderr` whenever checksum validation is bypassed; never use this flag in production or untrusted environments.

## Virtual Machine, Memory & Telemetry Flags

Runtime resource bounds, JIT compilation, and diagnostic reporting are governed by a uniform set of VM flags shared across `run`, `run package`, and `run source`.

The `--heap-size <SIZE>` flag sets the virtual heap capacity limit and defaults to `32MB`. Its parser accepts integer byte counts as well as case-insensitive `B`, `KB`, `MB`, and `GB` suffixes. The `--max-stack <FRAMES>` flag caps the VM call stack depth at `1024` frames by default to guard against unbounded recursion traps.

Memory reclamation for cyclic object graphs is tuned through three flags. The `--cycle-collector <MODE>` flag defaults to `on` and accepts `on`, `off`, `true`, `false`, `1`, or `0` to enable or disable the Bacon–Rajan (2001) cycle collector. The `--cycle-threshold <COUNT>` flag defaults to `1024` candidate roots before triggering a collection pass; passing `0` is rejected immediately with `[E0341]` as specified in [Cycle Config Error](../../runtime/errors/cycle_config.md). The optional `--cycle-budget-us <MICROSEC>` flag establishes a per-pass microsecond time budget after which remaining cycle roots are deferred to preserve interactive frame or request latency.

Execution safety and JIT behavior are controlled by `--safe` and `--jit <MODE>`. Enabling `--safe` activates defensive bounds-checked execution and invariant validation inside the VM. The `--jit <MODE>` flag accepts `off`, `tiered`, or `eager` to override per-function Cranelift JIT metadata across the entire run; when omitted, the VM honors the JIT mode stamped into each compiled function.

For observability, `-v, --verbose` (aliased as `--gc-stats`) prints an execution summary after the program exits containing the exit code, `last_return_value`, and the result of `vm.verify_clean_memory()` to report whether zero guest leaks remain. The `--metrics [FORMAT]` flag enables runtime metrics tracking and emits a structured breakdown covering process wall time, pure VM execution time, binary load time, peak virtual heap bytes, peak host OS RSS, heap amplification ratio, allocation/deallocation counts, active leaks, dispatched instructions, peak stack depth, quickened instructions, and JIT compilation statistics. Passing `--metrics` without a value defaults to `text`, while `--metrics json` serializes a `RunMetricsReport` JSON object via [Telemetry](../cli/telemetry.md).

## References

### Uses / Redirects To
- [Commands Index](README.md) — Lists all 19 Solix CLI subcommands and links to each command specification.
- [CLI Dispatcher](../cli/dispatcher.md) — Documents global CLI parsing, subcommand routing, and `--version` handling.
- [Telemetry](../cli/telemetry.md) — Defines the `RunMetricsReport` JSON and text schemas emitted by `--metrics`.
- [Package Store](../store/package_store.md) — Specifies the local `~/.solix/packages/` layout used to resolve package specifiers.
- [Runtime Options](../../runtime/embedding/runtime_options.md) — Details how VM heap limits, JIT modes, native libraries, and cycle collector parameters are represented.
- [Virtual Machine](../../runtime/embedding/virtual_machine.md) — Specifies VM initialization, `@init` ordering, bytecode execution, and leak verification.
- [Cycle Config Error](../../runtime/errors/cycle_config.md) — Documents the `[E0341]` error raised when `--cycle-threshold` is zero.
- [Runtime Traps](../../runtime/errors/runtime_traps.md) — Documents runtime trap codes such as `[R0008]` when no valid entrypoint exists.

### Used By / Referenced From
- [Commands Index](README.md) — Indexes `solix run` as the primary VM and JIT execution command.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introduces `solix run` in the user-facing CLI walkthrough.
