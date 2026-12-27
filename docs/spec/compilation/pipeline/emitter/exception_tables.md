# Zero-Cost Exception Handler Tables (`exceptions.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/emitter/exceptions.rs`](../../../../../crates/solix-compilation/src/phases/emitter/exceptions.rs), [`crates/solix-common/src/bytecode/function.rs`](../../../../../crates/solix-common/src/bytecode/function.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Solix implements structured exception handling (`try` / `catch` / `finally` and `throw`) using zero-cost sidecar handler tables rather than runtime try-frame push/pop instructions. Entering a protected `try` block emits zero setup opcodes when no `finally` clause is present; instead, [`exceptions.rs`](../../../../../crates/solix-compilation/src/phases/emitter/exceptions.rs) records half-open instruction program-counter intervals `[try_start_pc, try_end_pc)` in `CompiledFunction::exception_handlers` as [`ExceptionHandlerEntry`](../../../../../crates/solix-common/src/bytecode/function.rs) descriptors.

By encoding exception dispatch metadata out-of-band alongside the instruction stream, normal non-throwing execution pays no runtime registration cost. When `OpCode::Throw` executes, the VM consults the sorted handler ranges, matches typed `catch` filters or catch-all `finally` unwind entries, releases any reference-counted registers that were live inside the aborted region (`try_ref_regs`), and transfers control directly to `handler_pc`.

> [!NOTE]
> For runtime stack-unwinding behavior, handler matching priority, and Cranelift JIT eligibility rules for functions containing exception tables, consult [Runtime Stack Unwinding](../../../runtime/memory/unwinding.md) and the [Bytecode Interpreter Specification](../../../runtime/execution/interpreter.md).

## `ExceptionHandlerEntry` Structure and PC Ranges

Each entry in `CompiledFunction::exception_handlers` is an `ExceptionHandlerEntry` struct defined in [`crates/solix-common/src/bytecode/function.rs`](../../../../../crates/solix-common/src/bytecode/function.rs). Its `try_start_pc` (`u32`) marks the inclusive bytecode instruction index where the protected region begins, and `try_end_pc` (`u32`) marks the exclusive instruction index immediately following the protected region. When a `catch` clause specifies a concrete exception class, `catch_type_symbol` (`Option<String>`) stores the normalized type symbol mangled through `Emitter::mangle_extern_class_symbol` so cross-package exception classes retain their `<pkg>#<sha256_16>::` identity; catch-all unwinding entries set `catch_type_symbol` to `None`.

Each entry also records `catch_reg` (`u16`), the virtual register allocated to receive the thrown exception object upon entering the handler; `handler_pc` (`u32`), the target instruction index of the `catch` or `finally` block; `finally_pc` (`Option<u32>`), the instruction index of the associated `finally` block if one exists; and `try_ref_regs` (`Vec<u16>`), the list of reference-counted registers allocated within the protected span so the runtime unwinder can emit deterministic RAII `DecRef` releases when unwinding out of the protected region.

## Normal `try` / `catch` Emission and Register Reservation

In `Emitter::emit_try_statement`, if a `finally` block is present, the emitter first allocates a temporary `pending_register`, initializes it to `null` with `OpCode::LoadNull`, and tracks it via `track_reference_register`. It then records `try_start_pc` as the current instruction length, pushes the `finally` block onto `self.finally_stack` if present, snapshots `function.reference_registers` into `ref_regs_before`, and lowers `try_stmt.try_block`.

After `try_block` finishes, the emitter computes `try_ref_regs` as the delta of newly tracked reference registers added during the `try` block, pops `finally_stack`, records `try_end_pc`, and emits an unconditional `OpCode::Jump` (`normal_jump`) that bypasses all `catch` clauses when execution completes without throwing.

> [!IMPORTANT]
> Before lowering any `catch` clause, `emit_try_statement` calls `self.allocator.exclude_from_free(&try_ref_regs)` and restores them only after all `catch` blocks complete via `return_to_free(&try_ref_regs)`. Reserving these registers prevents `catch` locals from overwriting `try_ref_regs` slots while the unwinder may still need to inspect or release them.

For each `catch` clause, the emitter records `handler_pc`, opens a fresh lexical scope (`allocator.enter_scope()`), allocates `catch_reg` for the bound exception variable, tracks `catch_reg` as a reference register, and pushes an `ExceptionHandlerEntry` covering `[try_start_pc, try_end_pc)` with `finally_pc: None` (patched once the `finally` PC is known). After lowering `catch.block` inside an updated `finally_stack`, the emitter computes `catch_cleanup_regs` (combining newly tracked `catch` reference registers, `catch_reg`, and `try_ref_regs`), records `(handler_pc, catch_end_pc, catch_cleanup_regs)` in `catch_finally_ranges`, emits `emit_block_exit_arc_cleanup()`, exits the `catch` scope, and emits an `exit_catch` `OpCode::Jump` to branch past remaining handlers.

## `finally` Paths, Unwinding Entries, and Rethrow Logic

When `try_stmt.finally_block` is absent, `emit_try_statement` patches `normal_jump` and every `exit_catch` jump directly to `exit_pc` past the end of all `catch` handlers. When a `finally` block is present, the emitter records `finally_pc` at the current instruction offset and retroactively sets `handler.finally_pc = Some(finally_pc)` on every handler registered for `[try_start_pc, try_end_pc)`.

To guarantee that `finally` executes even when an exception escapes without matching any `catch` clause—or when an exception is thrown or rethrown from inside a `catch` block—the emitter appends catch-all (`catch_type_symbol: None`) unwinding entries targeting `handler_pc: finally_pc` and `catch_reg: pending_register`. One catch-all entry covers `[try_start_pc, try_end_pc)` with `try_ref_regs`, and one catch-all entry covers each non-empty `[catch_start, catch_end)` range from `catch_finally_ranges` with `catch_cleanup_regs`. Each `catch` block is wrapped in `allocator.begin_try_scope()` / `end_try_scope()` so inner reference registers cannot be recycled before `catch_cleanup_regs` are released on unwind.

The emitter then patches `normal_jump` and all `catch_jumps` to `normal_target` (the start of the inline `finally` block) and lowers `finally_block` once. Immediately following the `finally` body, it emits a conditional rethrow sequence using `pending_register`: `OpCode::JumpIfFalse` skips the rethrow when `pending_register` is `null` (normal fallthrough or handled `catch`), whereas a non-null pending exception executes `OpCode::Throw` on `pending_register` to resume stack unwinding toward enclosing handlers, after which `pending_register` is reset with `OpCode::LoadNull` and freed.

> [!WARNING]
> Early control-flow exits (`return`, `break`, or `continue`) inside a `try` or `catch` block do not reach the inline `finally` at the bottom of `emit_try_statement`. Instead, [`control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs) invokes `emit_active_finally_blocks_up_to` to inline each active `finally` block from `self.finally_stack` before branching or returning.

## Throwing Exceptions (`throw`)

`Emitter::emit_throw_statement` lowers `throw expr;` by evaluating `throw_stmt.expression` into a temporary register `r_val`, emitting `OpCode::Throw` with `r_val` in `src1`, and freeing `r_val`. Because `OpCode::Throw` transfers control to the runtime unwinder rather than continuing sequentially, any subsequent cleanup in the current frame is driven by the matching `ExceptionHandlerEntry` table rather than post-throw instructions.

## References

### Uses / Redirects To
- [ARC Insertion](arc_insertion.md) — Explains `reference_registers` tracking, `emit_block_exit_arc_cleanup`, and deterministic `DecRef` insertion.
- [External Mangler](external_mangler.md) — Documents `mangle_extern_class_symbol` used to qualify cross-package `catch_type_symbol` names.
- [Runtime Stack Unwinding](../../../runtime/memory/unwinding.md) — Specifies runtime handler resolution, `try_ref_regs` cleanup, and `finally` dispatch on `OpCode::Throw`.
- [Runtime VM ISA](../../../runtime/execution/isa.md) — Defines `OpCode::Throw`, `OpCode::Jump`, `OpCode::JumpIfFalse`, and `OpCode::LoadNull`.

### Used By / Referenced From
- [Bytecode Emitter Index](README.md) — Indexes zero-cost exception handler table emission within the emitter subsystem.
- [Try / Catch / Finally Statement](../../../language/statements/control_flow/try.md) — Delegates bytecode range layout and `ExceptionHandlerEntry` construction to this specification.
- [Throw Statement](../../../language/statements/control_flow/throw.md) — References `emit_throw_statement` and runtime `OpCode::Throw` table lookup.
- [SLXB Format](../../outputs/slxb_format.md) — Serializes `CompiledFunction::exception_handlers` into the binary function table.
