# `solix dap` — Debug Adapter Protocol Server

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/dap.rs`](../../../../crates/solix-toolchain/src/commands/dap.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The `solix dap` subcommand starts the Solix Debug Adapter Protocol (DAP) server over stdio or TCP, enabling interactive source-level debugging—line/conditional/hit-count/logpoint breakpoints, statement stepping, call-stack inspection, ARC object traversal, and Watch expression evaluation—in VS Code and other DAP-compliant IDEs.

> [!NOTE]
> `solix dap` is spawned automatically by IDE debug extensions rather than invoked manually. For the full DAP lifecycle, launch schema, and VM debug hook protocol, see [DAP Protocol Index](../services/dap/README.md).

## Synopsis

```bash
solix dap [PATH] [OPTIONS]
```

## Options & Flags

Positional arguments:
- `[PATH]`: Optional project root directory used to resolve relative source paths and `manifest.yaml` (default: `.`, resolved via `std::env::current_dir()`).

| Flag / Alias | Value | Default | Description |
| :--- | :--- | :--- | :--- |
| `--stdio` | flag | `true` | Communicate using DAP Content-Length framed JSON over `stdin`/`stdout`. |
| `--port` | `<u16>` | `None` | Switch from stdio transport to a TCP listener bound on `127.0.0.1:<PORT>` for socket-based or remote debugger clients. |

## Behavioral Workflow

1. **Root Resolution & Runtime Startup:** Resolves `[PATH]` to a canonical workspace root directory, constructs a Tokio async runtime, and invokes `solix_dap::run_dap_server(args.port, root_path)`.
2. **Transport Selection:** When `--port` is omitted, serves DAP JSON frames over `stdin`/`stdout`. When `--port <PORT>` is provided, binds a TCP listener on the specified port and accepts client connections (which is how the VS Code extension connects via `DebugAdapterServer`).
3. **Session Termination & Exit Codes:** Terminates cleanly with exit code `0` upon receiving a DAP `disconnect` or `terminate` sequence (or EOF on stdio), and exits non-zero if binding the TCP port or initializing the async runtime fails.

## Usage Examples

Launch the debug adapter over stdio transport:

```bash
solix dap --stdio
```

```text
(Reads Content-Length framed DAP requests on stdin and emits responses/events on stdout)
```

Launch the debug adapter listening on a local TCP port for an external IDE client:

```bash
solix dap /path/to/project --port 4711
```

```text
Solix DAP server listening on 127.0.0.1:4711
```

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Lists `solix dap` alongside peer CLI subcommands in the toolchain command catalog.
- [CLI Dispatcher](../cli/dispatcher.md) — Defines global CLI routing and clap argument parsing for `DapArgs`.
- [DAP Protocol Index](../services/dap/README.md) — Specifies DAP protocol handlers, breakpoint controller state, and VM debug hooks in `solix-dap`.

### Used By / Referenced From
- [Commands Index](README.md) — Indexes `solix dap` as the Debug Adapter Protocol server command.
