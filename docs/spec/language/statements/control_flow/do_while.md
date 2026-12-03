# Do-While Loop Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs), [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `do..while` statement provides Solix's post-condition loop construct, executing its body statement once unconditionally before evaluating a parenthesized `bool` continuation predicate at the bottom of each iteration. Because the predicate runs after the body completes, `do..while` is suited to retry loops, interactive prompts, and stateful state-machine steps where at least one pass must occur before termination can be tested.

Unlike `while` and `for`, whose bodies may never execute, `do..while` guarantees first-iteration entry, which directly influences both definite-initialization analysis in the [Type Checker](../../../compilation/pipeline/binder/type_checking.md) and the bytecode emitted by [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs). Lowering emits the body first without an initial guard jump, targets all nested `continue;` exits to the bottom condition check rather than the top of the body, and uses a single backward `OpCode::JumpIfTrue` instruction to close the loop.

> [!NOTE]
> Because `do..while` terminates with `while (bool_expr);`, the trailing semicolon `;` is mandatory syntax, unlike `while (...) { ... }` or `for (...) { ... }` where a closing brace ends the statement.

## Syntax and Lexical Grammar

```ebnf
do_while_stmt ::= "do" statement "while" "(" bool_expr ")" ";" ;
```

In [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_do_while_statement` consumes `TokenKind::KeywordDo` and delegates the loop body to `parse_branch_statement`. Just like `if`, `while`, and `for`, `parse_branch_statement` enforces `E0120` (`SolitaryDeclarationInBranchOrLoop`) if an unbraced variable declaration or `const` binding appears directly as the body; authors must wrap local declarations in a [Block Statement](block.md).

Following the body, the parser requires `TokenKind::KeywordWhile`, returning `E0145` (`MalformedDoWhile`) if missing. If a semicolon immediately follows `while` without a condition, the parser consumes it, records `E0145`, and synthesizes a `false` boolean literal to preserve AST recovery. Otherwise, it checks for `(` (recording `E0144` `MalformedWhileCondition` if absent), rejects an empty `()` with `E0190` (`ExpectedConditionInWhile`), parses the condition expression, requires `)` (`E0104` `ExpectedClosingDelimiter`), and consumes the terminating `;`.

## Contextual Rules, Modifiers, and Type Semantics

The `do..while` construct is valid only inside executable block or statement positions within functions, methods, constructors, destructors, operators, and lambdas. Statement-level visibility or storage modifiers are invalid because `do..while` is an imperative control-flow statement rather than a declaration.

In [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), `visit_do_while_statement` snapshots `initialized_locals` into `before_loop`, increments `loop_depth`, visits `body` first, decrements `loop_depth`, and then checks the trailing `condition` expression. The condition must resolve strictly to `bool` ([Boolean Primitive](../../primitives/bool.md)), emitting `E0203` (`TypeMismatch`) for any non-boolean operand without implicit integer or reference truthiness coercion. Because `body` always executes on entry, local variable assignments performed unconditionally inside `body` remain visible in `initialized_locals` after the loop unless `statement_definitely_returns(&node.body)` is true, in which case `initialized_locals` is restored to `before_loop`.

> [!WARNING]
> Note the subtle interaction between `continue;` and variable scope inside `do..while`: variables declared inside the `do { ... }` block go out of scope before the `while (cond);` predicate executes, so the trailing condition expression can reference only variables declared outside the `do` block. Referencing a block-local variable inside `while (cond)` produces `E0201` (`UndefinedSymbol`).

## Ownership, Lowering, and Runtime Behavior

During bytecode generation in `emit_do_while_statement`, the emitter records `body_pc` at the start of the loop body and pushes a `LoopContext` onto `loop_stack` with the active `scope_depth` and `finally_depth`. It emits `body` directly—releasing block-scoped [ARC](../../../runtime/memory/arc.md) reference registers at the bottom of the block—and then records `cond_pc` immediately after the body. Every `continue` jump collected in `LoopContext::continue_patches` is backpatched to `cond_pc` rather than `body_pc`, ensuring `continue;` still releases inner scope references and evaluates the loop's termination predicate before deciding whether to start another iteration.

The emitter then lowers `condition` into a temporary register `r_cond`, emits `OpCode::JumpIfTrue` with the negative backward offset `body_pc - cond_inst_pc`, frees `r_cond`, and patches all `break` jumps to `exit_pc`. Because `do..while` is already bottom-tested in its emitted bytecode layout, it avoids the initial forward skip jump required by top-tested `while` loops and executes a single conditional backward branch per iteration in the [Bytecode Interpreter](../../../runtime/execution/interpreter.md) or [Cranelift JIT](../../../runtime/execution/jit/codegen.md). For more on jump patching and ARC cleanup on early exits, see [Control Flow Emitter](../../../compilation/pipeline/emitter/control_flow.md) and [ARC Insertion](../../../compilation/pipeline/emitter/arc_insertion.md).

## Verified Examples and Anti-Patterns

The valid example below uses `do..while` to execute at least one retry attempt, updating an outer-scoped status variable inside the block and continuing directly to the bottom condition check when a transient state occurs.

```solix
package examples.control_flow.do_while_loop;

import solix.io.Console;

public class Main {
    public static int32 main() {
        int32 attempt_count = 0;
        bool should_retry = true;

        do {
            attempt_count++;
            if (attempt_count == 2) {
                continue;
            }
            if (attempt_count >= 3) {
                should_retry = false;
            }
        } while (should_retry && attempt_count < 5);

        Console::println("Completed attempts: " + attempt_count);
        return 0;
    }
}
```

The anti-pattern below demonstrates two diagnostics specific to `do..while`: referencing a variable declared inside the `do` block inside the trailing `while` condition fails with `E0201` (`UndefinedSymbol`) because the block scope has already exited, and omitting the boolean type or using an integer predicate fails with `E0203` (`TypeMismatch`).

```solix
// Anti-Pattern: out-of-scope predicate symbol (E0201) and non-boolean condition (E0203)
package examples.control_flow.do_while_antipattern;

public class Main {
    public static int32 main() {
        do {
            int32 local_flag = 1;
        } while (local_flag == 1);

        int32 retry_budget = 2;
        do {
            retry_budget--;
        } while (retry_budget);

        return 0;
    }
}
```

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Catalogs all Solix loop, conditional, jump, and exception constructs.
- [While Loop Statement](while.md) — Specifies the pre-condition counterpart when zero iterations may be needed.
- [Break Statement](break.md) — Explains immediate loop termination and enclosing scope ARC drops.
- [Continue Statement](continue.md) — Details jumping to `cond_pc` at the bottom of a `do..while` loop.
- [Block Statement](block.md) — Defines the lexical scope boundary separating the `do` body from the `while` predicate.
- [Control Flow Emitter](../../../compilation/pipeline/emitter/control_flow.md) — Documents `LoopContext` patch lists and backward `JumpIfTrue` emission.

### Used By / Referenced From
- [Control Flow Index](README.md) — Lists `do..while` as Solix's post-condition loop construct.
- [Statements Index](../README.md) — Parent statement taxonomy in the language specification.
- [Control Flow Guide](../../../../guide/05_control_flow.md) — Demonstrates loop constructs in practical Solix code.
