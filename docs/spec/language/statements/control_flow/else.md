# Else Branch Clause

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `else` clause defines the optional fallback execution arm of an [`IfStatement`](if.md), running strictly when the preceding `if` condition evaluates to `false`. Rather than occupying an independent AST statement variant, Solix models `else` as the `else_branch: Option<Box<Statement>>` field on `IfStatement` in [`control_flow.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs), permitting either a braced [Block Statement](block.md), a nested `if` statement (`else if (...)`), or a single non-declaration statement.

Modeling `else` directly on `IfStatement` keeps Solix's grammar compact without introducing an extra `elif` or `elsif` keyword: chained `else if` ladders parse naturally as nested `IfStatement` nodes inside `else_branch`. At the same time, binding `else` eagerly during `parse_if_statement` resolves classic dangling-else ambiguity deterministically by pairing every `else` with the innermost preceding `if` statement that does not yet have an `else` arm.

> [!NOTE]
> Because `else` is a clause attached to `IfStatement` rather than a standalone statement, an `else` keyword encountered outside the immediate tail of an `if` branch is never a valid statement start and fails parsing cleanly.

In Pass 3 semantic checking and bytecode emission, the presence of an `else` clause plays a decisive role in definite initialization (`initialized_locals`), return-path completeness (`E0212`), and jump layout. In [`pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), `visit_if_statement` resets `initialized_locals` to the pre-`if` snapshot before checking `else_branch` so assignments from `then_branch` never bleed into the fallback arm, and merges surviving initializations afterward. During lowering in [`emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs), adding an `else_branch` causes `emit_if_statement` to emit an unconditional `OpCode::Jump` at the end of `then_branch` and route the condition's `OpCode::JumpIfFalse` straight to the `else` body's starting program counter.

## Syntax and Lexical Grammar

```ebnf
else_clause      ::= "else" branch_statement ;
branch_statement ::= block | if_stmt | statement_without_solitary_declaration ;
```

During recursive-descent parsing in [`parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `ParserState::parse_if_statement` parses `then_branch` via `parse_branch_statement()` and immediately checks `self.cursor.match_token(TokenKind::KeywordElse).is_some()`. If `else` is present, it recursively calls `self.parse_branch_statement()` to construct `else_branch` and extends the parent `IfStatement`'s `span` to the end of `else_branch`. Because the innermost `parse_if_statement` call checks for `KeywordElse` first before returning to any outer `if`, nested conditionals such as `if (outer_cond) if (inner_cond) handle_inner(); else handle_fallback();` always attach `else handle_fallback()` to `if (inner_cond)`. Authors intending the outer pairing must wrap the inner `if` inside `{ ... }`.

When chaining `else if (...)`, `parse_branch_statement()` delegates to `parse_statement()`, which dispatches `TokenKind::KeywordIf` to `parse_if_statement()`, building a nested `Statement::If` inside `else_branch` with no brace penalty and no `E0120` error. By contrast, placing a local variable or `const` declaration directly after `else` without `{ ... }`—such as `else int32 fallback_value = 0;`—triggers `E0120` (`SolitaryDeclarationInBranchOrLoop`) inside `parse_branch_statement()`. Likewise, placing a stray `else` that does not immediately follow an `if` branch fails `parse_statement_in_block()`, because `KeywordElse` is not a recognized statement-starting keyword or primary expression token.

## Contextual Rules, Modifiers, and Type Semantics

An `else` clause is valid strictly immediately after the `then_branch` of an `IfStatement` inside an executable block or nested control-flow arm, and accepts no modifiers (`E0117`, `E0155` reject modifiers placed inside blocks). When `else if (cond)` is used, the chained `IfStatement` enforces the exact same strict `bool` condition constraint (`E0203` `TypeMismatch`) on every rung of the ladder, evaluating conditions sequentially from top to bottom until the first `true` predicate or final `else` fallback executes.

Definite-assignment and return-completeness analyses in `pass3_type_checking.rs` treat `else` symmetrically with `then_branch`. Before visiting `else_branch`, `visit_if_statement` restores `self.initialized_locals = before_if`, guaranteeing that any local variable assigned only inside `then_branch` remains uninitialized (`E0272`) if read inside `else_branch` or inside a subsequent `else if` condition. After visiting `else_branch`, Pass 3 inspects `then_terminates` and `else_terminates` (`statement_definitely_returns`): if neither branch definitely terminates (`return`, `throw`, or `exit`), `initialized_locals` retains only variables initialized on both paths (`after_then ∩ after_else`). If `else_branch` definitely terminates (for example, via `return 0;` or `throw new Error("...");`) while `then_branch` falls through, `initialized_locals` becomes `after_then`, letting code after the `if`/`else` safely use variables initialized only in `then_branch`—and vice versa if `then_branch` terminates.

> [!IMPORTANT]
> For non-void methods, constructors, or operator overloads, `statement_definitely_returns` returns `true` for an `IfStatement` **only** when `else_branch` is present and every branch—including the terminal `else`—definitely returns, throws, or exits. Omitting the final `else` in a non-void method triggers `E0212` (`MissingReturn`) unless a subsequent statement after the `if` unconditionally returns.

## Ownership, Lowering, and Runtime Behavior

In [`emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs), `emit_if_statement` lowers an `IfStatement` containing `else_branch` into two non-overlapping instruction regions separated by jump backpatching. After emitting `then_branch`, the emitter appends `Instruction::format_c(OpCode::Jump, 0, 0, 0)` (`jump_exit_pc`) so control skips `else_branch` once `then_branch` completes normally. It then records `else_start_pc` and patches the condition's `OpCode::JumpIfFalse` instruction to jump directly to `else_start_pc`. Next, it emits `else_branch` and patches `jump_exit_pc` to `exit_pc` past the end of `else_branch`.

Notice how `else if` ladders compile without creating spurious lexical scopes on intermediate `IfStatement` nodes: only when an arm uses a braced [Block Statement](block.md) does `RegisterAllocator::enter_scope()` / `exit_scope()` open a scope and emit `OpCode::DecRef` for local reference bindings on arm exit. Each branch arm owns its own temporary expression lifetimes independently, and if `then_branch` ends with `Return`, `ReturnValue`, `Throw`, or `Exit`, bytecode optimization passes in the [Bytecode Optimizer](../../../compilation/pipeline/optimizer/bytecode_optimizer.md) can prune the redundant trailing `OpCode::Jump` emitted at `jump_exit_pc` because execution never falls past the terminating instruction.

## Verified Examples and Anti-Patterns

The valid example below illustrates an `if` / `else if` / `else` chain in a non-void method where every branch either initializes a shared local `string` variable or terminates early, satisfying both definite initialization (`E0272`) and `block_definitely_returns` (`E0212`).

```solix
package app.else_demo;

import solix.io.Console;

public class Main {
    public static string describe_tier(int32 latency_ms) {
        string status_label;
        if (latency_ms < 0) {
            return "invalid";
        } else if (latency_ms <= 50) {
            status_label = "fast";
        } else if (latency_ms <= 200) {
            status_label = "normal";
        } else {
            status_label = "slow";
        }

        return "tier=" + status_label;
    }

    public static int32 main() {
        Console::println(Main::describe_tier(35));
        Console::println(Main::describe_tier(250));
        return 0;
    }
}
```

The anti-pattern below shows mistakes associated with `else`: placing an unbraced local variable declaration after `else` (`E0120`), assuming a variable assigned only in `then_branch` is initialized inside `else` (`E0272`), and omitting the terminal `else` in a non-void function (`E0212`).

```solix
// Anti-Pattern: solitary declaration in else, uninitialized read, and missing terminal else
package app.else_invalid;

public class Main {
    public static int32 compute_code(bool is_ready) {
        int32 computed_value;
        if (is_ready) {
            computed_value = 200;
            return computed_value;
        } else if (!is_ready) {
            // return computed_value;   // E0272: computed_value is not initialized in this arm
            return 503;
        }
        // Omitting the final `else` branch causes E0212 (MissingReturn) on `compute_code`

        // if (is_ready) {
        //     return 1;
        // } else
        //     int32 fallback = 0;      // E0120: SolitaryDeclarationInBranchOrLoop
    }

    public static int32 main() {
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [If Branch Statement](if.md) — Specifies the parent `IfStatement` node, strict `bool` condition validation, and primary conditional jump emission.
- [Block Statement](block.md) — Specifies braced branch bodies required whenever an `else` arm declares local variables or contains multiple statements.
- [Return Statement](return.md) — Interacts with `else` via `statement_definitely_returns` to satisfy `E0212` across all execution paths.
- [Control Flow Emitter](../../../compilation/pipeline/emitter/control_flow.md) — Documents `Jump` bypass and `JumpIfFalse` backpatching for `else_branch`.
- [Parser Errors](../../../compilation/diagnostics/parser_errors.md) — Catalogs `E0120` (`SolitaryDeclarationInBranchOrLoop`) and related syntax diagnostics.
- [Binder Errors](../../../compilation/diagnostics/binder_errors.md) — Catalogs `E0203` (`TypeMismatch`), `E0212` (`MissingReturn`), and `E0272` (`UninitializedVariable`).

### Used By / Referenced From
- [Control Flow Index](README.md) — Indexes `else` as the companion conditional fallback clause paired with `if`.
- [If Branch Statement](if.md) — Delegates `else` and `else if` fallback rules and dangling-else resolution to this page.
- [Control Flow Guide](../../../../guide/05_control_flow.md) — Demonstrates `if` / `else if` / `else` chains in user-facing examples.
