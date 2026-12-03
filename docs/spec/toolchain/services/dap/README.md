# Debug Adapter Protocol (`solix-dap`) Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-dap/src/`](../../../../../../crates/solix-dap/src/) |
| **Last Verified** | `2026-12-03` |

## Summary
Specifies interactive source-level debugging via `solix-dap` and VM debug hooks.

## DAP Components

- [DAP Server & Message Transport (`server.rs`)](protocol.md) — Implements JSON Content-Length DAP message framing over `--stdio` or TCP `--port`, dispatching `initialize`, `launch`, `configurationDone`, `disconnect`, and `terminate`.
- [Debuggee Compilation & Launch Pipeline (`server.rs`)](launch.md) — Compiles target `.slx` or `.slxp` with `debug_symbols = true`, `jit_mode = JitMode::Off`, inferred root package metadata (`infer_root_package_from_sources`), and attaches `VmDebugHook`.
- [Source Breakpoint Resolution (`state.rs`, `controller.rs`)](breakpoints.md) — Maps source line/column breakpoints onto bytecode `SourceMapEntry` PC offsets, handling `continue`, `next` (stepOver), `stepIn`, `stepOut`, and `pause`.
- [Threads, Stack Frames, Scopes & Variables (`state.rs`)](state.md) — Exposes VM call stacks via `inspect_frame_locals`, object fields via `inspect_object_fields`, and arrays via `inspect_array_elements` inside structured variable references.
- [Interactive Debug Expression Evaluator (`evaluator.rs`)](evaluator.md) — Evaluates Watch / Debug Console expressions against paused frame locals, instance fields, and static globals cleanly.

---

## References

### Uses / Redirects To
- [DAP Server & Message Transport (`server.rs`)](protocol.md) — Implements JSON Content-Length DAP message framing over `--stdio` or TCP `--port`, dispatc
- [Debuggee Compilation & Launch Pipeline (`server.rs`)](launch.md) — Compiles target `.slx` or `.slxp` with `debug_symbols = true`, `jit_mode = JitMode::Off`, 
- [Source Breakpoint Resolution (`state.rs`, `controller.rs`)](breakpoints.md) — Maps source line/column breakpoints onto bytecode `SourceMapEntry` PC offsets, handling `c
- [Threads, Stack Frames, Scopes & Variables (`state.rs`)](state.md) — Exposes VM call stacks via `inspect_frame_locals`, object fields via `inspect_object_field
- [Interactive Debug Expression Evaluator (`evaluator.rs`)](evaluator.md) — Evaluates Watch / Debug Console expressions against paused frame locals, instance fields, 
- [Runtime Loader](../../../runtime/loader/binary_loader.md) — Loads target binaries with debug maps.
- [JIT Eligibility](../../../runtime/execution/jit/eligibility.md) — Disables JIT during debug launches.
- [Virtual Machine](../../../runtime/embedding/virtual_machine.md) — Runtime `VmDebugHook` interface.

### Used By / Referenced From
- [Services Index](../README.md) — Parent services group.
- [DAP Command](../../commands/dap.md) — Launches debug adapter.
- [VS Code Debug Client](../vscode/debug_client.md) — Consuming IDE debugger client.
