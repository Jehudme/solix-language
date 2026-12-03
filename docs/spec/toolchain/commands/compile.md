# `solix compile` — Bytecode Container Compilation (`.slxb`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/compile.rs`](../../../../crates/solix-toolchain/src/commands/compile.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix compile` subcommand compiles Solix source files directly into a standalone `.slxb` bytecode container without invoking native Cargo/CMake builders or creating a `.slxp` ZIP archive. Implemented in [`crates/solix-toolchain/src/commands/compile.rs`](../../../../crates/solix-toolchain/src/commands/compile.rs), it supports two explicit subcommands—`solix compile source <FILES...>` for compiling individual `.slx` files or directories, and `solix compile package [PATH]` for compiling a `manifest.yaml` project's configured sources into `binaries.slxb`—as well as a top-level fallback (`solix compile <SOURCES...>`) that delegates directly to `compile source`.

During execution, `solix compile` constructs a `CompilationOptions` instance, ensures bundled first-party packages are available in the local store, attaches `ClientModuleSolver`, and runs `CompilationPipeline::for_profile(profile)` (or `CompilationPipeline::check()` when `--check` is passed). When compiling raw files via `compile source`, it also walks upward from the first source path (stopping at `.git` or the home directory) to inherit metadata, profile defaults, and dependencies from an enclosing `manifest.yaml` if one exists.

> [!NOTE]
> `solix compile` maps CLI flags directly onto `CompilationOptions` as specified in [Compilation Options](../../compilation/inputs/compilation_options.md) and emits binary containers conforming to [SLXB Format](../../compilation/outputs/slxb_format.md). For full project packaging with native Rust/C/C++ libraries and resources, use [`solix build`](build.md).

### Synopsis

```bash
solix compile [source] <FILES...> [OPTIONS]
solix compile package [PATH] [OPTIONS]
```

## Subcommands & Positional Inputs

In `solix compile source <FILES...>` (and the top-level `solix compile <SOURCES...>` fallback), the positional `<FILES>` / `<SOURCES>` argument accepts one or more `.slx` source files or directories; directories are walked recursively in sorted order to collect every `.slx` file. In `solix compile package [PATH]`, the optional positional `PATH` defaults to `"."`, locates `manifest.yaml`, resolves the target profile, collects all `.slx` files from the profile's `sources` directories, and maps profile optimization and debug-symbol settings onto the compiler pipeline.

By default, `compile source` writes its output binary to `<name>.slxb` in the current directory (deriving `<name>` from `--name`, the parent manifest's `configuration.name`, or `infer_root_package_from_sources`), whereas `compile package` writes `binaries.slxb` inside the project root. Both subcommands accept `-o` / `--output <PATH>` to override the destination `.slxb` path.

## Dependencies, Metadata & Store Controls

When compiling standalone sources via `compile` or `compile source`, additional inputs and dependencies can be supplied on the command line. Raw `.slx` source files or directories can be included via `--deps-source <PATH>` (which exposes the visible alias `--deps-file` on `compile source`), pre-built `.slxp` package archives via `--deps-package <SLXP>`, standalone `.slxb` binary containers via `--deps-binaries <SLXB>`, and local-store package requirements in `<name>@<version>` format via repeatable `-d` / `--deps <SPEC>` (aliased as `--dep`). On top-level `solix compile`, `-l` / `--deps-file <PATH>` (with visible alias `--lib`) also accepts `.slxb`, `.slxp`, or `.slxarc` library files for API extraction. Any dependencies declared in an enclosing `manifest.yaml` are merged automatically unless overridden by an explicit `--deps` entry with the same package name.

Package metadata for `compile source` is configured through `-n` / `--name <NAME>` (or `--name`), `-V` / `--version <VER>` (defaulting to `"0.1.0"`, or the parent manifest version when left at default), and `--description <TEXT>`. Both `compile source` and `compile package` accept `--profile <PROFILE>` (with `-p` also available on `compile package`), defaulting to `"release"` across `compile`, `compile source`, and `compile package`, as well as `--pkg-dir <DIR>` to override the local package store root (`~/.solix/packages/`). Passing `--no-verify` (with visible alias `--ignore-checksum`) bypasses SHA-256 checksum verification on resolved dependencies. On `compile source`, `--install` (with visible alias `--sync`) automatically installs the resulting `.slxb` into the local package store, and `-f` / `--force-install` (aliased as `--force`) overwrites an existing installation.

## Codegen, Linking & Diagnostic Flags

Code generation, linking, and binary layout are controlled by a shared set of flags across `compile`, `compile source`, and `compile package`. Passing `--kind <KIND>` explicitly sets the compilation target kind to `executable` or `library`, while `--jit <MODE>` stamps the Cranelift JIT compilation mode (`off`, `tiered`, or `eager`) into compiled functions. Metadata embedding and dead-code pruning are controlled by the mutually exclusive pairs `--embed-ast` / `--no-embed-ast` (which control whether `SLXAST01` export AST metadata is embedded so the binary can be imported by downstream packages; see [SLXAST Metadata](../../compilation/outputs/slxast_metadata.md)) and `--strip-dead-code` / `--no-strip-dead-code` (which enable or disable pre-emission AST dead-code pruning when an entrypoint is present). Passing `--disasm` writes a human-readable `.slxasm` disassembly file alongside the `.slxb` output; see [SLXASM Disassembly](../../compilation/outputs/slxasm_disassembly.md).

On `compile` and `compile source`, several additional tuning flags are available. The `-e` / `--entry <SYMBOL>` flag overrides the entry point function symbol (for example `main` or `sample_workspace::main`). The `--inline-threshold <N>` flag sets the statement-count threshold for `AstInlinerPhase` and defaults to `8`. Dependency linking is governed by `--link <MODE>` (`dynamic` by default, or `static`) and the shorthand `--static` flag, which forces `LinkMode::Static` to merge dependency bytecode into a self-contained binary. Finally, `--emit-api <PATH>` extracts the compiled binary's export manifest and writes a synthesized `.slx` API interface header to disk.

Diagnostic and telemetry output is controlled by `--check`, `--time`, and `--metrics [FORMAT]`. Passing `--check` runs `CompilationPipeline::check()` and exits after semantic validation without writing a `.slxb` file. Passing `--time` prints total wall-clock compilation time in milliseconds. Passing `--metrics` prints compiler throughput and per-phase microsecond timings in `text` format by default (when `--metrics` is passed with no value) or machine-readable `json` when `--metrics json` is specified; see [Telemetry](../cli/telemetry.md) for the JSON schema.

> [!CAUTION]
> Using `--no-verify` (`--ignore-checksum`) disables SHA-256 verification of dependency binaries and archives. Only use this flag in trusted local development environments.

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Parent CLI subcommand registry indexing all 19 `solix` commands.
- [CLI Dispatcher](../cli/dispatcher.md) — Documents top-level `clap` parsing and command routing.
- [Compilation Options](../../compilation/inputs/compilation_options.md) — Maps CLI compilation flags to `CompilationOptions` fields.
- [SLXB Format](../../compilation/outputs/slxb_format.md) — Specifies the emitted `.slxb` binary container layout.
- [SLXAST Metadata](../../compilation/outputs/slxast_metadata.md) — Explains the `SLXAST01` export metadata controlled by `--embed-ast` and `--no-embed-ast`.
- [SLXASM Disassembly](../../compilation/outputs/slxasm_disassembly.md) — Documents the `.slxasm` output produced by `--disasm`.
- [Telemetry](../cli/telemetry.md) — Defines the compiler metrics schema emitted by `--metrics`.

### Used By / Referenced From
- [Commands Index](README.md) — Lists `solix compile` as the direct `.slxb` bytecode compilation command.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Demonstrates standalone `.slx` compilation with `solix compile`.
