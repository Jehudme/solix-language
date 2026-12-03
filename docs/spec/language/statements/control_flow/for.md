# For Loop Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs), [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs), [`crates/solix-compilation/src/phases/optimizer/bytecode_optimizer.rs`](../../../../../crates/solix-compilation/src/phases/optimizer/bytecode_optimizer.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `for` statement is Solix's three-clause structured iteration construct, combining an optional initializer statement, an optional boolean continuation condition, and an optional per-iteration update expression around a repeated loop body. By lexically scoping any variable declared in the initializer strictly to the loop header and body, `for` prevents loop counters and transient iterators from leaking into enclosing blocks while providing a predictable evaluation schedule for [Automatic Reference Counting (ARC)](../../../runtime/memory/arc.md) cleanup.

Across the compilation pipeline, the parser encodes the construct into `ForStatement`, the type binder enforces `bool` semantics on any present condition and tracks loop-header scope, and the emitter separates `continue` targets from the top header so every `continue;` executes the `update` clause before re-testing the condition. In the optimization pass, canonical integer counter loops (`int32` increments paired with `<` or `<=` bounds) are rotated and fused into the specialized `OpCode::ForLoopI32` superinstruction, which executes with widened `i64` bounds checks in both the bytecode VM and [Cranelift JIT](../../../runtime/execution/jit/codegen.md).

> [!TIP]
> Writing counted loops with an `int32` index incremented by `1` or a constant/local step against a `<` or `<=` bound allows the [Bytecode Optimizer](../../../compilation/pipeline/optimizer/bytecode_optimizer.md) to emit a single `ForLoopI32` backedge and unlock tight array-fill vectorization.

## Syntax and Lexical Grammar

```ebnf
for_stmt ::= "for" "(" [ init_stmt ] ";" [ bool_expr ] ";" [ update_expr ] ")" statement ;
```

In [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_for_statement` consumes `TokenKind::KeywordFor` and requires an opening parenthesis `(`, returning `E0143` (`MalformedForLoop`) if absent. Each of the three header clauses is optional. For the initializer, if the next token is `;`, the parser consumes it as an empty initializer; otherwise it calls `parse_statement()`, which parses either a [Local Variable Declaration](../declarations/variable.md) or an [Expression Statement](../expression_statement.md) together with its terminating `;` (recording `E0143` and synchronizing to `;` if malformed).

For the condition clause, an immediate `;` yields `None`, whereas any present expression is parsed and must be followed by `;` (`E0143` on missing semicolon). The update clause is parsed as a bare expression whenever the next token is not `)`, followed by a mandatory closing `)` (`E0104` `ExpectedClosingDelimiter`). Finally, `parse_branch_statement` parses the body statement, rejecting unbraced local variable declarations with `E0120` (`SolitaryDeclarationInBranchOrLoop`). An infinite loop written as `for (;;)` leaves all three header fields `None` and loops until interrupted by `break`, `return`, `throw`, or `exit`.

## Contextual Rules, Modifiers, and Type Semantics

A `for` statement is valid only inside executable statement contexts such as methods, functions, constructors, destructors, operators, and lambdas; declaration modifiers cannot precede `for`, although a variable declaration inside `init_stmt` may use the `const` local modifier when declaring an immutable loop-header binding (any attempt to reassign it in `update` or `body` triggers `E0210` `CannotAssignToConst`).

During Pass 3 semantic analysis in [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), `visit_for_statement` calls `symbol_table.enter_scope()` before visiting `initializer`, confining header-declared variables to the `for` statement so referencing them after the loop fails with `E0201` (`UndefinedSymbol`). After visiting `initializer`, the binder snapshots `initialized_locals` into `before_loop`. When `condition` is present, its type must be strictly `bool` ([Boolean Primitive](../../primitives/bool.md)), emitting `E0203` (`TypeMismatch`) otherwise; when omitted, the loop condition defaults to unconditionally true. The binder increments `loop_depth` across `body`, decrements it, type-checks `update` if present, restores `initialized_locals = before_loop` (since a `for` loop with a condition may execute zero iterations), and exits the header scope.

> [!IMPORTANT]
> Because `initializer` executes once before the condition is tested, `update` is evaluated only after each completed iteration (including iterations exited via `continue;`), and `condition` is re-evaluated after `update`. All subexpressions evaluate strictly left-to-right.

## Ownership, Lowering, and Runtime Behavior

In `emit_for_statement` inside [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs), the emitter opens a register allocator scope via `self.allocator.enter_scope()` before emitting `initializer`, keeping header-allocated registers separate from surrounding block registers. It then records `header_pc`, pushes a `LoopContext` onto `loop_stack`, and—when `condition` is present—emits the predicate and a forward `OpCode::JumpIfFalse` (`exit_jump_pc`) before freeing the condition temporary. Next, it emits `body`, records `update_pc`, pops `LoopContext`, and patches every collected `continue` jump to `update_pc` so `continue;` always runs `update` prior to jumping back to `header_pc`. After emitting `update` via `emit_discarded_expression` and the backward `OpCode::Jump` to `header_pc`, it backpatches `exit_jump_pc` and all `break` jumps to `exit_pc` and closes the header scope.

In [`crates/solix-compilation/src/phases/optimizer/bytecode_optimizer.rs`](../../../../../crates/solix-compilation/src/phases/optimizer/bytecode_optimizer.rs), `rotate_bottom_tested_loops` preserves the top entry guard when no internal `continue` jumps to `header_pc` and moves the inverted guard to the backedge, enabling Pattern 2c peephole fusion of `AddI32Imm(+1)` or `AddI32(step)` with `JumpIfLtI32` or `JumpIfLteI32` into `OpCode::ForLoopI32` (`0xDA`). In [`crates/solix-runtime/src/verifier.rs`](../../../../../crates/solix-runtime/src/verifier.rs) and [`crates/solix-runtime/src/vm/fast.rs`](../../../../../crates/solix-runtime/src/vm/fast.rs), `ForLoopI32` encodes inclusive (`<=`) bounds in flag bit `0x40`, register-based step stride in bit `0x80` (with step register index `0..31` in bits `0x1F`), and batch array-fill acceleration in bit `0x20`, computing `i64::from(cur_idx) + i64::from(step)` against `i64::from(bound)` so inclusive loops ending at `i32::MAX` never wrap infinitely. Consult [Loop Optimization](../../../compilation/pipeline/optimizer/loop_optimization.md), [Control Flow Emitter](../../../compilation/pipeline/emitter/control_flow.md), and [Runtime VM ISA](../../../runtime/execution/isa.md) for instruction encodings.

## Verified Examples and Anti-Patterns

The valid example below demonstrates a counted `for` loop eligible for `ForLoopI32` fusion alongside a `continue` skipping a specific index and an explicit loop-header scope.

```solix
package examples.control_flow.for_loop;

import solix.io.Console;

public class Main {
    public static int32 main() {
        int32 accumulated = 0;

        for (int32 index = 0; index < 10; index++) {
            if (index == 4) {
                continue;
            }
            accumulated += index;
        }

        Console::println("Accumulated sum: " + accumulated);
        return 0;
    }
}
```

The anti-pattern below shows two compile-time diagnostics: attempting to reference a `for`-header counter variable outside the loop triggers `E0201` (`UndefinedSymbol`) because the binder confines the initializer to its own scope, and supplying a non-boolean condition expression triggers `E0203` (`TypeMismatch`).

```solix
// Anti-Pattern: leaked loop variable (E0201) and non-boolean condition (E0203)
package examples.control_flow.for_antipattern;

import solix.io.Console;

public class Main {
    public static int32 main() {
        for (int32 index = 0; index < 5; index++) {
            Console::println("Step: " + index);
        }
        int32 leaked_copy = index;

        for (int32 limit = 3; limit; limit--) {
            Console::println("Limit: " + limit);
        }
        return leaked_copy;
    }
}
```

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Indexes all imperative control-flow statements in Solix.
- [While Loop Statement](while.md) — Specifies the pre-condition loop without header initializer or update clauses.
- [Break Statement](break.md) — Documents immediate loop termination and header/body ARC register releases.
- [Continue Statement](continue.md) — Explains jumping to `update_pc` so the `for` update expression executes before re-testing.
- [Local Variable Declaration](../declarations/variable.md) — Defines local bindings permitted in the `for` initializer clause.
- [Control Flow Emitter](../../../compilation/pipeline/emitter/control_flow.md) — Details `LoopContext` scopes and jump backpatching.
- [Loop Optimization](../../../compilation/pipeline/optimizer/loop_optimization.md) — Explains bottom-tested loop rotation and `ForLoopI32` superinstruction fusion.

### Used By / Referenced From
- [Control Flow Index](README.md) — Indexes `for` among Solix's iteration constructs.
- [Statements Index](../README.md) — Parent statements reference hierarchy.
- [Control Flow Guide](../../../../guide/05_control_flow.md) — Walks through idiomatic counted `for` loops.
