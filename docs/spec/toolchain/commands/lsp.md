# `solix lsp` — Language Server Protocol Daemon

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/lsp.rs`](../../../../crates/solix-toolchain/src/commands/lsp.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The `solix lsp` subcommand starts the embedded Solix Language Server Protocol (LSP 3.17) daemon over standard input/output, exposing live diagnostics, completion, hover, signature help, inlay hints, go-to-definition, references, rename refactoring, semantic tokens, code actions, and formatting to IDEs such as VS Code, Neovim, and Helix.

> [!NOTE]
> `solix lsp` is launched automatically by IDE language-client extensions rather than typed interactively. For the full JSON-RPC capability matrix, debounced analysis, and workspace model, see [LSP Protocol Index](../services/lsp/README.md).

## Synopsis

```bash
solix lsp [PATH] [OPTIONS]
```

## Options & Flags

Positional arguments:
- `[PATH]`: Optional initial workspace root directory (default: `.`; resolved via `std::env::current_dir()` when empty or `.`).

| Flag / Alias | Value | Default | Description |
| :--- | :--- | :--- | :--- |
| `--stdio` | flag | `true` | Communicate using LSP JSON-RPC 2.0 framing over `stdin`/`stdout` (accepted explicitly for editor client compatibility). |
| `--pkg-dir` | `<DIR>` | `~/.solix/packages` | Override the local package store root directory passed to `ClientModuleSolver` for resolving `import` statements. |

## Behavioral Workflow

1. **Workspace & Store Initialization:** Resolves `[PATH]` to a canonical workspace root directory and initializes `ClientModuleSolver` against `--pkg-dir` (or `~/.solix/packages/`), loading `SLXAPI01` Light-AST metadata from installed `.slxb`/`.slxp` dependencies and providing standard `import` completions.
2. **Tokio Runtime & Stdio Server:** Spawns a multi-threaded Tokio async runtime and runs `solix_lsp::run_stdio_server`, reading Content-Length framed JSON-RPC messages from `stdin` and writing responses and notifications to `stdout`.
3. **Lifecycle & Exit Codes:** Runs until the client issues LSP `shutdown` followed by `exit` (or closes `stdin`), exiting with code `0` on clean shutdown and non-zero if runtime initialization or transport I/O fails fatally.

## Usage Examples

Launch the language server with explicit `--stdio` transport (standard VS Code / Neovim client invocation):

```bash
solix lsp --stdio
```

```text
(Reads Content-Length framed JSON-RPC 2.0 requests on stdin and writes responses on stdout)
```

Launch the language server targeting a specific workspace and isolated package store:

```bash
solix lsp /path/to/workspace --stdio --pkg-dir /opt/solix-store
```

```text
(Serves LSP 3.17 requests for /path/to/workspace using /opt/solix-store for package resolution)
```

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Lists `solix lsp` alongside peer CLI subcommands in the toolchain command catalog.
- [CLI Dispatcher](../cli/dispatcher.md) — Defines global CLI routing and clap argument parsing for `LspArgs`.
- [LSP Protocol Index](../services/lsp/README.md) — Specifies LSP 3.17 capabilities, incremental sync, and resilient AST analysis in `solix-lsp`.
- [Package Store](../store/package_store.md) — Defines the `~/.solix/packages/` layout queried by `ClientModuleSolver` when `--pkg-dir` is default or overridden.

### Used By / Referenced From
- [Commands Index](README.md) — Indexes `solix lsp` as the Language Server Protocol daemon command.
