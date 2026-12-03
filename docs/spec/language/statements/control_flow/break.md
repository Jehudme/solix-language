# Break Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs), [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `break` statement transfers control unconditionally to the statement immediately following the nearest enclosing loop (`while`, `do..while`, `for`) or `switch` statement. Solix supports unlabeled `break;` exclusively, keeping structured control flow local to the innermost iteration or selection boundary while guaranteeing deterministic cleanup of every intermediate scope exited along the jump path.

Before emitting the forward `OpCode::Jump` that leaves the loop or switch, the compiler unwinds both structured exception cleanup handlers and [Automatic Reference Counting (ARC)](../../../runtime/memory/arc.md) heap references. Specifically, [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs) invokes any active `finally` blocks nested inside the exited construct in last-in-first-out (LIFO) order, decrements all tracked reference registers allocated at or above the loop's `scope_depth`, and records the jump instruction address in `LoopContext::break_patches` for backpatching to `exit_pc`.

> [!IMPORTANT]
> Placing `break;` outside any enclosing loop or `switch` statement is rejected during Pass 3 type checking with diagnostic `E0219` (`BreakOrContinueOutsideLoop`), rather than waiting until bytecode emission.

## Syntax and Lexical Grammar

```ebnf
break_stmt ::= "break" ";" ;
```

In [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_break_statement` matches `TokenKind::KeywordBreak`, advances past the keyword, and calls `consume_semicolon()` to require an immediate `;` terminator, combining their source spans into `BreakStatement { span }`. No target label identifier or expression operand is accepted between `break` and `;`; supplying an unexpected token triggers a missing-semicolon or unexpected-token parse diagnostic (`E0147` or delimiter error). Refer to the [Lexical Specification](../../lexical.md) and [Parser Pipeline](../../../compilation/pipeline/parser.md) for keyword tokenization and semicolon recovery behavior.

## Contextual Rules, Modifiers, and Type Semantics

A `break` statement is valid only inside executable statement blocks nested within at least one `for`, `while`, `do..while`, or `switch` construct. Modifiers such as `public`, `private`, `static`, `const`, or `inline` cannot be applied to `break;`, and `break` carries no expression type or value.

During Pass 3 semantic analysis in [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), `visit_break_statement` checks `self.loop_depth == 0 && self.switch_depth == 0`; whenever both counters are zero, it records `E0219` (`BreakOrContinueOutsideLoop`). Because `try`, `catch`, and `finally` blocks do not reset `loop_depth` or `switch_depth`, a `break;` inside a `try` or `catch` nested within a loop or `switch` remains valid and targets that enclosing loop or `switch`. Conversely, `break;` inside a lambda expression declared inside a loop is rejected unless the lambda itself contains its own enclosing loop or `switch`, because lambda bodies reset function-level semantic state. Furthermore, `statement_definitely_returns` evaluates `Statement::Break(_)` as `false` because `break` exits only the enclosing loop or `switch` rather than returning from the enclosing function or throwing an exception.

> [!WARNING]
> Inside a `switch` nested within a `for` or `while` loop, `break;` exits only the innermost `switch` statement (`is_switch: true` on the top `LoopContext`), leaving the outer loop active. To skip to the next loop iteration from inside a `switch`, use a [Continue Statement](continue.md) instead.

## Ownership, Lowering, and Runtime Behavior

When `emit_statement` encounters `Statement::Break` in [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs), it performs a three-step lowering sequence before control leaves the enclosing block stack. First, it reads `target_finally_depth` from `loop_stack.last()` (the `finally_stack` depth recorded when the innermost loop or switch was entered) and calls `emit_active_finally_blocks_up_to(target_finally_depth)`. This emits inline bytecode for every `finally` block nested inside the loop or switch in LIFO order while preserving any outer `finally` blocks that surround the loop itself.

Second, it queries `self.allocator.scopes_allocated_from(active_loop.scope_depth)` and emits `OpCode::DecRef` for every register present in `self.function.reference_registers`, ensuring strings, class instances, arrays, tuples, and closures allocated inside intervening blocks are deterministically released—invoking class destructors if their reference count reaches zero—before leaving the scope. Third, it emits an unpatched `OpCode::Jump` instruction (`Format C`) and appends its program counter to `active_loop.break_patches`. When the enclosing loop or switch finishes emitting its body, it patches every entry in `break_patches` to `exit_pc`. At runtime in the [Bytecode Interpreter](../../../runtime/execution/interpreter.md) or [Cranelift JIT](../../../runtime/execution/jit/codegen.md), `break;` executes as zero or more `DecRef` operations, any inlined `finally` instructions, and a single direct jump. See [Control Flow Emitter](../../../compilation/pipeline/emitter/control_flow.md) and [ARC Insertion](../../../compilation/pipeline/emitter/arc_insertion.md) for allocator and reference-register details.

## Verified Examples and Anti-Patterns

The valid example below uses `break;` inside both a `switch` branch and an enclosing `while` loop, demonstrating that `break;` inside `switch` terminates only the `switch` while `break;` directly inside `while` terminates the loop after running a nested `finally` block.

```solix
package examples.control_flow.break_stmt;

import solix.io.Console;

public class Main {
    public static int32 main() {
        int32 step_value = 0;

        while (step_value < 10) {
            step_value++;
            switch (step_value) {
                case 1:
                    Console::println("First step");
                    break;
                default:
                    break;
            }

            try {
                if (step_value == 3) {
                    break;
                }
            } finally {
                Console::println("Cleaned step " + step_value);
            }
        }

        Console::println("Stopped at step " + step_value);
        return 0;
    }
}
```

The anti-pattern below triggers `E0219` (`BreakOrContinueOutsideLoop`) because `break;` appears directly in a method body without an enclosing loop or `switch`, and also demonstrates a syntax failure when a non-existent label identifier follows `break`.

```solix
// Anti-Pattern: break outside loop/switch (E0219) and unsupported label syntax
package examples.control_flow.break_antipattern;

public class Main {
    public static int32 main() {
        int32 status_flag = 1;
        if (status_flag == 1) {
            break;
        }

        while (status_flag > 0) {
            break outer_loop;
        }
        return 0;
    }
}
```

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Indexes all imperative control-flow statements in Solix.
- [Continue Statement](continue.md) — Advances to the next loop iteration rather than exiting the loop or switch.
- [Switch Statement](switch.md) — Uses `break;` to terminate individual `case` and `default` arms.
- [Finally Clause](finally.md) — Runs deterministically in LIFO order when `break;` exits a nested `try` block.
- [Control Flow Emitter](../../../compilation/pipeline/emitter/control_flow.md) — Explains `LoopContext::break_patches` backpatching and `scopes_allocated_from` drops.
- [ARC Memory Model](../../../runtime/memory/arc.md) — Specifies `DecRef` reference-count decrements and destructor invocation on scope exit.

### Used By / Referenced From
- [Control Flow Index](README.md) — Lists `break` among Solix's non-local jump statements.
- [Statements Index](../README.md) — Top-level statement specification hierarchy.
- [While Loop Statement](while.md) — Links to `break;` for early pre-condition loop termination.
- [For Loop Statement](for.md) — Links to `break;` for early counted-loop exit.
