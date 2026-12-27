# 02. Solix CLI Overview

> [!TIP]
> This guide highlights the everyday `solix` commands with their most essential arguments. For every flag, default, and internal mechanic, follow the specification links to [Toolchain Architecture](../architecture/toolchain.md) and [CLI Commands](../spec/toolchain/commands/README.md).

The `solix` CLI serves as your single entry point for creating projects, managing dependencies, type-checking, compiling bytecode, running packages, and browsing documentation. Rather than memorizing every option up front, start with the core commands below and consult the linked command specs whenever you need advanced flags.

## Project Lifecycle

A typical Solix workflow moves from scaffolding a project (`new` or `init`) and adding dependencies (`add`), through fast static validation (`check`), to building distributable `.slxp` packages (`build`) or standalone `.slxb` bytecode (`compile`). You can then execute programs with `run`, run unit tests with `test`, and remove generated artifacts with `clean`.

| Task | Starter Command | Full Reference |
| :--- | :--- | :--- |
| Create a new package project | `solix new my_app` | [new](../spec/toolchain/commands/new.md) |
| Initialize `manifest.yaml` in current folder | `solix init` | [init](../spec/toolchain/commands/init.md) |
| Add a dependency | `solix add <pkg>@<ver>` | [add](../spec/toolchain/commands/add.md) |
| Type-check without emitting bytecode | `solix check` | [check](../spec/toolchain/commands/check.md) |
| Compile sources to `.slxb` | `solix compile source src/main.slx -o app.slxb` | [compile](../spec/toolchain/commands/compile.md) |
| Build `.slxp` package via `manifest.yaml` | `solix build` | [build](../spec/toolchain/commands/build.md) |
| Run the current project (or a `.slxp`/`.slxb`/`.slx`) | `solix run` | [run](../spec/toolchain/commands/run.md) |
| Execute project `test_*` functions | `solix test` | [test](../spec/toolchain/commands/test.md) |
| Clean generated `build/` outputs | `solix clean` | [clean](../spec/toolchain/commands/clean.md) |

## IDE & Debugging Setup

Solix ships a built-in Language Server (`solix lsp`) and Debug Adapter (`solix dap`) for completions, diagnostics, hover docs, go-to-definition, and breakpoint debugging. Install the bundled editor integration with:

```bash
solix install --vscode
```

> [!NOTE]
> `solix lsp` and `solix dap` are launched automatically by editor extensions over stdio/TCP rather than typed manually in a terminal. Their protocol contracts are documented under [Services Specs](../spec/toolchain/services/README.md).

## Package Store & Utilities

Beyond building and running code, `solix` manages your local `~/.solix/` package store (`install`, `uninstall`, `list`, `export`), inspects compiled binaries (`info`), formats source files (`fmt`), generates API reference pages from `///` doc comments (`doc`), and launches the bundled offline documentation portal (`wiki`).

| Task | Starter Command | Full Reference |
| :--- | :--- | :--- |
| Install `.slxp` package or `--vscode` | `solix install build/release/my_app.slxp` | [install](../spec/toolchain/commands/install.md) |
| Remove an installed package | `solix uninstall my_app` | [uninstall](../spec/toolchain/commands/uninstall.md) |
| Export `.slxp` or standalone `.slxb` | `solix export package . -o dist/` | [export](../spec/toolchain/commands/export.md) |
| List installed packages & binaries | `solix list` | [list](../spec/toolchain/commands/list.md) |
| Inspect binary metadata or disassembly | `solix info app.slxb` | [info](../spec/toolchain/commands/info.md) |
| Format Solix source files | `solix fmt src/` | [fmt](../spec/toolchain/commands/fmt.md) |
| Generate API docs from `///` comments | `solix doc` | [doc](../spec/toolchain/commands/doc.md) |
| Open bundled offline HTML docs | `solix wiki` | [wiki](../spec/toolchain/commands/wiki.md) |

> [!NOTE]
> Background IDE integration protocols are launched automatically by editor extensions rather than typed manually in a terminal; their contracts are documented separately under [Services Specs](../spec/toolchain/services/README.md).

---

## Next & Further Reading
- Next Tutorial: [Hello World Project](03_hello_world.md)
- Deep Reference: [Toolchain Architecture](../architecture/toolchain.md) · [Compilation Architecture](../architecture/compilation.md) · [Runtime Architecture](../architecture/runtime.md)
