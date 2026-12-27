# DAP Session Protocol & Launch Controller

| Field | Value |
| :--- | :--- |
| **Tier** | Consolidated Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-dap/src/server.rs`](../../../../../crates/solix-dap/src/server.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

Consolidated behavioral specification covering: protocol, launch.

## DAP Server & Message Transport

The `solix-dap` server implements the Debug Adapter Protocol (DAP) transport and request-dispatch loop in [`server.rs`](../../../../../crates/solix-dap/src/server.rs), enabling IDE clients and terminal debuggers to control Solix program execution over standard input/output or a local TCP socket. Entry occurs through `run_dap_server_blocking`, which is invoked by the [DAP Command](../../commands/dap.md) and wraps the underlying byte streams in `dap::server::Server` for JSON-RPC `Content-Length` header framing.

Once a client connects, `handle_client_session` initializes session-scoped state—including an `Arc<AtomicBool>` pause flag, a `DapController` ([breakpoints.md](execution_and_inspection.md)), a `VariableReferenceManager` ([state.md](execution_and_inspection.md)), and a synchronized console output buffer—and enters a blocking `server.poll_request()` loop. Each incoming DAP command is matched and answered with a structured `ResponseBody` or an error response, while asynchronous `Event` notifications (`Initialized`, `Stopped`, `Breakpoint`, `Output`, `Terminated`, and `Exited`) are emitted back to the client at lifecycle transitions.

Transport selection directly governs how debuggee standard output is routed. When running over `--stdio`, the adapter intercepts `println` and `print` calls through a custom `OutputSink` so program output does not corrupt the `Content-Length` JSON stream on `stdout`, flushing buffered lines as DAP `Output` events. When running over a TCP `--port`, `is_tcp_terminal_mode` is `true`, leaving program `stdout` attached directly to the host terminal while DAP protocol traffic travels exclusively over the TCP socket.

> [!IMPORTANT]
> Because `--stdio` multiplexes DAP protocol frames over `stdout`, any uncaptured write to standard output in stdio mode would break client framing. The `OutputSink` hook registered in `setup_runtime_for_target` is therefore mandatory whenever `port_number` is `None`.

#### Transport Modes & Stream Framing

When `run_dap_server_blocking` receives `Some(port)`, it binds a `TcpListener` to `127.0.0.1:<port>` and iterates over `listener.incoming()`. Each accepted `TcpStream` is cloned into a `BufReader` and `BufWriter` pair, handed to `Server::new(reader, writer)`, and processed sequentially by `handle_client_session`. When `port_number` is `None`, the server locks `io::stdin()` into a `BufReader`, wraps `io::stdout()` in a `BufWriter`, and runs a single client session until `Disconnect`, `Terminate`, or EOF.

In stdio mode (`!is_tcp_terminal_mode`), `setup_runtime_for_target` registers an `OutputSink` closure that appends program output to `pending_console_outputs: Arc<Mutex<Vec<String>>>`. Whenever `run_until_stop` returns from `virtual_machine.run_debug`, `flush_pending_outputs` drains that queue and emits one `Event::Output` with `OutputEventCategory::Stdout` per buffered message before sending the `Stopped` or `Exited` event.

#### Session Lifecycle & Capability Negotiation

A DAP session begins when the client sends `Command::Initialize`. The adapter responds with a `Capabilities` payload advertising support for `configurationDone`, function breakpoints, conditional breakpoints, hit-conditional breakpoints, logpoints, hover evaluation, `setVariable`, `modules`, `disassemble`, and `terminate`, and immediately follows the response with `Event::Initialized`. Clients then configure breakpoints and issue `Command::Launch` ([launch.md](session_and_launch.md)), followed by `Command::ConfigurationDone` to begin execution.

During active debugging, `handle_client_session` dispatches `Threads`, `StackTrace`, `Scopes`, `Variables`, `SetVariable`, `Evaluate`, `Continue`, `Next`, `StepIn`, `StepOut`, `Pause`, `Modules`, and `Disassemble`. Any unrecognized DAP command receives `request.error("Unsupported DAP command")`. A session ends cleanly either on `Command::Disconnect`—which replies with `ResponseBody::Disconnect` and exits the loop—or on `Command::Terminate`, which replies with `ResponseBody::Terminate`, emits `Event::Terminated(None)` and `Event::Exited` with `exit_code: 0`, and breaks out of the session loop.

#### Auxiliary Inspection (`Modules` & `Disassemble`)

Beyond source-level variables and call stacks, the server supports two lower-level inspection commands for inspecting loaded bytecode modules and disassembled VM instructions.

When `Command::Modules` arrives, the server iterates over `vm_ref.context.loaded_binaries`. For each binary, it derives the module name and path from `source_files.first()`, checks whether any function belonging to that binary contains a non-empty `source_map`, and reports `is_optimized: Some(!loaded_binary.is_debug_profile)`, `is_user_code: Some(has_debug_symbols)`, `version: Some("2.0")`, and `symbol_status` as either `"Debug Symbols Loaded"` or `"Release Optimized (Skipped)"`.

When `Command::Disassemble` arrives, the server inspects the topmost active frame in `vm_ref.call_frames.last()` and retrieves its `CompiledFunction` from `vm_ref.context.all_functions`. Every instruction in `compiled_func.instructions` is returned as a `DisassembledInstruction` whose `address` is formatted as `0x{:X}` and whose `instruction` text is the debug representation of the decoded opcode.

---

---

## Debuggee Compilation & Launch Pipeline

The `solix-dap` launch pipeline transforms a user-specified debug target—a `.slx` source file, a `.slxb` compiled bytecode binary, or a `.slxp`/`.slxarc` package archive—into an initialized `VirtualMachine` ready for interactive debugging. Driven by `Command::Launch` and `setup_runtime_for_target` in [`server.rs`](../../../../../crates/solix-dap/src/server.rs), the pipeline ensures that source maps, local variable tables, and package dependencies are available before any user code executes.

Because the Solix JIT compiler executes native machine code outside the interpreter's instruction-dispatch loop, `setup_runtime_for_target` unconditionally configures `RuntimeOptions` with `JitMode::Off` ([JIT Eligibility](../../../runtime/execution/jit/eligibility.md)). It also provisions a 32 MiB heap (`32 * 1024 * 1024`), a maximum call stack depth of `1024`, a `ClientModuleSolver` backed by `resolve_package_store_dir(None)`, and built-in console native bindings (`println`, `print`, `Console::println`, `Console::print`).

Once the target binary or compiled program is loaded into `RuntimeContext`, the server constructs `VirtualMachine::try_new(runtime_context)`, initializes static fields via `initialize_statics()`, resolves `entry_point_function_id`, pushes the entry frame onto the call stack, and re-resolves any breakpoints that the IDE registered prior to launch. Execution itself does not begin until the client sends `Command::ConfigurationDone`, at which point the server either pauses immediately on entry or enters `run_until_stop`.

> [!NOTE]
> For `.slx` source targets, `solix-dap` delegates compilation to `CompilationPipeline::standard()` with `BuildProfile::Debug`. Full details of compiler phases and bytecode emission live in the [Compilation Pipeline](../../../compilation/pipeline/README.md) specification.

#### Launch Arguments & Project Discovery

`Command::Launch` reads three optional fields from `LaunchRequestArguments::additional_data` via `extract_launch_string` and `extract_launch_boolean`: `program` (the path to the `.slx`, `.slxb`, `.slxp`, or `.slxarc` target), `cwd` (an explicit project root directory), and `stopOnEntry` (a boolean defaulting to `false`). If `cwd` is omitted, `find_enclosing_project_root` walks up to 10 parent directories from the target path, stopping at the first directory where `find_manifest_path` locates a project manifest. The resulting `launch_project_root` is retained for canonicalizing relative source paths during `StackTrace` responses.

#### Target Resolution & Compilation

`setup_runtime_for_target` inspects the lowercase-insensitive file extension of `target_path` and branches across three supported target formats, returning an error for any other extension:

For `.slx` source files, the adapter reads the target file and, if an enclosing project root with a `src/` subdirectory exists, recursively collects and sorts all sibling `.slx` files via `collect_slx_files_recursive`. If a `ProjectManifest` is present and names a package, its `name`, `version`, target kind, entrypoint, and `"debug"` profile dependencies (falling back to `"release"` or top-level dependencies) are applied to `CompilationOptions`. Otherwise, `infer_root_package_from_sources` derives the package name from the source files (with default version `"0.1.0"`). Compilation runs with `BuildProfile::Debug` so `SourceMapEntry` and local variable tables are emitted, and the resulting `artifacts.program` is attached to `RuntimeOptions`.

For `.slxp` and `.slxarc` archives, the adapter allocates a session-scoped temporary directory via `tempfile::Builder::new().prefix("solix_dap_").tempdir()` and extracts the archive using `SlxarcArchive::extract_and_load`. Extracted native libraries, primary binaries, and secondary binaries are registered on `RuntimeOptions`, while the `TempDir` handle is stored in `_session_temp_dir` for the duration of the client session.

For `.slxb` files, the adapter reads the raw bytes from disk, deserializes a `BinaryProgram` via `BinaryProgram::from_bytes` ([Binary Loader](../../../runtime/loader/binary_loader.md)), and attaches it directly to `RuntimeOptions`.

#### VM Initialization, Entry Frame & `ConfigurationDone`

After constructing `RuntimeContext` and `VirtualMachine`, `Command::Launch` calls `created_vm.initialize_statics()` to run static initializers before user code begins. It then checks `created_vm.context.entry_point_function_id`; if none is present, it responds with an error formatted with the `EntryPointNotFound` error code. When the entry function accepts at least one parameter (`param_count >= 1`), the adapter allocates an empty 8-byte `BlockTag::ArrayRef` header on the VM heap and passes `Value::Ref(arr_addr)` as the entry argument, then pushes the initial frame via `created_vm.push_frame(entry_id, 0, &entry_args)`.

Before acknowledging `Launch`, the adapter iterates over all pre-registered `controller.line_breakpoints` whose `function_id` is `None` and attempts to resolve them against the newly loaded VM using `resolve_breakpoint_location` ([breakpoints.md](execution_and_inspection.md)). Each newly verified breakpoint is updated with its snapped `verified_line`, `instruction_pc`, and `function_id`, and announced to the client via `Event::Breakpoint` with `BreakpointEventReason::Changed`. Finally, when `Command::ConfigurationDone` arrives, if `stopOnEntry` is `true`, the server emits `Event::Stopped` with `StoppedEventReason::Entry` on thread `1`; otherwise, it immediately calls `run_until_stop` to run until the first breakpoint, exception, or program exit.

---

---

## References

### Uses / Redirects To
- [DAP Index](README.md) — Parent category overview of the `solix-dap` subsystem.
- [Debuggee Compilation & Launch Pipeline](session_and_launch.md) — Details `Command::Launch`, `Command::ConfigurationDone`, and `setup_runtime_for_target` execution.
- [Source Breakpoint Resolution & Execution Control](execution_and_inspection.md) — Details `SetBreakpoints`, `SetFunctionBreakpoints`, `SetExceptionBreakpoints`, stepping, and `run_until_stop`.
- [Threads, Stack Frames, Scopes & Variables](execution_and_inspection.md) — Details `Threads`, `StackTrace`, `Scopes`, `Variables`, and `SetVariable` handling.
- [Interactive Debug Expression Evaluator](execution_and_inspection.md) — Details `Command::Evaluate` expression resolution.
- [Virtual Machine](../../../runtime/embedding/virtual_machine.md) — Underlying `VirtualMachine` instance and `OutputSink` runtime hook.
- [DAP Server & Message Transport](session_and_launch.md) — Specifies how `Launch` and `ConfigurationDone` fit into the session loop and `OutputSink` setup.
- [Source Breakpoint Resolution & Execution Control](execution_and_inspection.md) — Specifies `resolve_breakpoint_location` used to snap pre-launch breakpoints.
- [Compilation Pipeline](../../../compilation/pipeline/README.md) — Invoked with `BuildProfile::Debug` when launching `.slx` source targets.
- [Binary Loader](../../../runtime/loader/binary_loader.md) — Deserializes `.slxb` and `.slxp` binaries loaded during launch.
- [JIT Eligibility](../../../runtime/execution/jit/eligibility.md) — Explains why `JitMode::Off` is required for `VmDebugHook` execution.
- [Virtual Machine](../../../runtime/embedding/virtual_machine.md) — Defines `RuntimeContext`, `VirtualMachine::try_new`, `initialize_statics`, and `push_frame`.

### Used By / Referenced From
- [Toolchain Services Index](../README.md) — Navigates consolidated LSP and DAP specifications.
