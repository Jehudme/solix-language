# CLI Subcommands Reference Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix` command-line interface is the unified developer entrypoint for scaffolding Solix projects, managing local dependencies, type-checking source trees, compiling bytecode binaries, packaging multi-platform archives, executing programs on the virtual machine, and hosting IDE language and debug servers. Rather than splitting responsibilities across separate wrapper scripts or auxiliary binaries, all 20 subcommands are defined declaratively in `enum Commands` inside [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) using `clap` derive parsers and dispatched from a single Rust executable.

Every subcommand shares a consistent operational model: project-oriented commands discover `manifest.yaml` (walking upward when needed while stopping at `.git` or home directory boundaries), resolve dependencies against the local package store under `~/.solix/packages/`, and delegate heavy lifting to the `solix-compilation` and `solix-runtime` workspace crates. For details on top-level binary invocation, `--version` metadata, and argument routing, consult the [CLI Dispatcher](../cli/dispatcher.md) specification; for how local packages and caches are laid out on disk, see the [Package Store](../store/package_store.md) specification.

> [!NOTE]
> Subcommands that compile, check, or build Solix code delegate their semantic and codegen stages to the [Compilation Pipeline](../../compilation/pipeline/README.md), while execution subcommands (`run`, `test`) instantiate the virtual machine described in the [Runtime Architecture](../../../architecture/runtime.md).

## Subcommand Registry (20 Commands)

| Command | Summary |
| :--- | :--- |
| [`solix new`](new.md) | Scaffolds new declarative Solix packages and dual-mode Rust, C, or C++ native subprojects. |
| [`solix init`](init.md) | Initializes a `manifest.yaml` inside an existing directory without overwriting existing sources. |
| [`solix add`](add.md) | Resolves a package requirement in the local store and registers its `DependencySpec` in `manifest.yaml`. |
| [`solix update`](update.md) | Refreshes declared dependencies (`github:`, `path:`, or store) and updates `solix.lock` SHA-256 pins. |
| [`solix check`](check.md) | Runs dependency resolution, lexing, parsing, and semantic binding over a project profile without emitting bytecode. |
| [`solix compile`](compile.md) | Compiles raw `.slx` source files or a manifest package directly into a `.slxb` bytecode container. |
| [`solix build`](build.md) | Executes the full declarative `manifest.yaml` pipeline, native Cargo/CMake builds, and `.slxp` packaging. |
| [`solix run`](run.md) | Executes `.slxb` binaries, `.slxp` packages, or on-the-fly `.slx` sources on the Solix VM and JIT. |
| [`solix test`](test.md) | Builds the `test` profile and executes discovered zero-argument `test_*` functions or test entrypoints. |
| [`solix clean`](clean.md) | Removes `build/` output directories or intermediate `build/.cache/` artifacts with dry-run support. |
| [`solix install`](install.md) | Installs `.slxp` packages, standalone `.slxb` binaries, bundled stdlib packages, or the VS Code extension. |
| [`solix uninstall`](uninstall.md) | Removes installed packages or binaries from the local store with exact version and profile matching. |
| [`solix export`](export.md) | Exports a built `.slxp` package bundle or standalone `.slxb` binary to a chosen destination path. |
| [`solix list`](list.md) | Lists, filters, sorts, and optionally serializes to JSON all packages in the local store. |
| [`solix info`](info.md) | Inspects container metadata, export manifests, reconstructed `.slx` API headers, and bytecode disassembly. |
| [`solix fmt`](fmt.md) | Formats Solix source files according to official style conventions or verifies formatting in CI. |
| [`solix doc`](doc.md) | Generates static HTML or Markdown API documentation from Solix source doc comments. |
| [`solix wiki`](wiki.md) | Opens, searches, or exports the bundled offline Solix documentation portal. |
| [`solix lsp`](lsp.md) | Launches the Language Server Protocol (LSP 3.17) daemon over stdio for editor integration. |
| [`solix dap`](dap.md) | Launches the Debug Adapter Protocol (DAP) server over stdio or TCP for interactive debugging. |

---

## References

### Uses / Redirects To
- [`solix new`](new.md) — Documents project and dual-mode native subproject scaffolding.
- [`solix init`](init.md) — Documents non-destructive `manifest.yaml` initialization in existing directories.
- [`solix add`](add.md) — Documents dependency resolution and `manifest.yaml` registration.
- [`solix check`](check.md) — Documents semantic and dependency verification without bytecode emission.
- [`solix compile`](compile.md) — Documents direct `.slxb` bytecode compilation for sources and packages.
- [`solix build`](build.md) — Documents declarative project builds, native compilation, and `.slxp` packaging.
- [`solix run`](run.md) — Documents virtual machine and Cranelift JIT execution for binaries, packages, and sources.
- [`solix test`](test.md) — Documents test discovery and execution under the `test` profile.
- [`solix clean`](clean.md) — Documents build artifact and intermediate cache cleanup.
- [`solix install`](install.md) — Documents local store, bundled stdlib, and VS Code extension installation.
- [`solix uninstall`](uninstall.md) — Documents exact package and binary removal from the local store.
- [`solix export`](export.md) — Documents exporting `.slxp` packages and `.slxb` binaries.
- [`solix list`](list.md) — Documents local package store inventory, filtering, and sorting.
- [`solix info`](info.md) — Documents binary container inspection, API extraction, and disassembly.
- [`solix fmt`](fmt.md) — Documents official Solix source code formatting.
- [`solix doc`](doc.md) — Documents static HTML and Markdown API documentation generation.
- [`solix wiki`](wiki.md) — Documents launching and exporting the bundled offline documentation portal.
- [`solix lsp`](lsp.md) — Documents the Language Server Protocol daemon.
- [`solix dap`](dap.md) — Documents the Debug Adapter Protocol server.
- [CLI Dispatcher](../cli/dispatcher.md) — Specifies top-level `clap` parsing and command dispatch.

### Used By / Referenced From
- [Toolchain Index](../README.md) — Parent toolchain specification directory linking to the command reference.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introductory user guide introducing the core CLI workflow.
- [CLI Lifecycle Runner](../../cicd/verification/cli_lifecycle_runner.md) — End-to-end CI verification harness exercising these subcommands.
