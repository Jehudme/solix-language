# While Loop Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs), [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `while` statement defines Solix's pre-condition iteration construct, repeatedly evaluating a parenthesized predicate before each execution of a loop body statement. Because the condition is checked prior to entering the body, zero iterations occur whenever the predicate initially evaluates to `false`, making `while` the primary construct for sentinel-driven loops, queue draining, and input polling where entry cannot be assumed unconditionally.

Solix enforces strict boolean typing on the predicate (`bool` only, without implicit integer or null truthiness) and prohibits bare variable declarations as an unbraced loop body so lexical lifetimes and [Automatic Reference Counting (ARC)](../../../runtime/memory/arc.md) drops remain unambiguous. During compilation, the parser produces a `WhileStatement` node, the type binder verifies boolean typing and isolates definite-initialization state across the potentially skipped body, and the bytecode emitter lowers the header, conditional exit guard, and backward jump while patching nested `break` and `continue` branches.

> [!NOTE]
> When an unbraced body contains only a single imperative action, `while` accepts any non-declaration statement; however, multi-statement bodies and local variable bindings require a [Block Statement](block.md) so ARC cleanup scopes align cleanly with each iteration boundary.

## Syntax and Lexical Grammar

```ebnf
while_stmt ::= "while" "(" bool_expr ")" statement ;
```

In [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_while_statement` consumes the reserved `while` keyword (`TokenKind::KeywordWhile`) and immediately expects an opening parenthesis `(`, recording `E0144` (`MalformedWhileCondition`) if omitted while continuing to parse the condition expression for diagnostic recovery. An empty condition pair `while ()` is rejected immediately with `E0190` (`ExpectedConditionInWhile`), and a missing closing parenthesis `)` raises `E0104` (`ExpectedClosingDelimiter`).

After closing the condition header, the parser delegates the body to `parse_branch_statement`, which explicitly rejects an unbraced local declaration starting with a type annotation or `const` modifier by emitting `E0120` (`SolitaryDeclarationInBranchOrLoop`). Wrapping declarations inside `{ ... }` avoids single-statement lifetime ambiguity and establishes a formal lexical block scope whose allocations are released at the end of every iteration. For full lexical tokenization rules covering keywords and delimiters, consult the [Lexical Specification](../../lexical.md) and the [Parser Pipeline](../../../compilation/pipeline/parser.md).

## Contextual Rules, Modifiers, and Type Semantics

A `while` statement is valid strictly inside executable statement contexts such as method bodies, constructors, destructors, free functions, lambdas, `switch` branches, and `try`/`catch`/`finally` blocks; placing imperative statements directly inside a class, interface, enum, or top-level module scope is rejected during parsing. Declaration modifiers (`public`, `private`, `static`, `const`, `virtual`, `override`, `abstract`, `final`, `inline`, `extern`, `weak`, `native`) do not apply to `while` statements because control-flow constructs have no linkage or storage class.

During Pass 3 semantic analysis in [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), `visit_while_statement` evaluates the condition expression left-to-right and requires its resolved type to be strictly `bool` ([Boolean Primitive](../../primitives/bool.md)). Solix performs no implicit widening or truthiness conversion from integers, floating-point values, strings, or object references; passing any non-`bool` expression emits `E0203` (`TypeMismatch`, expected `bool`). Before visiting the loop body, the binder increments `loop_depth` so nested [Break Statements](break.md) and [Continue Statements](continue.md) resolve to this loop without triggering `E0219`, and snapshots `initialized_locals`. Because the loop body might execute zero times, `initialized_locals` is restored to the pre-loop snapshot after visiting the body, ensuring variables assigned only inside a `while` loop are not treated as definitely initialized afterward.

> [!IMPORTANT]
> Even a `while (true)` loop resets `initialized_locals` to the pre-loop state and does not satisfy definite-return analysis on its own, because the binder's `statement_definitely_returns` check treats `while` as conservatively non-terminating unless an explicit `return` or `throw` follows the loop.

## Ownership, Lowering, and Runtime Behavior

In `emit_while_statement` inside [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs), the emitter records the instruction index `header_pc` before evaluating the condition and pushes a `LoopContext` onto `loop_stack` capturing the current `allocator.scope_depth()` and `finally_stack.len()`. The condition expression is emitted into a temporary register `r_cond`, followed by `OpCode::JumpIfFalse` targeting the loop exit and immediate freeing of `r_cond`. Any heap references created transiently inside the condition or discarded expression statements inside the body are released via `OpCode::DecRef` before the next branch, and if the loop body is a [Block Statement](block.md), `emit_block_statement` releases all block-scoped reference registers at the bottom of every iteration.

After emitting the loop body, the emitter pops `LoopContext`, patches every accumulated `continue` jump to `header_pc` so `continue;` re-evaluates the loop predicate, emits an unconditional backward `OpCode::Jump` to `header_pc`, and backpatches both the header's `JumpIfFalse` and all `break` jumps to `exit_pc`. Any `break` or `continue` targeting this loop from inside a nested `try` block emits active `finally` blocks up to the loop's saved `finally_depth` and drops intermediate reference registers before jumping. During optimization in [`crates/solix-compilation/src/phases/optimizer/bytecode_optimizer.rs`](../../../../../crates/solix-compilation/src/phases/optimizer/bytecode_optimizer.rs), `rotate_bottom_tested_loops` converts eligible single-entry `while` loops into bottom-tested form or fuses unit-stride integer counters into `OpCode::ForLoopI32` when no exception handlers or external entry jumps interfere. At runtime, the [Bytecode Interpreter](../../../runtime/execution/interpreter.md) or [Cranelift JIT](../../../runtime/execution/jit/codegen.md) executes the loop registers directly within the active call frame; see [Control Flow Emitter](../../../compilation/pipeline/emitter/control_flow.md) and [Loop Optimization](../../../compilation/pipeline/optimizer/loop_optimization.md) for pass details.

## Verified Examples and Anti-Patterns

The valid example below demonstrates a pre-condition `while` loop draining a counter toward zero while skipping odd steps with `continue` and exiting early on a sentinel threshold with `break`. Every identifier conforms to `GL-0011` naming rules and evaluates an explicit relational `bool` predicate.

```solix
package examples.control_flow.while_loop;

import solix.io.Console;

public class Main {
    public static int32 main() {
        int32 remaining = 6;
        int32 total_even = 0;

        while (remaining > 0) {
            remaining--;
            if ((remaining % 2) != 0) {
                continue;
            }
            if (total_even >= 6) {
                break;
            }
            total_even += remaining;
        }

        Console::println("Even total: " + total_even);
        return 0;
    }
}
```

The anti-pattern below illustrates two compile-time rejections enforced by the parser and binder: using an integer expression (`counter`) instead of an explicit `bool` comparison triggers `E0203` (`TypeMismatch`), and placing an unbraced local variable declaration as the sole body of a `while` loop triggers `E0120` (`SolitaryDeclarationInBranchOrLoop`).

```solix
// Anti-Pattern: non-boolean predicate (E0203) and solitary declaration body (E0120)
package examples.control_flow.while_antipattern;

public class Main {
    public static int32 main() {
        int32 counter = 3;
        while (counter) {
            counter--;
        }

        while (counter > 0)
            int32 shadowed_step = counter;

        return 0;
    }
}
```

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Lists sibling branching, looping, jump, and exception-handling statements in Solix.
- [Do-While Loop Statement](do_while.md) — Specifies the post-condition loop variant whose body always runs at least once.
- [For Loop Statement](for.md) — Specifies the three-clause counter loop and `ForLoopI32` optimization eligibility.
- [Break Statement](break.md) — Documents immediate loop exit semantics, `finally` unwinding, and ARC cleanup.
- [Continue Statement](continue.md) — Documents jumping to the `while` condition header on the next iteration.
- [Boolean Primitive](../../primitives/bool.md) — Defines the strict `bool` type required by `while` predicates.
- [Control Flow Emitter](../../../compilation/pipeline/emitter/control_flow.md) — Explains bytecode backpatching and `LoopContext` management during lowering.
- [Loop Optimization](../../../compilation/pipeline/optimizer/loop_optimization.md) — Covers bottom-tested loop rotation and superinstruction fusion.

### Used By / Referenced From
- [Control Flow Index](README.md) — Categorizes `while` among imperative iteration statements.
- [Statements Index](../README.md) — Indexes all statement categories within the language specification.
- [Control Flow Guide](../../../../guide/05_control_flow.md) — Introduces `while` loops in a tutorial walkthrough.
