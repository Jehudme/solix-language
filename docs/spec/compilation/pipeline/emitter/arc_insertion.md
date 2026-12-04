# Deterministic ARC `IncRef`/`DecRef` Insertion

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Solix manages heap-allocated values through deterministic Automatic Reference Counting (ARC) whose retain (`OpCode::IncRef`) and release (`OpCode::DecRef`) operations are inserted statically during bytecode emission rather than deferred to a tracing garbage collector. Because the Register VM executes fixed 8-byte instructions over virtual register windows without implicit stack-slot scanning, the emitter in [`emitter.rs`](../../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) and [`control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs) must balance every strong reference transfer at variable initialization, assignment, aggregate construction, lexical block exit, loop transfer, and function return.

The emitter distinguishes between **owned** expression results (newly allocated objects, arrays, tuples, closures, or function call returns that already carry a `+1` reference count) and **borrowed** references (identifiers, field reads, array element reads, and casts over borrowed expressions). By combining `is_reference_expr`, `is_borrowed_reference`, and scope-level register tracking in `CompiledFunction::reference_registers`, the compiler inserts `IncRef` only when an alias is created from a borrowed source and emits `DecRef` deterministically when a binding is overwritten or leaves lexical scope.

> [!NOTE]
> For runtime heap header layouts, reference-count saturation, destructor invocation (`~ClassName()`), and cycle-collector interaction when `DecRef` reaches zero, consult [Runtime ARC Memory Management](../../../runtime/memory/arc.md) and the [Cycle Collector Specification](../../../runtime/memory/cycle_collector.md).

## Ownership Classification and Reference Tracking

The emitter tracks which virtual registers hold reference-counted values inside `CompiledFunction::reference_registers` via `Emitter::track_reference_register`. Whenever a local variable or compiler-managed temporary (such as a `catch` variable or pending-exception slot) holds a type for which `Type::is_reference_type()` is `true`—or an unspecialized `Type::GenericParameter` or `Type::Unresolved` that may instantiate to a reference type—its register index is recorded in `reference_registers` and associated with the active lexical scope in [`RegisterAllocator`](register_allocator.md).

To avoid redundant retain/release pairs, `Emitter::is_reference_expr` identifies expressions that yield reference-typed values, while `Emitter::is_borrowed_reference` determines whether evaluating an expression produces an unowned alias or a fresh `+1` owned reference. Identifiers (excluding direct function symbols), member accesses (excluding static function symbols), array element accesses, and casts wrapping a borrowed expression return `true` from `is_borrowed_reference`. Conversely, `NewInstance`, `ArrayCreation`, `ArrayLiteral`, `TupleCreation`, `Lambda`, and call expressions return `false` because the callee or allocator already transfers an owned `+1` reference to the destination register.

## Copy, Overwrite, and Aggregate Insertion Rules

When initializing a reference-typed local variable in `emit_variable_declaration_statement`, the emitter evaluates the initializer expression and checks `is_borrowed_reference(init)`. If the initializer is borrowed, the emitter emits `OpCode::IncRef` on the target local register so the new binding holds its own strong reference; if the initializer is already owned (for example, `new User()`), no `IncRef` is emitted because ownership transfers directly into `local_reg`.

Reassigning an existing reference-typed local variable requires careful ordering to preserve soundness under self-assignment and aliasing. In `emit_expression` for `Expression::Assignment`, the emitter first evaluates the right-hand side into `r_val`, emits `OpCode::IncRef` on `r_val` when `is_borrowed_reference(value)` holds, and only *then* emits `OpCode::DecRef` on `local_reg` before moving `r_val` into `local_reg`. Incrementing the new value before decrementing the old value guarantees that assigning a variable to itself—or to another alias of the sole remaining reference—never drops the reference count to zero prematurely.

> [!IMPORTANT]
> Direct evaluation into `local_reg` (`is_direct_eval_safe`) is explicitly disabled whenever `is_ref` is `true`. Evaluating an expression directly into an occupied reference register would overwrite the previous handle before `DecRef` could release it, leaking the prior heap object.

For aggregate constructors such as `ArrayLiteral` and `TupleCreation`, `OpCode::SetArray` retains the stored element inside the runtime container. Consequently, if an element expression is an owned temporary (`!self.is_borrowed_reference(elem)`), the emitter emits `OpCode::DecRef` on the temporary register immediately after `SetArray` so the temporary's `+1` ownership does not leak once the container holds its own reference. Ternary expressions (`emit_ternary`) apply the symmetric rule: if the result is reference-typed and either branch yields a borrowed reference, `OpCode::IncRef` is emitted at the end of that branch before jumping to the merge point so both control-flow paths converge with an owned `+1` result in `dst`.

## Lexical Scope Exits and Unwind Cleanup

Every lexical block opened by `allocator.enter_scope()` balances its reference-typed locals upon normal exit through `Emitter::emit_block_exit_arc_cleanup`. This helper iterates over `allocator.current_scope_allocated()` and emits `OpCode::DecRef` for every register present in `function.reference_registers` before calling `allocator.exit_scope()`. For expression blocks (`Expression::Block`) that yield a value in `val_reg`, `Emitter::emit_block_exit_arc_cleanup_except(Some(val_reg))` releases every other reference register in the exiting scope while preserving `val_reg` so the block's result survives scope teardown.

Early control-flow transfers (`break`, `continue`, and `return`) unwind active scopes deterministically before jumping. Loop statements record their enclosing scope depth in `LoopContext`, and `break`/`continue` unwind inner lexical scopes and execute any active `finally` blocks via `emit_active_finally_blocks_up_to` prior to branching. For exception-induced unwinding, [`exceptions.rs`](../../../../../crates/solix-compilation/src/phases/emitter/exceptions.rs) records the set of reference registers allocated inside each protected `try` (and `catch`) region in `ExceptionHandlerEntry::try_ref_regs` and excludes those registers from reuse across `catch` clauses, allowing the [Runtime Unwinder](../../../runtime/memory/unwinding.md) to emit deterministic releases along exceptional paths.

## Return Move Optimization and `finally` Snapshotting

Returning a value from a function in `emit_return_statement` applies a move optimization when the returned expression is an owned local variable (`aliases_local` is `true`, meaning the expression is a simple `Expression::Identifier` whose local slot equals `evaluated_return_register`, and `is_returning_owned_local` is `true`). When `finally_stack` is empty, the emitter avoids an unnecessary `IncRef`/`DecRef` pair on that local variable: it calls `emit_return_arc_cleanup(Some(active_return_register))`, which emits `OpCode::DecRef` for every active reference register across all enclosing scopes *except* `active_return_register`, and then emits `OpCode::ReturnValue` to transfer the local's `+1` reference directly to the caller.

If the returned expression is a borrowed reference that does not alias a local variable (such as a field read `this.name` or array element `items[0]`), and `finally_stack` is empty, the emitter emits `OpCode::IncRef` on `evaluated_return_register` before calling `emit_return_arc_cleanup(Some(active_return_register))`. This ensures the caller receives an independent `+1` reference even as all local frame registers—including the aggregate container holding the borrowed field—are released.

> [!WARNING]
> When `finally_stack` is non-empty and `aliases_local` is `true`, move optimization is bypassed. Because inline `finally` blocks execute *before* `ReturnValue` and may mutate or reassign the local variable, `emit_return_statement` copies `evaluated_return_register` into a fresh temporary `saved_reg`, emits `OpCode::IncRef` on `saved_reg` for reference types, executes `emit_active_finally_blocks_up_to(0)`, and then calls `emit_return_arc_cleanup(Some(saved_reg))` so the snapshotted return value cannot be corrupted or prematurely freed by `finally` cleanup.

For `void` returns (`return;`), `emit_return_statement` runs `emit_active_finally_blocks_up_to(0)`, calls `emit_return_arc_cleanup(None)` to release every reference register in the frame, and emits `OpCode::Return`. Implicit fallthrough at the end of a function or `@init` block in [`pipeline.rs`](../../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs) and [`static_layout.rs`](../../../../../crates/solix-compilation/src/phases/emitter/static_layout.rs) performs the same `emit_return_arc_cleanup(None)` teardown before emitting `OpCode::Return`.

### Concrete `.slxasm` `IncRef` / `DecRef` Placement Example

Consider a function taking a borrowed object parameter `a` (`r0`), allocating an owned local `b = new Box()` (`r1`), overwriting `b = a` (borrowed assignment: retain new before releasing old), and returning `b` via return move optimization (no `finally` active):

```text
; Source:
;   Box demo(Box a) {
;       Box b = new Box();   // owned +1 allocation (no INC_REF)
;       b = a;               // borrowed RHS: INC_REF new before DEC_REF old
;       return b;            // move optimization: return r1 directly, DEC_REF other locals only
;   }

.function app::demo/1(params: 1) -> frame_size: 3, refs: [0, 1]
  .source_id: 0, static_base: 0
  .code:
    0000  ALLOC_OBJECT     r1, vtable:1, size:16B  ; b = new Box() (owned +1, no INC_REF)
    0001  MOV              r2, r0                  ; evaluate borrowed RHS 'a' into r_val (r2)
    0002  INC_REF          r2                      ; retain new value BEFORE releasing old b
    0003  DEC_REF          r1                      ; release previous Box handle in b
    0004  MOV              r1, r2                  ; b = r_val
    0005  DEC_REF          r0                      ; return cleanup: release non-returned ref param r0
    0006  RETURN_VALUE     r1                      ; transfer b's +1 ownership directly to caller
```

## References

### Uses / Redirects To
- [Register Allocator](register_allocator.md) — Defines lexical `ScopeLevel` tracking, `current_scope_allocated()`, and `all_allocated_registers()` consumed by ARC cleanup helpers.
- [Control Flow Lowering](control_flow.md) — Coordinates `LoopContext`, `return` statement lowering, and block-exit `DecRef` emission across branches and loops.
- [Exception Tables](exception_tables.md) — Records `try_ref_regs` inside `ExceptionHandlerEntry` and reserves live registers across `catch` clauses for exceptional unwinding.
- [Runtime ARC Memory Management](../../../runtime/memory/arc.md) — Specifies runtime `IncRef`/`DecRef` execution, `BlockHeader` reference counts, and destructor dispatch.
- [Runtime VM ISA](../../../runtime/execution/isa.md) — Documents the 8-byte binary encoding of `IncRef`, `DecRef`, `ReturnValue`, and `Return`.

### Used By / Referenced From
- [Bytecode Emitter Index](README.md) — Lists deterministic ARC insertion as a core responsibility of the register bytecode emitter.
- [Compilation Architecture](../../../../architecture/compilation.md) — Integrates ARC insertion into the end-to-end compilation pipeline.
- [Return Statement](../../../language/statements/control_flow/return.md) — Delegates return-value ownership transfer, move optimization, and `finally` snapshotting to this specification.
- [Block Statement](../../../language/statements/control_flow/block.md) — References lexical scope-exit `DecRef` emission for deterministic local destruction.
