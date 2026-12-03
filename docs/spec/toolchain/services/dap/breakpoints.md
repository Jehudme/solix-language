# Source Breakpoint Resolution & Execution Control

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-dap/src/controller.rs`](../../../../../crates/solix-dap/src/controller.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`DapController` in [`controller.rs`](../../../../../crates/solix-dap/src/controller.rs) implements the runtime's [`VmDebugHook`](../../../runtime/embedding/virtual_machine.md) trait to bridge source-level debugging requests with instruction-by-instruction VM execution. It maintains active line breakpoints (`BreakpointEntry`), function entry breakpoints (`FunctionBreakpointEntry`), exception filters, an atomic asynchronous pause flag, and the active `SteppingState` defined in [`state.rs`](../../../../../crates/solix-dap/src/state.rs).

Because a single source line can compile to multiple bytecode instructions—and non-executable lines such as comments or blank lines emit no instructions—`solix-dap` resolves every requested breakpoint against the `SourceMapEntry` table of each compiled function. `resolve_breakpoint_location` snaps the user's requested line to the earliest executable `SourceMapEntry` at or after that line, recording the exact `function_id`, `verified_line`, and `instruction_pc` so `before_instruction` can match breakpoints with an integer comparison.

When execution resumes via `Continue`, `Next`, `StepIn`, or `StepOut`, `run_until_stop` clears transient variable references and calls `virtual_machine.run_debug(controller)`. On every instruction—and on thrown or uncaught exceptions—`DapController` returns `DebugSignal::Pause` or `DebugSignal::Continue`, which `run_until_stop` translates into DAP `Stopped`, `Terminated`, or `Exited` events.

> [!IMPORTANT]
> If a client registers line breakpoints before `Command::Launch` completes, `process_set_breakpoints` records them with `function_id: None` (`verified: false`). Once the VM is constructed during launch, `server.rs` re-runs `resolve_breakpoint_location` and emits `Event::Breakpoint` (`BreakpointEventReason::Changed`) to verify them.

## `SourceMapEntry` Resolution & Line Snapping

When `Command::SetBreakpoints` arrives, `process_set_breakpoints` extracts the document path from `source.path` (falling back to `source.name`) and replaces all existing entries in `controller.line_breakpoints` for that `source_path`. For each requested breakpoint, if the VM is already initialized, `resolve_breakpoint_location` scans `virtual_machine.context.all_functions` for functions with a non-empty `source_map` whose `loaded_binary.source_files[compiled_function.source_id]` matches the normalized request path (using forward slashes and suffix matching).

To avoid snapping onto an unrelated function in the same file, `resolve_breakpoint_location` checks that `requested_line` falls within `[func_min_line.saturating_sub(1), func_max_line.saturating_add(1)]`. Within matching functions, it selects the first `SourceMapEntry` where `entry.line >= requested_line`, preferring the candidate with the smallest `verified_line`, and stores `(verified_line, instruction_pc, function_id)` in `BreakpointEntry`. In the reverse direction, `DapController::resolve_source_location` maps `(function_id, instruction_pc)` back to `(source_file_path, line)` via `find_source_line_for_pc`, which walks `source_map` to find the last entry with `entry.instruction_pc <= instruction_pc`.

## Breakpoint Evaluation, Conditions & Logpoints

On every VM instruction, `DapController::before_instruction` evaluates conditions in a strict priority order:

First, it atomically swaps `async_pause_requested` (`Ordering::SeqCst`). If a client `Command::Pause` was pending, it sets `last_pause_reason = "pause"` and immediately returns `DebugSignal::Pause`. Second, it checks `last_hit_breakpoint_location`: if the VM is still at the exact `(function_id, instruction_pc)` that triggered the previous breakpoint pause, breakpoint matching is skipped for that instruction so resuming execution does not re-trigger the same breakpoint; moving to any other `(function_id, instruction_pc)` clears `last_hit_breakpoint_location`.

Third, `before_instruction` scans `line_breakpoints` for an entry whose `function_id`, normalized file path, and `instruction_pc` match the current instruction. Upon a match, it increments `current_hit_count`, tests `hit_condition_expression` via `check_hit_condition` ([evaluator.md](evaluator.md)), and evaluates `condition_expression` via `evaluate_expression_in_frame` (skipping the breakpoint if evaluation fails or `!evaluated_value.is_truthy()`). If `log_message_template` is set, it formats the message using `interpolate_log_template`, invokes `logpoint_output_callback`, and returns `DebugSignal::Continue` without pausing execution. Otherwise, it sets `last_pause_reason = "breakpoint"`, records `last_hit_breakpoint_location`, and returns `DebugSignal::Pause`.

Fourth, when `instruction_pc == 0`, `before_instruction` checks `function_breakpoints`, matching `function_name` against the full `compiled_function.symbol`, the signature-stripped `clean_symbol` (before `'('`), or a `::`-qualified suffix, applying the same hit-count and boolean condition checks (`last_pause_reason = "function breakpoint"`). Finally, `on_exception_thrown` and `on_uncaught_exception` pause with `last_pause_reason = "exception"` when `break_on_thrown_exceptions` (default `false`) or `break_on_uncaught_exceptions` (default `true`) is enabled via `Command::SetExceptionBreakpoints` (`"thrown"` and `"uncaught"` filters).

## Stepping State Machine (`SteppingState`) & Pause Loop

After breakpoint checks pass, `before_instruction` evaluates `controller.stepping_state`, which models four mutually exclusive modes:

`SteppingState::None` is active during `Continue` and allows free execution until a breakpoint, exception, or `Pause` request interrupts it. `SteppingState::StepOver` is armed by `Command::Next` with `(start_call_depth, start_file_path, start_line_number)`; it pauses only when `current_frame_depth <= start_call_depth`, `current_line_number > 0`, and either the source line or file path has changed, ensuring called functions run to completion without stopping. `SteppingState::StepIn` is armed by `Command::StepIn` with `(start_file_path, start_line_number)` and pauses on any line or file change where `current_line_number > 0`, entering callees that carry source maps. `SteppingState::StepOut` is armed by `Command::StepOut` with `target_call_depth` and pauses as soon as `current_frame_depth < target_call_depth`. Whenever any stepping mode triggers, `stepping_state` resets to `SteppingState::None` and `last_pause_reason` is set to `"step"`.

When `virtual_machine.run_debug(controller)` returns to `run_until_stop`, buffered stdout is flushed and `DebugSignal::Pause` emits `Event::Stopped` with a `StoppedEventReason` mapped from `last_pause_reason` (`"breakpoint"`, `"step"`, `"pause"`, `"exception"`, defaulting to `Step`). `DebugSignal::Continue` with a halted VM or empty `call_frames`—or `DebugSignal::Terminate`—emits `Event::Terminated(None)` and `Event::Exited` with the VM's exit code.

---

## References

### Uses / Redirects To
- [DAP Index](README.md) — Parent category overview of the `solix-dap` subsystem.
- [DAP Server & Message Transport](protocol.md) — Dispatches `SetBreakpoints`, `SetFunctionBreakpoints`, `SetExceptionBreakpoints`, `Continue`, `Next`, `StepIn`, `StepOut`, and `Pause`.
- [Debuggee Compilation & Launch Pipeline](launch.md) — Compiles debuggees with `SourceMapEntry` tables and re-resolves pre-launch breakpoints.
- [Interactive Debug Expression Evaluator](evaluator.md) — Evaluates conditional breakpoint guards, hit-count expressions, and logpoint templates.
- [Virtual Machine](../../../runtime/embedding/virtual_machine.md) — Defines `VmDebugHook`, `DebugSignal`, and `VirtualMachine::run_debug`.

### Used By / Referenced From
- [DAP Index](README.md) — Indexes `breakpoints.md` as the breakpoint and stepping specification.
- [DAP Server & Message Transport](protocol.md) — Delegates breakpoint registration and stepping state transitions to `DapController`.
