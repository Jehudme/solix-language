# `solix dap` — Debug Adapter Protocol Server

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/dap.rs`](../../../../crates/solix-toolchain/src/commands/dap.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix dap` subcommand launches the Solix Debug Adapter Protocol (DAP) server, enabling interactive source-level debugging in VS Code and other DAP-compliant clients. Through `solix_dap`, debuggers can set line breakpoints, step through Solix statements (`next`, `stepIn`, `stepOut`), inspect call-stack frames and local register bindings, traverse ARC heap objects, and evaluate Watch expressions against a live virtual machine session.

Mechanically, `execute_dap` resolves the optional workspace root directory `[PATH]`, initializes a Tokio async runtime, and delegates to `solix_dap::run_dap_server(args.port, root_path)`. Depending on whether `--port` is supplied, the adapter communicates either over standard input/output (`--stdio`, the default for local editor-managed debug sessions) or binds a TCP listener for remote debugger attachments.

> [!NOTE]
> `solix dap` is intended to be spawned by IDE debug extensions (such as the Solix VS Code extension) rather than invoked manually. For the full DAP request lifecycle, launch configuration schema, and VM debug hook integration, see [DAP Protocol Index](../services/dap/README.md).

## Synopsis & Transport Flags

```bash
solix dap [--stdio] [--port <PORT>] [PATH]
```

The `--stdio` flag selects standard input/output transport for DAP JSON messages and defaults to `true`. Passing `--stdio` explicitly is supported for compatibility with IDE debug adapter configurations.

The `--port <PORT>` flag switches the adapter from stdio transport to a TCP server listening on the specified 16-bit port (`u16`), enabling remote or out-of-process debugger connections when an editor attaches over a socket rather than piping stdin/stdout.

The optional `[PATH]` positional argument specifies the project root directory and defaults to `.` (the current working directory). When `[PATH]` is empty or `"."`, `execute_dap` resolves `std::env::current_dir()` before starting `solix_dap::run_dap_server` so relative source paths and `manifest.yaml` lookups resolve against the active project.

## Usage Examples

Standard local debug adapter launch used by IDE extensions over stdio:

```bash
solix dap --stdio
```

Launching the debug adapter as a TCP listener for remote client attachment:

```bash
solix dap --port 4711 /path/to/project
```

## References

### Uses / Redirects To
- [Commands Index](README.md) — Lists `solix dap` alongside peer CLI subcommands in the toolchain command catalog.
- [CLI Dispatcher](../cli/dispatcher.md) — Defines global CLI routing and clap argument parsing for `DapArgs`.
- [DAP Protocol Index](../services/dap/README.md) — Specifies DAP protocol handlers, breakpoint controller state, and VM debug hooks in `solix-dap`.

### Used By / Referenced From
- [Commands Index](README.md) — Indexes `solix dap` as the Debug Adapter Protocol server command.
