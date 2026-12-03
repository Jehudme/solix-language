# DAP Server & Message Transport

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-dap/src/server.rs`](../../../../../crates/solix-dap/src/server.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix-dap` server implements the Debug Adapter Protocol (DAP) transport and request-dispatch loop in [`server.rs`](../../../../../crates/solix-dap/src/server.rs), enabling IDE clients and terminal debuggers to control Solix program execution over standard input/output or a local TCP socket. Entry occurs through `run_dap_server_blocking`, which is invoked by the [DAP Command](../../commands/dap.md) and wraps the underlying byte streams in `dap::server::Server` for JSON-RPC `Content-Length` header framing.

Once a client connects, `handle_client_session` initializes session-scoped state—including an `Arc<AtomicBool>` pause flag, a `DapController` ([breakpoints.md](breakpoints.md)), a `VariableReferenceManager` ([state.md](state.md)), and a synchronized console output buffer—and enters a blocking `server.poll_request()` loop. Each incoming DAP command is matched and answered with a structured `ResponseBody` or an error response, while asynchronous `Event` notifications (`Initialized`, `Stopped`, `Breakpoint`, `Output`, `Terminated`, and `Exited`) are emitted back to the client at lifecycle transitions.

Transport selection directly governs how debuggee standard output is routed. When running over `--stdio`, the adapter intercepts `println` and `print` calls through a custom `OutputSink` so program output does not corrupt the `Content-Length` JSON stream on `stdout`, flushing buffered lines as DAP `Output` events. When running over a TCP `--port`, `is_tcp_terminal_mode` is `true`, leaving program `stdout` attached directly to the host terminal while DAP protocol traffic travels exclusively over the TCP socket.

> [!IMPORTANT]
> Because `--stdio` multiplexes DAP protocol frames over `stdout`, any uncaptured write to standard output in stdio mode would break client framing. The `OutputSink` hook registered in `setup_runtime_for_target` is therefore mandatory whenever `port_number` is `None`.

## Transport Modes & Stream Framing

When `run_dap_server_blocking` receives `Some(port)`, it binds a `TcpListener` to `127.0.0.1:<port>` and iterates over `listener.incoming()`. Each accepted `TcpStream` is cloned into a `BufReader` and `BufWriter` pair, handed to `Server::new(reader, writer)`, and processed sequentially by `handle_client_session`. When `port_number` is `None`, the server locks `io::stdin()` into a `BufReader`, wraps `io::stdout()` in a `BufWriter`, and runs a single client session until `Disconnect`, `Terminate`, or EOF.

In stdio mode (`!is_tcp_terminal_mode`), `setup_runtime_for_target` registers an `OutputSink` closure that appends program output to `pending_console_outputs: Arc<Mutex<Vec<String>>>`. Whenever `run_until_stop` returns from `virtual_machine.run_debug`, `flush_pending_outputs` drains that queue and emits one `Event::Output` with `OutputEventCategory::Stdout` per buffered message before sending the `Stopped` or `Exited` event.

## Session Lifecycle & Capability Negotiation

A DAP session begins when the client sends `Command::Initialize`. The adapter responds with a `Capabilities` payload advertising support for `configurationDone`, function breakpoints, conditional breakpoints, hit-conditional breakpoints, logpoints, hover evaluation, `setVariable`, `modules`, `disassemble`, and `terminate`, and immediately follows the response with `Event::Initialized`. Clients then configure breakpoints and issue `Command::Launch` ([launch.md](launch.md)), followed by `Command::ConfigurationDone` to begin execution.

During active debugging, `handle_client_session` dispatches `Threads`, `StackTrace`, `Scopes`, `Variables`, `SetVariable`, `Evaluate`, `Continue`, `Next`, `StepIn`, `StepOut`, `Pause`, `Modules`, and `Disassemble`. Any unrecognized DAP command receives `request.error("Unsupported DAP command")`. A session ends cleanly either on `Command::Disconnect`—which replies with `ResponseBody::Disconnect` and exits the loop—or on `Command::Terminate`, which replies with `ResponseBody::Terminate`, emits `Event::Terminated(None)` and `Event::Exited` with `exit_code: 0`, and breaks out of the session loop.

## Auxiliary Inspection (`Modules` & `Disassemble`)

Beyond source-level variables and call stacks, the server supports two lower-level inspection commands for inspecting loaded bytecode modules and disassembled VM instructions.

When `Command::Modules` arrives, the server iterates over `vm_ref.context.loaded_binaries`. For each binary, it derives the module name and path from `source_files.first()`, checks whether any function belonging to that binary contains a non-empty `source_map`, and reports `is_optimized: Some(!loaded_binary.is_debug_profile)`, `is_user_code: Some(has_debug_symbols)`, `version: Some("2.0")`, and `symbol_status` as either `"Debug Symbols Loaded"` or `"Release Optimized (Skipped)"`.

When `Command::Disassemble` arrives, the server inspects the topmost active frame in `vm_ref.call_frames.last()` and retrieves its `CompiledFunction` from `vm_ref.context.all_functions`. Every instruction in `compiled_func.instructions` is returned as a `DisassembledInstruction` whose `address` is formatted as `0x{:X}` and whose `instruction` text is the debug representation of the decoded opcode.

---

## References

### Uses / Redirects To
- [DAP Index](README.md) — Parent category overview of the `solix-dap` subsystem.
- [Debuggee Compilation & Launch Pipeline](launch.md) — Details `Command::Launch`, `Command::ConfigurationDone`, and `setup_runtime_for_target` execution.
- [Source Breakpoint Resolution & Execution Control](breakpoints.md) — Details `SetBreakpoints`, `SetFunctionBreakpoints`, `SetExceptionBreakpoints`, stepping, and `run_until_stop`.
- [Threads, Stack Frames, Scopes & Variables](state.md) — Details `Threads`, `StackTrace`, `Scopes`, `Variables`, and `SetVariable` handling.
- [Interactive Debug Expression Evaluator](evaluator.md) — Details `Command::Evaluate` expression resolution.
- [Virtual Machine](../../../runtime/embedding/virtual_machine.md) — Underlying `VirtualMachine` instance and `OutputSink` runtime hook.

### Used By / Referenced From
- [DAP Index](README.md) — Lists `protocol.md` as the transport and command-dispatch specification.
- [DAP Command](../../commands/dap.md) — CLI subcommand that parses `--stdio` and `--port` and calls `run_dap_server_blocking`.
- [VS Code Debug Client](../vscode/debug_client.md) — IDE client that communicates with `solix-dap` over this transport.
