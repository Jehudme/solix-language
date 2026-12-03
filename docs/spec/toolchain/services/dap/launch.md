# Debuggee Compilation & Launch Pipeline

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-dap/src/server.rs`](../../../../../crates/solix-dap/src/server.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix-dap` launch pipeline transforms a user-specified debug target—a `.slx` source file, a `.slxb` compiled bytecode binary, or a `.slxp`/`.slxarc` package archive—into an initialized `VirtualMachine` ready for interactive debugging. Driven by `Command::Launch` and `setup_runtime_for_target` in [`server.rs`](../../../../../crates/solix-dap/src/server.rs), the pipeline ensures that source maps, local variable tables, and package dependencies are available before any user code executes.

Because the Solix JIT compiler executes native machine code outside the interpreter's instruction-dispatch loop, `setup_runtime_for_target` unconditionally configures `RuntimeOptions` with `JitMode::Off` ([JIT Eligibility](../../../runtime/execution/jit/eligibility.md)). It also provisions a 32 MiB heap (`32 * 1024 * 1024`), a maximum call stack depth of `1024`, a `ClientModuleSolver` backed by `resolve_package_store_dir(None)`, and built-in console native bindings (`println`, `print`, `Console::println`, `Console::print`).

Once the target binary or compiled program is loaded into `RuntimeContext`, the server constructs `VirtualMachine::try_new(runtime_context)`, initializes static fields via `initialize_statics()`, resolves `entry_point_function_id`, pushes the entry frame onto the call stack, and re-resolves any breakpoints that the IDE registered prior to launch. Execution itself does not begin until the client sends `Command::ConfigurationDone`, at which point the server either pauses immediately on entry or enters `run_until_stop`.

> [!NOTE]
> For `.slx` source targets, `solix-dap` delegates compilation to `CompilationPipeline::standard()` with `BuildProfile::Debug`. Full details of compiler phases and bytecode emission live in the [Compilation Pipeline](../../../compilation/pipeline/README.md) specification.

## Launch Arguments & Project Discovery

`Command::Launch` reads three optional fields from `LaunchRequestArguments::additional_data` via `extract_launch_string` and `extract_launch_boolean`: `program` (the path to the `.slx`, `.slxb`, `.slxp`, or `.slxarc` target), `cwd` (an explicit project root directory), and `stopOnEntry` (a boolean defaulting to `false`). If `cwd` is omitted, `find_enclosing_project_root` walks up to 10 parent directories from the target path, stopping at the first directory where `find_manifest_path` locates a project manifest. The resulting `launch_project_root` is retained for canonicalizing relative source paths during `StackTrace` responses.

## Target Resolution & Compilation

`setup_runtime_for_target` inspects the lowercase-insensitive file extension of `target_path` and branches across three supported target formats, returning an error for any other extension:

For `.slx` source files, the adapter reads the target file and, if an enclosing project root with a `src/` subdirectory exists, recursively collects and sorts all sibling `.slx` files via `collect_slx_files_recursive`. If a `ProjectManifest` is present and names a package, its `name`, `version`, target kind, entrypoint, and `"debug"` profile dependencies (falling back to `"release"` or top-level dependencies) are applied to `CompilationOptions`. Otherwise, `infer_root_package_from_sources` derives the package name from the source files (with default version `"0.1.0"`). Compilation runs with `BuildProfile::Debug` so `SourceMapEntry` and local variable tables are emitted, and the resulting `artifacts.program` is attached to `RuntimeOptions`.

For `.slxp` and `.slxarc` archives, the adapter allocates a session-scoped temporary directory via `tempfile::Builder::new().prefix("solix_dap_").tempdir()` and extracts the archive using `SlxarcArchive::extract_and_load`. Extracted native libraries, primary binaries, and secondary binaries are registered on `RuntimeOptions`, while the `TempDir` handle is stored in `_session_temp_dir` for the duration of the client session.

For `.slxb` files, the adapter reads the raw bytes from disk, deserializes a `BinaryProgram` via `BinaryProgram::from_bytes` ([Binary Loader](../../../runtime/loader/binary_loader.md)), and attaches it directly to `RuntimeOptions`.

## VM Initialization, Entry Frame & `ConfigurationDone`

After constructing `RuntimeContext` and `VirtualMachine`, `Command::Launch` calls `created_vm.initialize_statics()` to run static initializers before user code begins. It then checks `created_vm.context.entry_point_function_id`; if none is present, it responds with an error formatted with the `EntryPointNotFound` error code. When the entry function accepts at least one parameter (`param_count >= 1`), the adapter allocates an empty 8-byte `BlockTag::ArrayRef` header on the VM heap and passes `Value::Ref(arr_addr)` as the entry argument, then pushes the initial frame via `created_vm.push_frame(entry_id, 0, &entry_args)`.

Before acknowledging `Launch`, the adapter iterates over all pre-registered `controller.line_breakpoints` whose `function_id` is `None` and attempts to resolve them against the newly loaded VM using `resolve_breakpoint_location` ([breakpoints.md](breakpoints.md)). Each newly verified breakpoint is updated with its snapped `verified_line`, `instruction_pc`, and `function_id`, and announced to the client via `Event::Breakpoint` with `BreakpointEventReason::Changed`. Finally, when `Command::ConfigurationDone` arrives, if `stopOnEntry` is `true`, the server emits `Event::Stopped` with `StoppedEventReason::Entry` on thread `1`; otherwise, it immediately calls `run_until_stop` to run until the first breakpoint, exception, or program exit.

---

## References

### Uses / Redirects To
- [DAP Index](README.md) — Parent category overview of the `solix-dap` subsystem.
- [DAP Server & Message Transport](protocol.md) — Specifies how `Launch` and `ConfigurationDone` fit into the session loop and `OutputSink` setup.
- [Source Breakpoint Resolution & Execution Control](breakpoints.md) — Specifies `resolve_breakpoint_location` used to snap pre-launch breakpoints.
- [Compilation Pipeline](../../../compilation/pipeline/README.md) — Invoked with `BuildProfile::Debug` when launching `.slx` source targets.
- [Binary Loader](../../../runtime/loader/binary_loader.md) — Deserializes `.slxb` and `.slxp` binaries loaded during launch.
- [JIT Eligibility](../../../runtime/execution/jit/eligibility.md) — Explains why `JitMode::Off` is required for `VmDebugHook` execution.
- [Virtual Machine](../../../runtime/embedding/virtual_machine.md) — Defines `RuntimeContext`, `VirtualMachine::try_new`, `initialize_statics`, and `push_frame`.

### Used By / Referenced From
- [DAP Index](README.md) — Indexes `launch.md` as the debuggee compilation and launch specification.
- [DAP Server & Message Transport](protocol.md) — Delegates `Command::Launch` and `Command::ConfigurationDone` semantics to this page.
