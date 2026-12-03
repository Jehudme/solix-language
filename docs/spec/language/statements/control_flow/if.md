# If Branch Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `if` statement performs conditional two-way or single-arm branching by evaluating a strict boolean predicate and executing its `then` arm only when that predicate evaluates to `true`, optionally chaining an `else` or `else if` fallback arm when it evaluates to `false`. Represented in the AST by [`IfStatement`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs) inside `Statement::If`, it provides Solix's primary runtime decision construct across functions, methods, constructors, destructors, operator overloads, and block-bodied lambdas.

Solix enforces a strict `bool` condition type rather than C-style implicit truthiness over integers, pointers, or null references. During Pass 3 semantic analysis in [`pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), `TypeCheckingVisitor::visit_if_statement` rejects any non-`bool` condition expression with diagnostic `E0203` (`TypeMismatch`), preventing accidental assignment-in-condition or non-boolean sentinel errors. In addition, the parser explicitly prohibits unbraced variable declarations as solitary branch bodies (`E0120`), ensuring that any local storage introduced inside a branch has an explicit lexical [Block Statement](block.md) scope for ARC cleanup.

> [!NOTE]
> The optional fallback arm (`else_branch`) is modeled and parsed as part of `IfStatement`. Refer to [Else Branch Clause](else.md) for dangling-else binding rules, `else if` chaining semantics, and fallback definite-initialization guarantees.

At the lowering and runtime layers, `IfStatement` compiles into a clean forward conditional jump (`OpCode::JumpIfFalse`) paired with an optional unconditional exit `OpCode::Jump` in [`emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs). Subsequent optimization passes in the [Bytecode Optimizer](../../../compilation/pipeline/optimizer/bytecode_optimizer.md) can fuse integer or floating-point comparisons directly with conditional branches into single compare-and-branch superinstructions (`JumpIfLtI32`–`JumpIfNeqI32`, `JumpIfI32Imm`, `JumpIfLtF64`, `JumpIfLtI64`) executed directly in the register VM dispatch loop ([Runtime VM ISA](../../../runtime/execution/isa.md)).

## Syntax and Lexical Grammar

```ebnf
if_stmt          ::= "if" "(" expression ")" branch_statement [ "else" branch_statement ] ;
branch_statement ::= block | statement_without_solitary_declaration ;
```

In [`parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `ParserState::parse_if_statement` consumes `KeywordIf` and immediately requires `PunctuationOpenParen` (`(`), emitting `E0160` (`ExpectedOpenParen`) if missing. Before invoking `parse_expression()`, it checks whether the next token is `PunctuationCloseParen` (`)`), immediately rejecting empty headers like `if ()` with `E0189` (`ExpectedConditionInIf`). After parsing the arbitrary condition expression, the parser requires the closing `)` (`E0104` `ExpectedClosingDelimiter`), parses `then_branch` via `parse_branch_statement()`, and greedily checks for `KeywordElse`.

Using `parse_branch_statement()` rather than raw `parse_statement()` enforces Solix's structural hygiene rule on single-statement branches: if the branch begins with `KeywordConst` or passes `is_declaration_start()` (indicating a typed local variable declaration without `{ ... }`), the parser records `E0120` (`SolitaryDeclarationInBranchOrLoop`) before continuing recovery. Single non-declaration statements—such as `return`, `break`, `continue`, `throw`, nested `if`, loops, or expression statements like `counter++;`—remain valid without braces, while multi-statement branches or branches declaring local variables must use `{ ... }`. If a developer misspells `if` immediately before `(...) { ... }`, `parse_statement_in_block` only applies Levenshtein typo detection (`E0158`) to identifiers of length 3 or more; for `if` specifically, misspelled 3-to-8-character identifiers within edit distance `2` (such as `iff` or `ifi`) emit `E0158` (`UnknownControlFlowKeyword`).

## Contextual Rules, Modifiers, and Type Semantics

`IfStatement` is valid solely inside executable statement contexts—callable bodies, nested blocks, loops, exception handlers, and `switch` clauses—and rejects file top-level (`E0195`), class body (`E0128`), and modifier-prefixed (`E0117`, `E0155`) placement. The statement itself accepts no modifiers.

Type checking in `visit_if_statement` evaluates `node.condition` via `evaluate_expression_type` (left-to-right operand evaluation for all subexpressions inside the condition, including short-circuit `&&` and `||` operators) and checks `cond_type != Type::Primitive(PrimitiveKind::Bool)`. Because no implicit numeric-to-`bool`, `char`-to-`bool`, or reference-nullability conversion exists in Solix ([Bool Primitive](../../primitives/bool.md)), expressions such as `if (item_count)` or `if (user_record)` emit `E0203` (`TypeMismatch`, expected `bool`). Callers must write explicit comparisons (`item_count != 0`, `user_record != null`, or `flag_value == true`).

> [!IMPORTANT]
> Pass 3 tracks flow-sensitive definite local initialization (`initialized_locals`) across `if` branches. Assignments performed exclusively inside a single-arm `if (cond) { local_var = 1; }` without an `else` branch do **not** leave `local_var` definitely initialized after the `if`, so reading `local_var` afterward still triggers `E0272` (`UninitializedVariable`).

When `else_branch` is present, `visit_if_statement` snapshots `before_if`, visits `then_branch` to obtain `after_then` and `then_terminates = statement_definitely_returns(&node.then_branch)`, restores `before_if` before visiting `else_branch`, and computes the post-`if` state as follows: if neither arm definitely terminates (`return`, `throw`, or `exit`), `initialized_locals` becomes the intersection `after_then ∩ after_else`; if only `else_branch` definitely terminates, `after_then` survives; if only `then_branch` definitely terminates, `after_else` survives. Correspondingly, `statement_definitely_returns` reports `true` for an `IfStatement` if and only if `else_branch` is present and both `then_branch` and `else_branch` satisfy `statement_definitely_returns`—a requirement checked by `E0212` (`MissingReturn`) in non-void methods.

## Ownership, Lowering, and Runtime Behavior

During bytecode generation in [`emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs), `emit_if_statement` emits the condition expression into a temporary register `r_cond` (which is owned or scalar boolean) and emits `Instruction::format_c(OpCode::JumpIfFalse, 0, r_cond, 0)`, recording its instruction index `jump_false_pc` and immediately freeing `r_cond` via `allocator.free_temp(r_cond)`. If the condition expression itself creates temporary ARC references (for instance, `if (compute_text() == "ok")`), those temporary reference allocations and `DecRef` cleanups execute inside expression emission before `JumpIfFalse` evaluates the resulting `bool` register.

Next, `emit_statement` compiles `then_branch`. If `then_branch` is a [Block Statement](block.md), it enters and exits its own `RegisterAllocator` scope and emits `OpCode::DecRef` for any branch-local reference variables before branch exit. When `else_branch` is `None`, the emitter calculates `false_offset = exit_pc - jump_false_pc as i32` and backpatches `jump_false_pc` to jump directly past `then_branch`. When `else_branch` is `Some(...)`, it emits an unconditional `OpCode::Jump` (`jump_exit_pc`) at the end of `then_branch`, backpatches `jump_false_pc` to `else_start_pc`, emits `else_branch`, and backpatches `jump_exit_pc` to `exit_pc`.

At optimization levels enabling bytecode optimization, peephole passes inspect `JumpIfFalse` and `JumpIfTrue` pairs preceded by comparison instructions (`LtI32`, `LteI32`, `GtI32`, `GteI32`, `EqI32`, `NeqI32`, `LtI64`, `LtF64`, etc.), fusing them into single-instruction conditional jumps such as `OpCode::JumpIfLtI32` or `OpCode::JumpIfI32Imm`, and eliminating unreachable trailing jumps when a branch terminates with `Return`, `ReturnValue`, `Throw`, or `Exit`. At runtime in [`vm/fast.rs`](../../../../../crates/solix-runtime/src/vm/fast.rs), `OpCode::JumpIfFalse` calls `read_truthy_fast` on `reg_base[cond_reg]` and updates `pc = ((pc as i32 - 1) + offset) as usize` when false, incurring no call-frame allocation and zero ARC overhead for the branch itself.

## Verified Examples and Anti-Patterns

The valid example below demonstrates strict boolean predicates, explicit null checks, definite local initialization across terminating and merging `if`/`else` arms, and braced branch scopes for local `string` references.

```solix
package app.if_demo;

import solix.io.Console;

public class Main {
    public static int32 classify_score(int32 raw_score, string label_text) {
        if (label_text == null) {
            return -1;
        }

        int32 bonus_points;
        if (raw_score >= 90 && label_text.length > 0) {
            string badge_name = "gold";
            Console::println("award=" + badge_name);
            bonus_points = 10;
        } else if (raw_score >= 50) {
            bonus_points = 5;
        } else {
            bonus_points = 0;
        }

        return raw_score + bonus_points;
    }

    public static int32 main() {
        int32 final_score = Main::classify_score(95, "verified");
        Console::println("final_score=" + final_score.to_string());
        return 0;
    }
}
```

The anti-pattern below shows three common errors rejected during compilation: passing a non-`bool` integer directly as an `if` condition (`E0203`), writing an empty `if ()` header (`E0189`), and declaring a local variable directly inside an unbraced branch body (`E0120`).

```solix
// Anti-Pattern: non-boolean condition, empty condition, and unbraced declaration
package app.if_invalid;

public class Main {
    public static int32 main() {
        int32 attempt_count = 3;

        // if (attempt_count) {              // E0203: TypeMismatch (expected 'bool', found 'int32')
        //     attempt_count--;
        // }

        // if () {                           // E0189: ExpectedConditionInIf
        //     attempt_count = 0;
        // }

        // if (attempt_count > 0)
        //     int32 local_copy = 1;         // E0120: SolitaryDeclarationInBranchOrLoop

        return attempt_count;
    }
}
```

---

## References

### Uses / Redirects To
- [Else Branch Clause](else.md) — Specifies the optional `else` and `else if` fallback branch attached to `IfStatement`.
- [Block Statement](block.md) — Specifies braced branch bodies required for multiple statements or local variable declarations (`E0120`).
- [Bool Primitive](../../primitives/bool.md) — Defines the strict `bool` type required by `if` predicates (`E0203`).
- [Control Flow Emitter](../../../compilation/pipeline/emitter/control_flow.md) — Details `JumpIfFalse` and `Jump` instruction emission and offset backpatching.
- [Bytecode Optimizer](../../../compilation/pipeline/optimizer/bytecode_optimizer.md) — Documents compare-and-branch superinstruction fusion (`JumpIfLtI32`–`JumpIfNeqI32`, `JumpIfI32Imm`).
- [Parser Errors](../../../compilation/diagnostics/parser_errors.md) — Catalogs `E0104`, `E0120`, `E0158`, `E0160`, and `E0189`.
- [Binder Errors](../../../compilation/diagnostics/binder_errors.md) — Catalogs `E0203` (`TypeMismatch`), `E0212` (`MissingReturn`), and `E0272` (`UninitializedVariable`).

### Used By / Referenced From
- [Control Flow Index](README.md) — Indexes `IfStatement` among Solix's conditional branching statements.
- [Else Branch Clause](else.md) — Attaches strictly as the optional fallback arm of an `IfStatement`.
- [Control Flow Guide](../../../../guide/05_control_flow.md) — Introduces `if` / `else if` / `else` syntax in user-facing tutorials.
