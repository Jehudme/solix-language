# `solix lsp` — Language Server Protocol Daemon

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/lsp.rs`](../../../../crates/solix-toolchain/src/commands/lsp.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix lsp` subcommand starts the Solix Language Server Protocol (LSP) daemon, exposing compiler intelligence—live diagnostics, autocompletion, hover documentation, signature help, inlay hints, go-to-definition, find-references, semantic tokens, document symbols, rename refactoring, and formatting—to IDEs and code editors such as VS Code, Neovim, and Helix. Embedding the language server inside the `solix` CLI binary ensures that editor features always match the exact parser, type binder, and package resolver of the active toolchain.

Mechanically, `execute_lsp` initializes a `ClientModuleSolver` backed by the active package store directory, resolves the workspace root path, constructs a multi-threaded Tokio async runtime, and delegates to `solix_lsp::run_stdio_server`. All LSP JSON-RPC 2.0 frames are exchanged over standard input and standard output (`--stdio`), allowing editors to spawn `solix lsp` as a managed child process with zero port allocation or daemon management.

> [!NOTE]
> `solix lsp` is designed to be launched by IDE language-client extensions rather than invoked interactively by users. For the full JSON-RPC capability matrix, incremental document state, and resilient AST fallback behavior, see [LSP Protocol Index](../services/lsp/README.md).

## Synopsis & Transport Flags

```bash
solix lsp [--stdio] [PATH] [--pkg-dir <DIR>]
```

The `--stdio` flag selects standard input/output JSON-RPC transport and defaults to `true`. It is accepted explicitly for compatibility with standard editor launch configurations (such as VS Code's `LanguageClient` transport arguments, which commonly pass `["lsp", "--stdio"]`).

The optional `[PATH]` positional argument specifies the initial workspace root directory and defaults to `.` (the current working directory). When `[PATH]` is empty or `"."`, `execute_lsp` resolves `std::env::current_dir()` so the server begins with a canonical workspace root even before the client sends `initialize` workspace folders.

The `--pkg-dir <DIR>` flag overrides the local package store root directory (defaulting to `~/.solix/`) passed to `ClientModuleSolver::with_store_dir`. This allows editors working in isolated environments, CI containers, or custom toolchains to resolve `import` statements against a non-default package store.

## Usage Examples

Editor clients typically spawn the language server with explicit `--stdio` transport:

```bash
solix lsp --stdio
```

When testing against a workspace with a custom package store:

```bash
solix lsp --stdio /path/to/workspace --pkg-dir /opt/solix-store
```

## References

### Uses / Redirects To
- [Commands Index](README.md) — Lists `solix lsp` alongside peer CLI subcommands in the toolchain command catalog.
- [CLI Dispatcher](../cli/dispatcher.md) — Defines global CLI routing and clap argument parsing for `LspArgs`.
- [LSP Protocol Index](../services/lsp/README.md) — Specifies LSP 3.17 capabilities, incremental sync, and resilient AST analysis in `solix-lsp`.
- [Package Store](../store/package_store.md) — Defines the `~/.solix/packages/` layout queried by `ClientModuleSolver` when `--pkg-dir` is default or overridden.

### Used By / Referenced From
- [Commands Index](README.md) — Indexes `solix lsp` as the Language Server Protocol daemon command.
