# Threads, Stack Frames, Scopes & Variables

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-dap/src/state.rs`](../../../../../crates/solix-dap/src/state.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

When a debugged Solix program pauses, [`state.rs`](../../../../../crates/solix-dap/src/state.rs) and [`server.rs`](../../../../../crates/solix-dap/src/server.rs) expose the virtual machine's live call stack, registers, static slots, and heap-allocated objects to the DAP client. Because the Solix VM executes on a single managed thread with register-windowed `CallFrame` records and a tagged heap, the adapter translates raw VM structures into hierarchical DAP `Thread`, `StackFrame`, `Scope`, and `Variable` payloads without requiring `unsafe` code.

To support lazy tree expansion in IDE Variables and Watch panes, `VariableReferenceManager` issues positive 64-bit integer handles (`i64`, starting at `1000`) mapped to `VariableScopeType` variants. Whenever execution resumes in `run_until_stop` ([breakpoints.md](breakpoints.md)), `reset_transient_references()` clears `id_to_scope_map` and resets `next_reference_id` to `1000`, ensuring stale heap or frame handles cannot be dereferenced after the VM advances.

Beyond read-only inspection via `inspect_frame_locals`, `inspect_object_fields`, and `inspect_array_elements` ([Virtual Machine](../../../runtime/embedding/virtual_machine.md)), the adapter also handles `Command::SetVariable` so developers can mutate local registers, raw VM registers, and primitive object fields directly while paused.

> [!NOTE]
> `VariableReferenceManager` handles are strictly transient across pause intervals. Any `variablesReference` issued during one `Stopped` event is invalidated as soon as the client issues `Continue`, `Next`, `StepIn`, or `StepOut`.

## Threads & Call Stack Inspection

`Command::Threads` always returns a single `Thread` entry (`id: 1`, `name: "Solix Main Thread"`). When `Command::StackTrace` arrives, the server iterates over `vm_ref.call_frames.iter().enumerate().rev()` so the innermost (most recently called) frame appears at the top of the IDE Call Stack view, using `frame_index as i64` as the DAP `StackFrame::id`.

For each frame, the server looks up `compiled_function.symbol` in `vm_ref.context.all_functions` (falling back to `func_<function_id>`) and calls `DapController::resolve_source_location` to obtain `(raw_file_path, line_number)`. If `raw_file_path` is non-empty and relative, the server joins it with `launch_project_root` ([launch.md](launch.md)) and canonicalizes the path if it exists on disk so the IDE opens the exact workspace file. Each `StackFrame` reports `line: line_number.max(1)`, `column: 1`, `can_restart: Some(false)`, and `instruction_pointer_reference: Some(format!("0x{:X}", active_frame.pc))`.

## Scopes & `VariableReferenceManager`

When the client requests `Command::Scopes` for a `frame_id`, the adapter allocates three distinct `VariableReferenceManager` handles for that `frame_index` and returns three non-expensive `Scope` entries: `"Locals & Parameters"` (`VariableScopeType::FrameLocals(frame_index)`), `"Static & Global Variables"` (`VariableScopeType::GlobalStatics`), and `"VM Registers & Telemetry"` (`VariableScopeType::VmRegisters(frame_index)`).

Inside `VariableReferenceManager`, `allocate_reference` assigns the current `next_reference_id` (initialized to `1000`), increments it by `1`, and inserts `(reference_id, scope_type)` into `id_to_scope_map`. `resolve_reference` returns `Option<&VariableScopeType>`, allowing `Command::Variables` and `Command::SetVariable` to dispatch uniformly across frame-level scopes and nested heap-object expansions (`ObjectFields(u32)` and `ArrayElements(u32)`).

## Variable Formatting, Heap Expansion & `SetVariable`

`Command::Variables` resolves `variables_reference` and populates `Variable` entries according to the matched `VariableScopeType`. For `FrameLocals(frame_idx)`, it calls `vm_ref.inspect_frame_locals(frame_idx)`. For `GlobalStatics`, it enumerates `vm_ref.static_slots` as `static_<slot_index>`. For `VmRegisters(frame_idx)`, it reads register slots `0..16` relative to `frame.register_base` from `vm_ref.register_stack` and names them `r0` through `r15` (with `variables_reference: 0`). For `ObjectFields(object_addr)` and `ArrayElements(array_addr)`, it delegates to `vm_ref.inspect_object_fields` and `vm_ref.inspect_array_elements`.

Whenever a local, static, field, or array element holds `Value::Ref(object_address)` with `object_address > 0`, the server reads `vm_ref.heap.read_header(object_address)` and allocates a child `variables_reference` if `header.tag` is `BlockTag::ArrayRef` (`ArrayElements`) or `BlockTag::Object | BlockTag::ObjectPod` (`ObjectFields`); all other values receive `variables_reference: 0`. `format_runtime_value_with_vm` renders `Null` (including `Value::Ref(0)`) as `"null"`, primitives via `to_string()`, `FnPtr(fn_idx)` as `"fn#<fn_idx>"`, `BlockTag::String` as quoted text, `BlockTag::ArrayRef` as `"Array(len=<len>)@0x<addr>"`, and `BlockTag::Object`/`ObjectPod` as `"<class_symbol>@0x<addr>"` via `vtable_lookup`.

When `Command::SetVariable` arrives, `parse_literal_to_value` parses `"true"`, `"false"`, `"null"`, `i32`, `i64`, or `f64` (defaulting to `Value::I32(0)` if unparsed). For `FrameLocals`, the server matches `set_variable_arguments.name` against `compiled_func.local_variables` (or `r<reg>` syntax) and calls `vm_ref.mutate_register(frame_idx, reg_num, parsed_value)`. For `VmRegisters`, it parses `r<reg>` directly and calls `mutate_register`. For `ObjectFields(object_addr)`, it reads the object's `vtable_id`, locates the matching field offset in `compiled_class.field_names`, and writes `I32`, `I64`, or `Bool` values directly to `object_addr + field_offset` on the VM heap.

---

## References

### Uses / Redirects To
- [DAP Index](README.md) — Parent category overview of the `solix-dap` subsystem.
- [DAP Server & Message Transport](protocol.md) — Dispatches `Threads`, `StackTrace`, `Scopes`, `Variables`, and `SetVariable` requests.
- [Debuggee Compilation & Launch Pipeline](launch.md) — Provides `launch_project_root` used to canonicalize relative stack frame paths.
- [Source Breakpoint Resolution & Execution Control](breakpoints.md) — Calls `reset_transient_references()` on resume and `resolve_source_location` for stack frames.
- [Interactive Debug Expression Evaluator](evaluator.md) — Shares `VariableReferenceManager` child allocation and `format_runtime_value_with_vm` for `Evaluate` results.
- [Virtual Machine](../../../runtime/embedding/virtual_machine.md) — Exposes `inspect_frame_locals`, `inspect_object_fields`, `inspect_array_elements`, `mutate_register`, `call_frames`, `register_stack`, `static_slots`, and `heap`.

### Used By / Referenced From
- [DAP Index](README.md) — Indexes `state.md` as the threads, stack frames, scopes, and variables specification.
- [DAP Server & Message Transport](protocol.md) — Delegates variable scope management and heap tree expansion to `VariableReferenceManager`.
