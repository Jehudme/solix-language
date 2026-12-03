# Table-Driven Zero-Cost Exception Unwinding

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/exceptions/unwinder.rs`](../../../../crates/solix-runtime/src/exceptions/unwinder.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Solix implements zero-cost, table-driven exception unwinding so `try` blocks incur zero runtime instructions along the non-throwing execution path. Every compiled function stores a static `exception_handlers: Vec<ExceptionHandlerEntry>` table describing protected instruction-PC intervals, optional typed `catch` filters, `finally` targets, and register-level ARC cleanup sets. When a [`throw`](../../language/statements/control_flow/throw.md) instruction executes, the VM suspends normal dispatch and walks active call frames to locate the innermost matching handler.

Unwinding integrates directly with [deterministic ARC](arc.md) so no heap object, `try`-scoped local, or in-flight exception payload is leaked or prematurely freed when control jumps out of nested calls. Before transferring control to a `catch` or `finally` handler—and whenever popping an unmatched frame—the unwinder invokes `Vm::release_reference` on scoped reference registers, triggering `~ClassName()` destructors deterministically in reverse stack order. If unwinding reaches the bottom of the call stack without a matching handler, the VM releases the in-flight exception reference and traps with `RuntimeError::UserException` ([`R0014`](../errors/runtime_traps.md)).

> [!IMPORTANT]
> `crates/solix-runtime/src/exceptions/unwinder.rs` compiles under `#![forbid(unsafe_code)]`, and native C-ABI calls are wrapped in `std::panic::catch_unwind` at the FFI boundary so host panics never unwind across guest VM frames unsafely.

## `ExceptionHandlerEntry` Table & Innermost Scope Matching

Each `ExceptionHandlerEntry` in `solix_common::bytecode::function` encodes a half-open instruction range `[try_start_pc, try_end_pc)`, an optional `catch_type_symbol: Option<String>`, a destination `catch_reg: u16` for the caught value, the target `handler_pc: u32`, an optional `finally_pc: Option<u32>`, and `try_ref_regs: Vec<u16>` listing reference-counted registers active inside that `try` block.

For standalone interval lookups, `unwinder::find_matching_handler(handlers, pc)` iterates `handlers` in reverse order (`handlers.iter().rev()`) and returns the first entry satisfying `pc >= handler.try_start_pc && pc < handler.try_end_pc`, ensuring innermost nested blocks match before outer enclosing blocks. During full VM `throw` dispatch, the VM evaluates `cur_pc = frame.pc.saturating_sub(1)` across all entries in `func.exception_handlers` and selects the matching entry with the narrowest span (`span_len = try_end_pc - try_start_pc`). When a `catch` and a `finally` (`catch_type_symbol == None`) share the exact same `try` span, an explicit typed `catch` takes precedence over the catch-all `finally` entry.

## Typed `catch` Resolution & `finally` Execution

When `catch_type_symbol` is `None`, the entry matches any thrown value unconditionally (used for catch-all blocks and `finally` dispatch). When `catch_type_symbol` is `Some(type_symbol)`, the unwinder checks whether `exc_val` is a non-null `Value::Ref(object_address)` and resolves type compatibility dynamically:

- **String & Built-in Assertion Errors:** If the target block carries `BlockTag::String`, the unwinder reads its UTF-8 text. Strings prefixed with `"AssertionError:"` match `AssertionError`, `Exception`, `RuntimeException` (qualified or unqualified), as well as `string`, `std::string`, and `std.string`. General strings match `string`, `std::string`, `std.string`, and `solix.core.String`.
- **Class Vtable Hierarchy:** For `BlockTag::Object` instances, the unwinder reads the 32-bit `vtable_id` at `object_address`, resolves `type_symbol` via `context.resolve_vtable_info(type_symbol)` (or fallback suffix matching across `context.all_classes`), and tests subtype compatibility via `is_instance_of(object_vtable_id, target_vtable_id)`.

When a `finally` block executes after a caught or uncaught exception, compiler-emitted bytecode re-throws or resumes propagation at the end of the `finally` body if an exception was pending, preserving `finally` ordering across nested scopes.

## In-Flight Exception Ownership, Frame Cleanup & `R0014` Trap

To guarantee that `exc_val` cannot be freed while its originating frame or intermediate frames are torn down, the unwinder checks whether `exc_reg` in the throwing frame holds an owned local (`throwing_func.reference_registers.contains(&reg_idx)`) or an owned temporary (`reg_idx >= throwing_func.param_count`). If owned, the slot in `register_stack` is cleared to `Value::Null` to transfer ownership into the unwinder; otherwise (for borrowed parameters), the unwinder calls `arc::inc_ref` to retain an in-flight reference.

Once a handler matches in the current frame, the unwinder releases every non-`catch_reg` register in `handler.try_ref_regs` whose `Value::Ref` address is non-zero and distinct from `exc_val`, clears those slots to `Value::Null`, writes `exc_val` into `handler.catch_reg`, and sets `frame.pc = handler.handler_pc`. If no handler in the current frame matches, the unwinder releases every `Value::Ref` in `func.reference_registers` for that frame via `Vm::release_reference`, pops the frame from `call_frames`, and repeats in the caller frame. If `call_frames` empties or unwinds past `target_depth`, the unwinder formats the exception message, releases any retained in-flight exception reference, and returns `RuntimeError::UserException` ([`R0014`](../errors/runtime_traps.md)).

---

## References

### Uses / Redirects To
- [Deterministic Automatic Reference Counting (ARC)](arc.md) — Provides `inc_ref` for in-flight exception retention and `Vm::release_reference` for `try_ref_regs` and popped frame cleanup.
- [8-Byte `BlockHeader` & Object Memory Layout](object_layout.md) — Defines `BlockTag::String` and `BlockTag::Object` inspected during typed `catch` resolution.
- [Throw Statement](../../language/statements/control_flow/throw.md) — Specifies the Solix `throw` statement semantics that initiate table-driven stack unwinding.
- [Runtime Traps](../errors/runtime_traps.md) — Documents `UserException` (`R0014`) raised when an exception unwinds past the top-level frame uncaught.

### Used By / Referenced From
- [Memory & ARC Management Index](README.md) — Indexes table-driven exception unwinding alongside ARC and heap management.
- [Call Frames](../execution/call_frames.md) — Describes the `CallFrame` register window popped and cleaned up during frame unwinding.
