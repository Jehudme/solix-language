# Continue Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs), [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `continue` statement terminates the current iteration of the nearest enclosing loop (`while`, `do..while`, or `for`) and transfers control directly to that loop's continuation point. Unlike [Break Statement](break.md), which applies to both loops and `switch` statements, `continue;` exclusively targets loop constructs and bypasses enclosing `switch` contexts to skip directly to the next iteration of the surrounding loop.

During compilation, the parser produces a `ContinueStatement`, the semantic binder checks loop nesting depth (`E0219`), and [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs) emits cleanup code before jumping. Any active `finally` blocks inside the targeted loop run in LIFO order, all [ARC](../../../runtime/memory/arc.md) reference registers allocated inside the loop body scopes are decremented with `OpCode::DecRef`, and the emitted `OpCode::Jump` is backpatched to the enclosing loop's specific continuation target (`header_pc` for `while`, `cond_pc` for `do..while`, or `update_pc` for `for`).

> [!IMPORTANT]
> Using `continue;` outside any enclosing `for`, `while`, or `do..while` loop—even inside a top-level `switch` statement—is rejected by the Pass 3 binder with `E0219` (`BreakOrContinueOutsideLoop`).

## Syntax and Lexical Grammar

```ebnf
continue_stmt ::= "continue" ";" ;
```

In [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_continue_statement` consumes `TokenKind::KeywordContinue` and immediately calls `consume_semicolon()` to enforce the trailing `;`, recording the combined source coordinates in `ContinueStatement { span }`. Solix does not support labeled `continue <label>;` syntax; any token other than `;` immediately after `continue` raises a syntax error. Consult the [Lexical Specification](../../lexical.md) and [Parser Pipeline](../../../compilation/pipeline/parser.md) for tokenization and error recovery details.

## Contextual Rules, Modifiers, and Type Semantics

The `continue` statement is permitted solely within executable statements enclosed by a `while`, `do..while`, or `for` loop inside a method, constructor, destructor, free function, operator, or lambda body. No visibility, storage, or dispatch modifiers apply to `continue;`, and it produces no value.

In [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), `visit_continue_statement` checks only `self.loop_depth == 0`—intentionally ignoring `self.switch_depth`—and emits `E0219` (`BreakOrContinueOutsideLoop`) when no loop encloses the statement. Consequently, placing `continue;` inside a `switch` arm that is itself inside a loop targets the enclosing loop rather than the `switch`, whereas placing `continue;` inside a standalone `switch` fails with `E0219`. Like `break;`, `continue;` inside a `try` or `catch` block nested in a loop targets the loop, while `statement_definitely_returns` treats `Statement::Continue(_)` as `false`.

> [!NOTE]
> Inside a `for` loop, `continue;` executes the loop's `update` expression before re-evaluating `condition`, whereas in `while` it jumps directly to the predicate header and in `do..while` it jumps to the bottom `while (cond)` evaluation.

## Ownership, Lowering, and Runtime Behavior

In [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs), the `Statement::Continue` emitter arm searches `loop_stack` in reverse via `.iter().rev().find(|context_item| !context_item.is_switch)` so any enclosing `switch` frame on `loop_stack` is skipped over to locate the true innermost loop context. Before emitting the branch, the emitter invokes `emit_active_finally_blocks_up_to(target_finally_depth)` using the loop context's saved `finally_depth`, executing every `finally` block located inside that loop in LIFO order while leaving `finally` blocks outside the loop undisturbed.

Next, the emitter iterates over `self.allocator.scopes_allocated_from(active_loop.scope_depth)` and emits `OpCode::DecRef` for every tracked reference register in `self.function.reference_registers`. This guarantees that heap-allocated strings, objects, arrays, tuples, and closures created during the skipped iteration do not leak when bypassing the end of the loop body block. Finally, it emits `OpCode::Jump` and appends the instruction index to `active_loop.continue_patches`. Each loop emitter patches those jumps to its exact continuation PC: `header_pc` in `emit_while_statement`, `cond_pc` in `emit_do_while_statement`, and `update_pc` in `emit_for_statement`. In the optimizer, [`crates/solix-compilation/src/phases/optimizer/bytecode_optimizer.rs`](../../../../../crates/solix-compilation/src/phases/optimizer/bytecode_optimizer.rs) detects whether an internal `continue` targets `header_pc` when deciding how `rotate_bottom_tested_loops` relocates loop guards so `ForLoopI32` fusion stays sound. See [Control Flow Emitter](../../../compilation/pipeline/emitter/control_flow.md) and [Loop Optimization](../../../compilation/pipeline/optimizer/loop_optimization.md) for lowering specifics.

## Verified Examples and Anti-Patterns

The valid example below shows `continue;` inside a `switch` nested within a `for` loop, bypassing the remainder of the loop body and running the `for` update (`item_index++`) and inner `try/finally` cleanup deterministically on skipped iterations.

```solix
package examples.control_flow.continue_stmt;

import solix.io.Console;

public class Main {
    public static int32 main() {
        int32 processed_sum = 0;

        for (int32 item_index = 0; item_index < 6; item_index++) {
            try {
                switch (item_index) {
                    case 1:
                    case 3:
                        continue;
                    default:
                        processed_sum += item_index;
                        break;
                }
            } finally {
                Console::println("Iteration cleanup for " + item_index);
            }
        }

        Console::println("Processed sum: " + processed_sum);
        return 0;
    }
}
```

The anti-pattern below triggers `E0219` (`BreakOrContinueOutsideLoop`) because `continue;` appears inside a `switch` statement that has no enclosing loop, and also shows an invalid labeled `continue` attempt.

```solix
// Anti-Pattern: continue inside standalone switch without enclosing loop (E0219)
package examples.control_flow.continue_antipattern;

public class Main {
    public static int32 main() {
        int32 mode_code = 2;
        switch (mode_code) {
            case 2:
                continue;
            default:
                break;
        }
        return 0;
    }
}
```

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Catalogs all Solix branching, looping, and jump statements.
- [Break Statement](break.md) — Terminates the innermost loop or `switch` instead of continuing to the next iteration.
- [For Loop Statement](for.md) — Patches `continue` jumps to `update_pc` prior to condition re-evaluation.
- [While Loop Statement](while.md) — Patches `continue` jumps directly to `header_pc`.
- [Do-While Loop Statement](do_while.md) — Patches `continue` jumps to `cond_pc` at the bottom of the loop.
- [Finally Clause](finally.md) — Executes in LIFO order when `continue;` exits a `try` block nested inside the loop.
- [Control Flow Emitter](../../../compilation/pipeline/emitter/control_flow.md) — Details `is_switch` filtering on `loop_stack` and ARC reference cleanup.

### Used By / Referenced From
- [Control Flow Index](README.md) — Lists `continue` among non-local loop transfer statements.
- [Statements Index](../README.md) — Parent statement taxonomy in the language specification.
- [For Loop Statement](for.md) — References `continue` for update-clause execution semantics.
