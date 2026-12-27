# DAP Breakpoints, Runtime State & Expression Evaluator

| Field | Value |
| :--- | :--- |
| **Tier** | Consolidated Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-dap/src/controller.rs`](../../../../../crates/solix-dap/src/controller.rs), [`crates/solix-dap/src/state.rs`](../../../../../crates/solix-dap/src/state.rs), [`crates/solix-dap/src/evaluator.rs`](../../../../../crates/solix-dap/src/evaluator.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

Consolidated behavioral specification covering: breakpoints, state, evaluator.

## Source Breakpoint Resolution & Execution Control

`DapController` in [`controller.rs`](../../../../../crates/solix-dap/src/controller.rs) implements the runtime's [`VmDebugHook`](../../../runtime/embedding/virtual_machine.md) trait to bridge source-level debugging requests with instruction-by-instruction VM execution. It maintains active line breakpoints (`BreakpointEntry`), function entry breakpoints (`FunctionBreakpointEntry`), exception filters, an atomic asynchronous pause flag, and the active `SteppingState` defined in [`state.rs`](../../../../../crates/solix-dap/src/state.rs).

Because a single source line can compile to multiple bytecode instructions—and non-executable lines such as comments or blank lines emit no instructions—`solix-dap` resolves every requested breakpoint against the `SourceMapEntry` table of each compiled function. `resolve_breakpoint_location` snaps the user's requested line to the earliest executable `SourceMapEntry` at or after that line, recording the exact `function_id`, `verified_line`, and `instruction_pc` so `before_instruction` can match breakpoints with an integer comparison.

When execution resumes via `Continue`, `Next`, `StepIn`, or `StepOut`, `run_until_stop` clears transient variable references and calls `virtual_machine.run_debug(controller)`. On every instruction—and on thrown or uncaught exceptions—`DapController` returns `DebugSignal::Pause` or `DebugSignal::Continue`, which `run_until_stop` translates into DAP `Stopped`, `Terminated`, or `Exited` events.

> [!IMPORTANT]
> If a client registers line breakpoints before `Command::Launch` completes, `process_set_breakpoints` records them with `function_id: None` (`verified: false`). Once the VM is constructed during launch, `server.rs` re-runs `resolve_breakpoint_location` and emits `Event::Breakpoint` (`BreakpointEventReason::Changed`) to verify them.

#### `SourceMapEntry` Resolution & Line Snapping

When `Command::SetBreakpoints` arrives, `process_set_breakpoints` extracts the document path from `source.path` (falling back to `source.name`) and replaces all existing entries in `controller.line_breakpoints` for that `source_path`. For each requested breakpoint, if the VM is already initialized, `resolve_breakpoint_location` scans `virtual_machine.context.all_functions` for functions with a non-empty `source_map` whose `loaded_binary.source_files[compiled_function.source_id]` matches the normalized request path (using forward slashes and suffix matching).

To avoid snapping onto an unrelated function in the same file, `resolve_breakpoint_location` checks that `requested_line` falls within `[func_min_line.saturating_sub(1), func_max_line.saturating_add(1)]`. Within matching functions, it selects the first `SourceMapEntry` where `entry.line >= requested_line`, preferring the candidate with the smallest `verified_line`, and stores `(verified_line, instruction_pc, function_id)` in `BreakpointEntry`. In the reverse direction, `DapController::resolve_source_location` maps `(function_id, instruction_pc)` back to `(source_file_path, line)` via `find_source_line_for_pc`, which walks `source_map` to find the last entry with `entry.instruction_pc <= instruction_pc`.

#### Breakpoint Evaluation, Conditions & Logpoints

On every VM instruction, `DapController::before_instruction` evaluates conditions in a strict priority order:

First, it atomically swaps `async_pause_requested` (`Ordering::SeqCst`). If a client `Command::Pause` was pending, it sets `last_pause_reason = "pause"` and immediately returns `DebugSignal::Pause`. Second, it checks `last_hit_breakpoint_location`: if the VM is still at the exact `(function_id, instruction_pc)` that triggered the previous breakpoint pause, breakpoint matching is skipped for that instruction so resuming execution does not re-trigger the same breakpoint; moving to any other `(function_id, instruction_pc)` clears `last_hit_breakpoint_location`.

Third, `before_instruction` scans `line_breakpoints` for an entry whose `function_id`, normalized file path, and `instruction_pc` match the current instruction. Upon a match, it increments `current_hit_count`, tests `hit_condition_expression` via `check_hit_condition` ([evaluator.md](execution_and_inspection.md)), and evaluates `condition_expression` via `evaluate_expression_in_frame` (skipping the breakpoint if evaluation fails or `!evaluated_value.is_truthy()`). If `log_message_template` is set, it formats the message using `interpolate_log_template`, invokes `logpoint_output_callback`, and returns `DebugSignal::Continue` without pausing execution. Otherwise, it sets `last_pause_reason = "breakpoint"`, records `last_hit_breakpoint_location`, and returns `DebugSignal::Pause`.

Fourth, when `instruction_pc == 0`, `before_instruction` checks `function_breakpoints`, matching `function_name` against the full `compiled_function.symbol`, the signature-stripped `clean_symbol` (before `'('`), or a `::`-qualified suffix, applying the same hit-count and boolean condition checks (`last_pause_reason = "function breakpoint"`). Finally, `on_exception_thrown` and `on_uncaught_exception` pause with `last_pause_reason = "exception"` when `break_on_thrown_exceptions` (default `false`) or `break_on_uncaught_exceptions` (default `true`) is enabled via `Command::SetExceptionBreakpoints` (`"thrown"` and `"uncaught"` filters).

#### Stepping State Machine (`SteppingState`) & Pause Loop

After breakpoint checks pass, `before_instruction` evaluates `controller.stepping_state`, which models four mutually exclusive modes:

`SteppingState::None` is active during `Continue` and allows free execution until a breakpoint, exception, or `Pause` request interrupts it. `SteppingState::StepOver` is armed by `Command::Next` with `(start_call_depth, start_file_path, start_line_number)`; it pauses only when `current_frame_depth <= start_call_depth`, `current_line_number > 0`, and either the source line or file path has changed, ensuring called functions run to completion without stopping. `SteppingState::StepIn` is armed by `Command::StepIn` with `(start_file_path, start_line_number)` and pauses on any line or file change where `current_line_number > 0`, entering callees that carry source maps. `SteppingState::StepOut` is armed by `Command::StepOut` with `target_call_depth` and pauses as soon as `current_frame_depth < target_call_depth`. Whenever any stepping mode triggers, `stepping_state` resets to `SteppingState::None` and `last_pause_reason` is set to `"step"`.

When `virtual_machine.run_debug(controller)` returns to `run_until_stop`, buffered stdout is flushed and `DebugSignal::Pause` emits `Event::Stopped` with a `StoppedEventReason` mapped from `last_pause_reason` (`"breakpoint"`, `"step"`, `"pause"`, `"exception"`, defaulting to `Step`). `DebugSignal::Continue` with a halted VM or empty `call_frames`—or `DebugSignal::Terminate`—emits `Event::Terminated(None)` and `Event::Exited` with the VM's exit code.

---

---

## Threads, Stack Frames, Scopes & Variables

When a debugged Solix program pauses, [`state.rs`](../../../../../crates/solix-dap/src/state.rs) and [`server.rs`](../../../../../crates/solix-dap/src/server.rs) expose the virtual machine's live call stack, registers, static slots, and heap-allocated objects to the DAP client. Because the Solix VM executes on a single managed thread with register-windowed `CallFrame` records and a tagged heap, the adapter translates raw VM structures into hierarchical DAP `Thread`, `StackFrame`, `Scope`, and `Variable` payloads without requiring `unsafe` code.

To support lazy tree expansion in IDE Variables and Watch panes, `VariableReferenceManager` issues positive 64-bit integer handles (`i64`, starting at `1000`) mapped to `VariableScopeType` variants. Whenever execution resumes in `run_until_stop` ([breakpoints.md](execution_and_inspection.md)), `reset_transient_references()` clears `id_to_scope_map` and resets `next_reference_id` to `1000`, ensuring stale heap or frame handles cannot be dereferenced after the VM advances.

Beyond read-only inspection via `inspect_frame_locals`, `inspect_object_fields`, and `inspect_array_elements` ([Virtual Machine](../../../runtime/embedding/virtual_machine.md)), the adapter also handles `Command::SetVariable` so developers can mutate local registers, raw VM registers, and primitive object fields directly while paused.

> [!NOTE]
> `VariableReferenceManager` handles are strictly transient across pause intervals. Any `variablesReference` issued during one `Stopped` event is invalidated as soon as the client issues `Continue`, `Next`, `StepIn`, or `StepOut`.

#### Threads & Call Stack Inspection

`Command::Threads` always returns a single `Thread` entry (`id: 1`, `name: "Solix Main Thread"`). When `Command::StackTrace` arrives, the server iterates over `vm_ref.call_frames.iter().enumerate().rev()` so the innermost (most recently called) frame appears at the top of the IDE Call Stack view, using `frame_index as i64` as the DAP `StackFrame::id`.

For each frame, the server looks up `compiled_function.symbol` in `vm_ref.context.all_functions` (falling back to `func_<function_id>`) and calls `DapController::resolve_source_location` to obtain `(raw_file_path, line_number)`. If `raw_file_path` is non-empty and relative, the server joins it with `launch_project_root` ([launch.md](session_and_launch.md)) and canonicalizes the path if it exists on disk so the IDE opens the exact workspace file. Each `StackFrame` reports `line: line_number.max(1)`, `column: 1`, `can_restart: Some(false)`, and `instruction_pointer_reference: Some(format!("0x{:X}", active_frame.pc))`.

#### Scopes & `VariableReferenceManager`

When the client requests `Command::Scopes` for a `frame_id`, the adapter allocates three distinct `VariableReferenceManager` handles for that `frame_index` and returns three non-expensive `Scope` entries: `"Locals & Parameters"` (`VariableScopeType::FrameLocals(frame_index)`), `"Static & Global Variables"` (`VariableScopeType::GlobalStatics`), and `"VM Registers & Telemetry"` (`VariableScopeType::VmRegisters(frame_index)`).

Inside `VariableReferenceManager`, `allocate_reference` assigns the current `next_reference_id` (initialized to `1000`), increments it by `1`, and inserts `(reference_id, scope_type)` into `id_to_scope_map`. `resolve_reference` returns `Option<&VariableScopeType>`, allowing `Command::Variables` and `Command::SetVariable` to dispatch uniformly across frame-level scopes and nested heap-object expansions (`ObjectFields(u32)` and `ArrayElements(u32)`).

#### Variable Formatting, Heap Expansion & `SetVariable`

`Command::Variables` resolves `variables_reference` and populates `Variable` entries according to the matched `VariableScopeType`. For `FrameLocals(frame_idx)`, it calls `vm_ref.inspect_frame_locals(frame_idx)`. For `GlobalStatics`, it enumerates `vm_ref.static_slots` as `static_<slot_index>`. For `VmRegisters(frame_idx)`, it reads register slots `0..16` relative to `frame.register_base` from `vm_ref.register_stack` and names them `r0` through `r15` (with `variables_reference: 0`). For `ObjectFields(object_addr)` and `ArrayElements(array_addr)`, it delegates to `vm_ref.inspect_object_fields` and `vm_ref.inspect_array_elements`.

Whenever a local, static, field, or array element holds `Value::Ref(object_address)` with `object_address > 0`, the server reads `vm_ref.heap.read_header(object_address)` and allocates a child `variables_reference` if `header.tag` is `BlockTag::ArrayRef` (`ArrayElements`) or `BlockTag::Object | BlockTag::ObjectPod` (`ObjectFields`); all other values receive `variables_reference: 0`. `format_runtime_value_with_vm` renders `Null` (including `Value::Ref(0)`) as `"null"`, primitives via `to_string()`, `FnPtr(fn_idx)` as `"fn#<fn_idx>"`, `BlockTag::String` as quoted text, `BlockTag::ArrayRef` as `"Array(len=<len>)@0x<addr>"`, and `BlockTag::Object`/`ObjectPod` as `"<class_symbol>@0x<addr>"` via `vtable_lookup`.

When `Command::SetVariable` arrives, `parse_literal_to_value` parses `"true"`, `"false"`, `"null"`, `i32`, `i64`, or `f64` (defaulting to `Value::I32(0)` if unparsed). For `FrameLocals`, the server matches `set_variable_arguments.name` against `compiled_func.local_variables` (or `r<reg>` syntax) and calls `vm_ref.mutate_register(frame_idx, reg_num, parsed_value)`. For `VmRegisters`, it parses `r<reg>` directly and calls `mutate_register`. For `ObjectFields(object_addr)`, it reads the object's `vtable_id`, locates the matching field offset in `compiled_class.field_names`, and writes `I32`, `I64`, or `Bool` values directly to `object_addr + field_offset` on the VM heap.

---

---

## Interactive Debug Expression Evaluator

[`evaluator.rs`](../../../../../crates/solix-dap/src/evaluator.rs) provides a lightweight, side-effect-free expression evaluator (`evaluate_expression_in_frame`) used across three interactive debugging surfaces: DAP `Command::Evaluate` requests (Watch expressions, Debug Console, and Hover tooltips), conditional breakpoint guards, and logpoint message interpolation. Rather than invoking the full Solix compiler pipeline or mutating VM state, it parses and evaluates expressions directly against a paused `VirtualMachine` and target `frame_index`.

The evaluator supports boolean, `null`, `i32`, `i64` (including `L`/`l`-suffixed integers), and `f64` literals, short-circuiting logical operators (`||`, `&&`), relational comparisons, wrapping integer and floating-point arithmetic, unary negation (`!`, `-`), chained field access (`.`), array indexing (`[...]`), raw register lookups (`r0`, `r1`, ...), local variable lookups, and `static_<index>` global slots. Numeric operands are automatically widened along `I32 -> I64 -> F64` during comparisons and arithmetic.

Alongside `evaluate_expression_in_frame`, `evaluator.rs` exports two helper functions consumed by `DapController` ([breakpoints.md](execution_and_inspection.md)): `check_hit_condition` for evaluating breakpoint hit-count predicates, and `interpolate_log_template` for rendering `{expression}` placeholders in non-pausing logpoints.

> [!NOTE]
> Because `evaluate_expression_in_frame` operates purely by inspecting `VirtualMachine` registers, locals, statics, and heap headers, it cannot call Solix methods or trigger side effects during breakpoint evaluation or hover inspection.

#### Expression Grammar, Precedence & Type Coercion

`evaluate_expression_in_frame` first strips matching balanced outer parentheses via `strip_enclosing_parentheses` and trims whitespace, returning `"Empty expression"` if nothing remains. It then checks literals (`true`, `false`, `null`, `i32`, `i64`, `L`/`l`-suffixed `i64`, and `f64`) before scanning for operators at parenthesis depth zero using `find_operator_at_zero_depth`.

Operators are resolved from lowest to highest precedence:
1. **Logical Disjunction (`||`)** — Scanned left-to-right at depth zero with short-circuiting; requires `Value::Bool` operands.
2. **Logical Conjunction (`&&`)** — Scanned left-to-right at depth zero with short-circuiting; requires `Value::Bool` operands.
3. **Binary Comparisons (`==`, `!=`, `<=`, `>=`, `<`, `>`)** — Evaluated before unary `!` and `-` so expressions such as `!flag == false` or `count > -1` parse cleanly. Supports widening between `I32`, `I64`, and `F64`, `Bool` equality, `Ref` address equality, and `Null` vs `Ref(0)` checks.
4. **Additive & Multiplicative Arithmetic (`+`, `-`, then `*`, `/`, `%`)** — Scanned right-to-left for left-associativity (skipping leading unary `-`). Integer operations use `wrapping_add`, `wrapping_sub`, `wrapping_mul`, `wrapping_div`, and `wrapping_rem`, returning explicit errors on division or modulo by zero and widening `I32 -> I64 -> F64` across mixed numeric types.
5. **Unary Operators (`!`, `-`)** — Prefix `!` negates `Value::Bool`, while prefix `-` negates `Value::I32`, `Value::I64`, or `Value::F64`.
6. **Member Access (`.`) & Array Indexing (`[...]`)** — Dot access scans right-to-left at depth zero for chaining (such as `player.position.coord`), evaluating the receiver to `Value::Ref(heap_address)` and searching `virtual_machine.inspect_object_fields(heap_address)`. Bracket indexing uses `find_matching_open_bracket`, requires a non-negative `I32` or `I64` index, and bounds-checks against `virtual_machine.inspect_array_elements(array_heap_address)`.
7. **Symbol Lookup** — Resolves `r<number>` against `target_frame.register_base + register_number` in `register_stack`, then searches `virtual_machine.inspect_frame_locals(frame_index)`, and finally checks `static_<index>` in `virtual_machine.static_slots`.

#### Hit-Count Conditions & Logpoint Interpolation

`check_hit_condition(hit_count, condition_text)` evaluates breakpoint hit-count expressions against the monotonically increasing `current_hit_count`. An empty string returns `true`; a bare unsigned integer `count` is treated as `hit_count >= count`; and explicit prefixes `>=`, `<=`, `==`, `>`, and `<` compare `hit_count` against the parsed `u64` threshold. It also supports modulo expressions of the form `% divisor == target` (requiring `divisor > 0`), returning `false` for unrecognized syntax.

`interpolate_log_template(template_string, virtual_machine, frame_index)` scans logpoint templates for `{...}` spans. Each enclosed expression is passed to `evaluate_expression_in_frame`; successful results are formatted with `{evaluated_value:?}`, while evaluation errors are embedded inline as `<error: ...>` so logpoints never abort program execution. Unclosed `{` braces are emitted literally.

#### DAP `Evaluate` Integration

When `Command::Evaluate` arrives in [`server.rs`](../../../../../crates/solix-dap/src/server.rs), the server evaluates `evaluate_arguments.expression` against `evaluate_arguments.frame_id.unwrap_or(0) as usize`. On error, it replies with `request.error(&error_string)`. On success, if the resulting `Value` is a non-null `Value::Ref(object_address)`, the server inspects `vm_ref.heap.read_header(object_address)` and allocates a child `VariableScopeType::ArrayElements` or `VariableScopeType::ObjectFields` handle in `reference_manager` ([state.md](execution_and_inspection.md)), returning the formatted value string via `format_runtime_value_with_vm`, its `type_name()`, and the `variables_reference` handle for expandable Watch/Hover trees.

---

---

## References

### Uses / Redirects To
- [DAP Index](README.md) — Parent category overview of the `solix-dap` subsystem.
- [DAP Server & Message Transport](session_and_launch.md) — Dispatches `SetBreakpoints`, `SetFunctionBreakpoints`, `SetExceptionBreakpoints`, `Continue`, `Next`, `StepIn`, `StepOut`, and `Pause`.
- [Debuggee Compilation & Launch Pipeline](session_and_launch.md) — Compiles debuggees with `SourceMapEntry` tables and re-resolves pre-launch breakpoints.
- [Interactive Debug Expression Evaluator](execution_and_inspection.md) — Evaluates conditional breakpoint guards, hit-count expressions, and logpoint templates.
- [Virtual Machine](../../../runtime/embedding/virtual_machine.md) — Defines `VmDebugHook`, `DebugSignal`, and `VirtualMachine::run_debug`.
- [DAP Server & Message Transport](session_and_launch.md) — Dispatches `Threads`, `StackTrace`, `Scopes`, `Variables`, and `SetVariable` requests.
- [Debuggee Compilation & Launch Pipeline](session_and_launch.md) — Provides `launch_project_root` used to canonicalize relative stack frame paths.
- [Source Breakpoint Resolution & Execution Control](execution_and_inspection.md) — Calls `reset_transient_references()` on resume and `resolve_source_location` for stack frames.
- [Interactive Debug Expression Evaluator](execution_and_inspection.md) — Shares `VariableReferenceManager` child allocation and `format_runtime_value_with_vm` for `Evaluate` results.
- [Virtual Machine](../../../runtime/embedding/virtual_machine.md) — Exposes `inspect_frame_locals`, `inspect_object_fields`, `inspect_array_elements`, `mutate_register`, `call_frames`, `register_stack`, `static_slots`, and `heap`.
- [Threads, Stack Frames, Scopes & Variables](execution_and_inspection.md) — Provides `VariableReferenceManager` child handles and `format_runtime_value_with_vm` for `Evaluate` responses.
- [Virtual Machine](../../../runtime/embedding/virtual_machine.md) — Exposes `inspect_frame_locals`, `inspect_object_fields`, `inspect_array_elements`, `register_stack`, and `static_slots`.

### Used By / Referenced From
- [Toolchain Services Index](../README.md) — Navigates consolidated LSP and DAP specifications.
