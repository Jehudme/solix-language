# Control Flow & Loop Lowering (`control_flow.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs) |
| **Last Verified** | `2026-12-12` |

## Summary

`control_flow.rs` implements `Emitter::emit_statement` and lowers all structured imperative control flow—blocks, conditionals (`if`/`else`, `switch`), loops (`while`, `do..while`, `for`), non-local jumps (`break`, `continue`, `return`), exception blocks (`try`/`catch`/`finally`, `throw`), assertions (`assert`), and process termination (`exit`)—into linear 64-bit bytecode instructions.

Because bytecode is emitted in a single forward pass over the AST, forward branch targets are not yet known when conditional or unconditional jump instructions are written. The emitter solves this with `patch_jump_offset` and a stack of `LoopContext` records that accumulate pending `break_patches` and `continue_patches` instruction indices until their target program counters (PCs) are reached.

> [!IMPORTANT]
> Non-local exits (`break`, `continue`, and `return`) cannot simply emit a bare `Jump` instruction: they must first inline any active `finally` blocks up to the target scope depth and emit `OpCode::DecRef` for every reference-typed local register allocated inside the scopes being exited.

## Jump Backpatching & Branch Lowering

All branch instructions (`Jump`, `JumpIfFalse`, `JumpIfTrue`) use `Instruction::format_c`, which encodes a signed 32-bit PC-relative `offset` (`target_pc - jump_instruction_pc`) alongside the opcode, flags, and condition register `cond_reg`. When emitting an `if` statement (`emit_if_statement`), the emitter evaluates the condition into `r_cond`, emits `JumpIfFalse` with placeholder offset `0` at `jump_false_pc`, frees `r_cond`, and lowers `then_branch`. If an `else_branch` is present, it emits a placeholder `Jump` at `jump_exit_pc`, backpatches `jump_false_pc` to the start of `else_branch`, lowers `else_branch`, and backpatches `jump_exit_pc` to the instruction following the `else` block. When no `else` branch exists, `jump_false_pc` is backpatched directly to the exit PC.

Backpatching is performed by `patch_jump_offset(&mut self, instruction_index: usize, offset: i32)`, which reads the existing instruction at `instruction_index`, preserves its `OpCode`, `flags`, and `cond_reg`, and reconstructs `Instruction::format_c(opcode, flags, cond_reg, offset)`. If a computed branch distance cannot be represented within a signed 32-bit offset, emission fails with `E0304` (`EmissionError::JumpOffsetOverflow`) as cataloged in [Emission Diagnostics](../../diagnostics/emission_errors.md).

`emit_switch_statement` pushes a `LoopContext` marked with `is_switch: true` so `break` statements inside `case` arms target the switch exit without hijacking `continue` statements belonging to an enclosing loop. It evaluates the discriminant once, emits equality comparisons and conditional jumps for each case pattern, backpatches fallthrough and body jumps, and patches all `break_patches` to the switch exit PC.

## Loop Contexts, Break & Continue

Each active loop pushes a `LoopContext` onto `loop_stack` recording `break_patches: Vec<usize>`, `continue_patches: Vec<usize>`, `scope_depth: usize` (the `RegisterAllocator::scope_depth()` at loop entry), `finally_depth: usize` (the `finally_stack.len()` at loop entry), and `is_switch: bool`.

In `emit_while_statement`, `header_pc` is recorded before evaluating the loop condition (`JumpIfFalse` to exit), followed by the loop body. Once the body finishes, `continue_patches` are backpatched to `header_pc`, an unconditional backward `Jump` with negative offset `header_pc - loop_end_pc` is emitted, and both `exit_jump_pc` and `break_patches` are backpatched to `exit_pc`. `emit_do_while_statement` records `body_pc` before the body, backpatches `continue_patches` to `cond_pc` after the body, and emits a backward `JumpIfTrue` to `body_pc`.

In `emit_for_statement`, the emitter enters a dedicated lexical scope (`allocator.enter_scope()`) before lowering the optional initializer so loop-header variables remain scoped to the `for` statement. After the optional condition check and loop body, `continue_patches` are backpatched to `update_pc` (just before the optional update expression, rather than `header_pc`), ensuring `continue` always executes the loop increment before re-testing the condition. The loop ends with a backward `Jump` to `header_pc`, backpatches `exit_jump_pc` and `break_patches` to `exit_pc`, and exits the `for` scope.

## Lexical ARC Cleanup & Non-Local Exits

Every block statement (`emit_block_statement`) calls `allocator.enter_scope()`, lowers its child statements, invokes `emit_block_exit_arc_cleanup()` to release reference-typed locals declared in that block (emitting `OpCode::DecRef` followed by `OpCode::LoadNull` so recycled registers never retain stale pointers), and calls `allocator.exit_scope()`.

When `emit_statement` encounters `Statement::Break`, it inspects the innermost `LoopContext` on `loop_stack`, emits any active `finally` blocks down to `target_finally_depth` via `emit_active_finally_blocks_up_to`, and iterates over `self.allocator.scopes_allocated_from(loop_depth)`. For every register where `self.allocator.is_active_ref(register)` is true, it emits `OpCode::DecRef` before emitting the placeholder `Jump` recorded in `break_patches`. `Statement::Continue` performs the identical `finally` inlining and `DecRef` cleanup, searching `loop_stack` in reverse for the nearest enclosing context with `!context_item.is_switch` so `continue` inside a `switch` targets the enclosing loop rather than the `switch` itself.

`emit_assert_statement` evaluates the assertion condition, jumps over the failure path on `JumpIfTrue`, formats `"AssertionError: ..."` via the constant pool or dynamic message expression, and throws; `emit_exit_statement` evaluates the exit status expression and emits `OpCode::Exit`.

### Concrete `.slxasm` Backpatching & Loop Lowering Example

For an `if`/`else` branch inside a `for` loop (`for (int32 i = 0; i < n; i++) { if (i == target) { break; } }`), placeholder `0` offsets written during the forward AST walk are backpatched once the `else`/exit/update PCs are reached:

```text
; During forward emission (before backpatching)             ; After patch_jump_offset completes
0000  LOAD_I32         r2, 0                                0000  LOAD_I32         r2, 0
0001  LT_I32           r3, r2, r0                           0001  LT_I32           r3, r2, r0
0002  JUMP_IF_FALSE    r3, @0002 (+0)  ; exit_jump_pc       0002  JUMP_IF_FALSE    r3, @0009 (+7)
0003  EQ_I32           r4, r2, r1                           0003  EQ_I32           r4, r2, r1
0004  JUMP_IF_FALSE    r4, @0004 (+0)  ; if_false_pc        0004  JUMP_IF_FALSE    r4, @0006 (+2)
0005  JUMP             @0005 (+0)      ; break_patches[0]   0005  JUMP             @0009 (+4)
0006  LOAD_I32         r5, 1           ; update_pc          0006  LOAD_I32         r5, 1
0007  ADD_I32          r2, r2, r5                           0007  ADD_I32          r2, r2, r5
0008  JUMP             @0001 (-7)      ; back to header_pc  0008  JUMP             @0001 (-7)
0009  RETURN                           ; exit_pc            0009  RETURN
```

---

## References

### Uses / Redirects To
- [Emitter Index](README.md) — Places control flow lowering within the bytecode emitter subsystem.
- [Bytecode Emitter Driver](bytecode_emitter.md) — Calls `emit_statement` for function bodies and manages `finally_stack` and `reference_registers`.
- [Register Allocator](register_allocator.md) — Provides `scope_depth`, `enter_scope`, `exit_scope`, and `scopes_allocated_from` for lexical lifetime tracking.
- [ARC Insertion](arc_insertion.md) — Details `emit_block_exit_arc_cleanup` and `emit_return_arc_cleanup` semantics.
- [Exception Tables](exception_tables.md) — Explains `try`/`catch`/`finally` handler table emission invoked by `emit_try_statement`.
- [Emission Errors](../../diagnostics/emission_errors.md) — Documents `E0304` (`JumpOffsetOverflow`) for out-of-range branch offsets.

### Used By / Referenced From
- [Emitter Index](README.md) — Indexes this specification as the control flow lowering module.
- [Closures Lowering](closures.md) — Calls `emit_block_statement` with a fresh `LoopContext` stack when lowering block-bodied lambdas.
