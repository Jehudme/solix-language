# 03. CLI Overview

> [!TIP]
> This guide highlights everyday `solix` commands and essential starter options. For every flag, default, and internal contract, consult [Toolchain Architecture](../architecture/toolchain.md) and [CLI Commands](../spec/toolchain/commands/README.md).

The `solix` CLI is your single entry point for creating projects, managing dependencies, type-checking, compiling bytecode, executing packages, testing, formatting, and browsing offline documentation.

## Project Lifecycle

A typical workflow moves from scaffolding (`new` / `init`) and dependency management (`add` / `update`), through static validation (`check`), to building `.slxp` packages (`build`) or standalone `.slxb` bytecode (`compile`), then running (`run`), testing (`test`), and cleaning (`clean`).

| Task | Starter Command | Full Reference |
| :--- | :--- | :--- |
| Create a new package project | `solix new my_app` | [new](../spec/toolchain/commands/new.md) |
| Initialize `manifest.yaml` in current folder | `solix init` | [init](../spec/toolchain/commands/init.md) |
| Add a dependency | `solix add raylib@6.4.2` | [add](../spec/toolchain/commands/add.md) |
| Update dependencies & `solix.lock` | `solix update` | [update](../spec/toolchain/commands/update.md) |
| Type-check without emitting bytecode | `solix check` | [check](../spec/toolchain/commands/check.md) |
| Compile sources to `.slxb` | `solix compile source src/main.slx -o app.slxb` | [compile](../spec/toolchain/commands/compile.md) |
| Build `.slxp` package via `manifest.yaml` | `solix build --profile release` | [build](../spec/toolchain/commands/build.md) |
| Run the current project (or `.slxp`/`.slxb`/`.slx`) | `solix run` | [run](../spec/toolchain/commands/run.md) |
| Execute project `test_*` functions | `solix test` | [test](../spec/toolchain/commands/test.md) |
| Clean generated `build/` outputs | `solix clean` | [clean](../spec/toolchain/commands/clean.md) |

## Essential Build & Run Options

Rather than duplicating full flag tables, keep these high-value flags in mind:

- **Profiles:** `--profile <name>` selects the active `manifest.yaml` profile (`debug`, `release`, `test`, or any custom profile name).
- **Conditional flags:** `-D <NAME>` / `--flag <NAME>` (repeatable) activates `@Conditional("<NAME>")` blocks and declarations (`build`/`compile`).
- **JIT mode override:** `--jit off|tiered|eager` overrides `@Jit` recommendations and profile defaults (`build`, `compile`, `run`, `test`).
- **Structured logs & warnings:** `--log-level off|error|warn|info|debug|trace`, `--log-file <PATH>`, `--log-format text|json` (console logging stays active), and `--deny-warnings` (treat warnings as errors).
- **Build/compile outputs:** `--embed-ast` / `--no-embed-ast`, `--strip-dead-code` / `--no-strip-dead-code`, `--disasm`, `--kind`, `--platform`, `--target`, `--install`/`-i`, `--force`/`-f`, and `--check-env` (`build`/`compile` only).
- **Runtime diagnostics:** `--heap-size`, `--max-stack`, `--cycle-collector`, `--safe`, `--jit-strict`, `--jit-report`, `--metrics`, and `--no-verify` (`run`).

## Package Store & Utilities

| Task | Starter Command | Full Reference |
| :--- | :--- | :--- |
| Install `.slxp` package or binaries | `solix install build/release/my_app.slxp` | [install](../spec/toolchain/commands/install.md) |
| Remove an installed package | `solix uninstall my_app` | [uninstall](../spec/toolchain/commands/uninstall.md) |
| Export `.slxp` or standalone `.slxb` | `solix export package . -o dist/my_app.slxp` | [export](../spec/toolchain/commands/export.md) |
| List installed packages | `solix list` | [list](../spec/toolchain/commands/list.md) |
| Inspect metadata, API, or disassembly | `solix info app.slxb` | [info](../spec/toolchain/commands/info.md) |
| Format Solix source files (`--check` in CI) | `solix fmt src/` | [fmt](../spec/toolchain/commands/fmt.md) |
| Generate API docs from `///` comments | `solix doc` | [doc](../spec/toolchain/commands/doc.md) |
| Open bundled offline HTML docs | `solix wiki` | [wiki](../spec/toolchain/commands/wiki.md) |

Explicit subcommand forms also exist for `new package`/`new native`, `compile package`, `run package`/`run source`, `install package`/`install binaries`, `uninstall package`/`uninstall binaries`, and `export binaries`.

## IDE & Debugging Integration

> [!NOTE]
> `solix lsp` and `solix dap` are launched automatically by editor extensions over stdio/TCP rather than typed manually in a terminal. Their protocol contracts live under [Services Specs](../spec/toolchain/services/README.md).

---

## Next & Further Reading
- Next Tutorial: [04. Projects, Packages & Manifest](04_projects_and_manifest.md)
- Deep Reference: [Toolchain Architecture](../architecture/toolchain.md) · [Compilation Architecture](../architecture/compilation.md) · [Runtime Architecture](../architecture/runtime.md)
