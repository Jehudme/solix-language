# Debug Adapter Protocol (`solix-dap`) Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-dap/src/`](../../../../../crates/solix-dap/src/) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix-dap` crate implements a Debug Adapter Protocol (DAP) server that provides interactive, source-level debugging for Solix programs. Built with `#![forbid(unsafe_code)]`, it acts as the protocol bridge between IDE debug clients—such as the [VS Code Debug Client](../vscode/debug_client.md)—and the Solix virtual machine's [`VmDebugHook`](../../../runtime/embedding/virtual_machine.md) execution-interception interface. Rather than embedding debugger-specific logic inside the runtime interpreter, `solix-dap` attaches an external controller to a paused or stepping `VirtualMachine` instance, keeping release execution free of debugger overhead.

A debugging session begins when the [DAP Command](../../commands/dap.md) invokes `run_dap_server_blocking`, which establishes a JSON-RPC `Content-Length`-framed transport over `--stdio` or a local TCP `--port` as specified in [DAP Server & Message Transport](protocol.md). Upon receiving a `launch` request, the adapter prepares the debuggee from a `.slx` source file, a `.slxb` compiled bytecode binary, or a `.slxp`/`.slxarc` package archive as detailed in [Debuggee Compilation & Launch Pipeline](launch.md), enforcing `JitMode::Off` and `BuildProfile::Debug` so that `SourceMapEntry` tables and local variable metadata remain intact.

Once execution is underway, `DapController` intercepts instruction dispatch and exception events to enforce line breakpoints, function breakpoints, conditional guards, logpoints, and source-level stepping modes as documented in [Source Breakpoint Resolution & Execution Control](breakpoints.md). Whenever execution pauses, the adapter exposes call stacks, scopes, registers, heap objects, and arrays through transient variable handles ([Threads, Stack Frames, Scopes & Variables](state.md)), while Watch, Hover, and conditional breakpoint expressions are resolved side-effect-free against the active frame ([Interactive Debug Expression Evaluator](evaluator.md)).

> [!NOTE]
> Because `solix-dap` disables JIT compilation via `JitMode::Off` during debug launches, every instruction executes through the VM interpreter loop where `VmDebugHook::before_instruction` is guaranteed to fire. See [JIT Eligibility](../../../runtime/execution/jit/eligibility.md) for how JIT mode selection interacts with debug hooks.

## DAP Components

| Specification | Source File(s) | Responsibility |
| :--- | :--- | :--- |
| [DAP Server & Message Transport](protocol.md) | [`server.rs`](../../../../../crates/solix-dap/src/server.rs) | Manages `--stdio` and TCP `--port` DAP transport, capability negotiation, `Modules`/`Disassemble` queries, and session lifecycle. |
| [Debuggee Compilation & Launch Pipeline](launch.md) | [`server.rs`](../../../../../crates/solix-dap/src/server.rs) | Compiles `.slx` projects or loads `.slxb`/`.slxp`/`.slxarc` targets with debug symbols, configures `RuntimeOptions`, and initializes the entry frame. |
| [Source Breakpoint Resolution & Execution Control](breakpoints.md) | [`controller.rs`](../../../../../crates/solix-dap/src/controller.rs), [`state.rs`](../../../../../crates/solix-dap/src/state.rs) | Resolves source lines to `SourceMapEntry` PCs and drives `DapController` for breakpoints, exceptions, logpoints, pause, and stepping. |
| [Threads, Stack Frames, Scopes & Variables](state.md) | [`state.rs`](../../../../../crates/solix-dap/src/state.rs), [`server.rs`](../../../../../crates/solix-dap/src/server.rs) | Exposes threads, `StackFrame` unwinding, `VariableReferenceManager` scopes, register/heap inspection, and `SetVariable` mutation. |
| [Interactive Debug Expression Evaluator](evaluator.md) | [`evaluator.rs`](../../../../../crates/solix-dap/src/evaluator.rs) | Evaluates Watch, Hover, and breakpoint condition expressions, hit-count predicates, and `{expr}` logpoint templates. |

---

## References

### Uses / Redirects To
- [DAP Server & Message Transport](protocol.md) — Specifies the `--stdio` and TCP `--port` JSON Content-Length transport loop, capability negotiation, and session teardown.
- [Debuggee Compilation & Launch Pipeline](launch.md) — Specifies how `.slx`, `.slxb`, and `.slxp`/`.slxarc` targets are compiled or loaded with debug symbols and `JitMode::Off`.
- [Source Breakpoint Resolution & Execution Control](breakpoints.md) — Specifies `SourceMapEntry` breakpoint snapping, `DapController` hook dispatch, and `SteppingState` transitions.
- [Threads, Stack Frames, Scopes & Variables](state.md) — Specifies stack frame unwinding, `VariableReferenceManager` handle allocation, and register/object/array inspection.
- [Interactive Debug Expression Evaluator](evaluator.md) — Specifies expression parsing, operator precedence, hit-count checks, and logpoint template interpolation.
- [Binary Loader](../../../runtime/loader/binary_loader.md) — Loads `.slxb` and `.slxp` binaries along with their embedded source maps and symbol tables.
- [JIT Eligibility](../../../runtime/execution/jit/eligibility.md) — Governs `JitMode::Off` enforcement so the interpreter loop invokes `VmDebugHook` on every instruction.
- [Virtual Machine](../../../runtime/embedding/virtual_machine.md) — Defines the `VirtualMachine` runtime, `VmDebugHook` callbacks, and frame/heap inspection APIs consumed by `solix-dap`.

### Used By / Referenced From
- [Services Index](../README.md) — Parent toolchain services category indexing `lsp`, `dap`, and `vscode`.
- [DAP Command](../../commands/dap.md) — CLI entrypoint (`solix dap`) that parses `--stdio` and `--port` flags and launches `run_dap_server_blocking`.
- [VS Code Debug Client](../vscode/debug_client.md) — IDE client that spawns `solix dap` and consumes its DAP protocol responses and events.
