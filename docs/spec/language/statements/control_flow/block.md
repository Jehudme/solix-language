# Block Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs), [`crates/solix-compilation/src/phases/emitter/register_allocator.rs`](../../../../../crates/solix-compilation/src/phases/emitter/register_allocator.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

A block statement (`{ ... }`) is a compound lexical scope enclosing an ordered sequence of zero or more executable statements. Represented by [`BlockStatement`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs) inside the `Statement::Block` AST variant, a block serves both as the mandatory body container for functions, methods, constructors, destructors, operator overloads, `try`/`catch`/`finally` handlers, and block-bodied lambdas, and as a composable lexical scoping unit inside `if`, `else`, loops, `switch` arms, or nested standalone `{ ... }` regions.

Solix binds lexical block boundaries directly to name visibility, register allocation, and Automatic Reference Counting (ARC) reclamation so object lifetimes remain deterministic without garbage-collection pauses. Whenever execution leaves a block—whether by normal fallthrough past the closing brace `}` or by a non-local jump (`break`, `continue`, `return`, or `throw`)—all heap-allocated reference variables declared inside that block are decremented via `OpCode::DecRef`, and their virtual registers are returned to the function frame's free pool for reuse in subsequent sibling scopes.

> [!NOTE]
> User-written blocks are always statements (`BlockStatement`) that do not yield values. During optimization, the [AST Inliner](../../../compilation/pipeline/optimizer/ast_inliner.md) synthesizes an internal `Expression::Block` node to inline expression-producing callees into temporary registers while preserving the exact same lexical ARC scope cleanup rules.

Mechanically, a block statement flows cleanly through every compiler phase. During parsing, `ParserState::parse_block` tracks nesting depth via `scope_depth`, collects child statements via `parse_statement_in_block`, and recovers from syntax faults at balanced braces or semicolons. During Pass 3 semantic binding ([Binder Type Checking](../../../compilation/pipeline/binder/type_checking.md)), `TypeCheckingVisitor::visit_block_statement` pushes a fresh lexical map onto `symbol_table` so local bindings cannot leak outward and duplicate names in the same scope trigger `E0202` (`DuplicateSymbol`). During bytecode generation, `Emitter::emit_block_statement` pairs `RegisterAllocator::enter_scope()` and `exit_scope()` with `emit_block_exit_arc_cleanup()` before handing off register frames to the VM ([ARC Memory Model](../../../runtime/memory/arc.md)).

## Syntax and Lexical Grammar

```ebnf
block ::= "{" { statement_in_block } "}" ;
```

In [`parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `ParserState::parse_block` consumes a leading `PunctuationOpenBrace` (`{`), emitting `E0139` (`ExpectedBlock`) immediately if the opening brace is missing in a context that mandates a block—such as a callable body, `try`, `catch`, or `finally` clause. Once `{` is matched, the parser increments `self.scope_depth` (marking `inside_function()` as `true` for downstream `return` validation) and repeatedly calls `parse_statement_in_block()` until it encounters `PunctuationCloseBrace` (`}`) or end-of-file. If EOF is reached before a matching `}`, the parser records `E0161` (`ExpectedCloseBrace`) and returns the partially recovered `BlockStatement` spanning from `{` to the EOF coordinate.

Inside a block, `parse_statement_in_block()` dispatches structured control-flow keywords, nested `{ ... }` blocks, `const` and typed [Local Variable Declarations](../declarations/variable.md), and side-effecting [Expression Statements](../expression_statement.md). Empty statements (`;`) are explicitly disallowed and emit `E0192` (`UnexpectedSemicolon`). When an individual inner statement raises a `ParsingError`, `parse_block` records the diagnostic and invokes `synchronize_in_block()`, which tracks an `inner_brace_depth` counter so it skips past any nested `{ ... }` sub-blocks and stops cleanly at a top-level `;` or the start of the next control-flow keyword (`if`, `while`, `do`, `for`, `switch`, `try`, `throw`, `return`, `break`, `continue`, `const`, `assert`, `exit`).

Notice that the curly braces enclosing a `switch (expr) { ... }` body belong to [`SwitchStatement`](switch.md) rather than `BlockStatement`, because `switch` permits only `case` and `default` clauses directly at that level (`E0122` rejects bare statements before a label). However, placing `{ ... }` inside an individual `case` or `default` clause parses as a nested `BlockStatement`, allowing each switch arm to isolate its own local variables cleanly.

## Contextual Rules, Modifiers, and Type Semantics

Block statements are permitted exclusively inside executable scopes: bodies of methods, free functions, constructors, destructors, operator overloads, and block-bodied lambdas, as well as nested inside another block, a `switch` clause, or the branch/loop arm of `if`, `else`, `for`, `while`, or `do..while`. Placing a `{ ... }` block at file top level is rejected by `parse_top_level_element` with `E0195` (`InvalidTopLevelToken`), and placing a bare block directly inside a `class` body fails with `E0128` (`StatementDirectlyInClass`). Conversely, Solix enforces a strict rule for unbraced control-flow arms via `parse_branch_statement()`: writing a solitary local variable or `const` declaration directly under `if`, `else`, `while`, `do..while`, or `for` without enclosing `{ ... }` triggers `E0120` (`SolitaryDeclarationInBranchOrLoop`), requiring a `BlockStatement` whenever a branch introduces local storage.

Block statements accept zero modifiers. Prefixing a block or any statement inside a block with visibility or storage keywords (`public`, `private`, `protected`, `internal`, `static`, `virtual`, `override`, `abstract`, `final`, `inline`, `weak`, `native`) causes the parser to emit `E0117` (`ModifierOnLocalVariable`), while prefixing with `extern` emits `E0155` (`ExternInsideFunction`). Similarly, attempting to declare nominal types (`class`, `interface`, `enum`), module headers (`package`, `import`), operator overloads, nested methods, or constructors inside a block records contextual placement errors (`ClassInLocalScope`, `InterfaceInLocalScope`, `EnumInLocalScope`, `MethodInsideMethod`, `ConstructorOutsideClass`) and recovers by substituting or wrapping an empty `BlockStatement`.

> [!IMPORTANT]
> Inner blocks may shadow variable names bound in outer blocks or enclosing parameter lists, because `visit_variable_declaration` only checks `symbol_table.scope_stack.last()` (the innermost active lexical scope) before emitting `E0202` (`DuplicateSymbol`). Once the inner block exits, the outer binding remains visible and intact.

In Pass 3 (`visit_block_statement`), `symbol_table.enter_scope()` isolates all local symbols declared inside the block, while `initialized_locals` flows sequentially through the block's statements. Any assignment to an outer-scope variable executed unconditionally inside a nested block persists in `initialized_locals` after `visit_block_statement` completes, enabling conditional initialization patterns across blocks. For non-void return checking (`E0212` `MissingReturn`), `block_definitely_returns` returns `true` whenever at least one statement in `block.statements` satisfies `statement_definitely_returns` (such as `return`, `throw`, `exit`, an exhaustive `if`/`else` or `switch` whose branches all return, or a nested `BlockStatement` that definitely returns).

## Ownership, Lowering, and Runtime Behavior

During bytecode emission ([Control Flow Emitter](../../../compilation/pipeline/emitter/control_flow.md)), `emit_block_statement` interacts closely with [`RegisterAllocator`](../../../compilation/pipeline/emitter/register_allocator.md) and [ARC Insertion](../../../compilation/pipeline/emitter/arc_insertion.md). Calling `self.allocator.enter_scope()` pushes a fresh `ScopeLevel` onto `allocator.scopes`. As each statement inside the block executes, local variable declarations allocate virtual registers recorded in that scope's `allocated` vector, mark reference-typed slots (`Class`, `Interface`, `Array`, `Tuple`, `FunctionPointer`, `string`, and `Named` types) in `function.reference_registers`, and append `LocalVariableDebugInfo` entries recording `start_pc` and register mappings for [DAP State](../../../toolchain/services/dap/state.md).

When execution reaches the end of the block normally, `emit_block_exit_arc_cleanup()` iterates over `allocator.current_scope_allocated()` and emits `Instruction::format_a(OpCode::DecRef, 0, reg, 0, 0)` for every register present in `function.reference_registers`. Immediately afterward, `allocator.exit_scope()` pops the `ScopeLevel` and inserts every freed local register index `>= param_count` back into `free_registers`, allowing subsequent sibling blocks to reuse the exact same frame register slots and minimizing peak frame size (`peak_count`).

> [!WARNING]
> Because `OpCode::DecRef` executes unconditionally on scope exit for every reference register declared in that block, `emit_variable_declaration_statement` initializes uninitialized reference locals (`Type foo;`) with `OpCode::LoadNull` rather than leaving garbage bits in the register slot. At runtime, `DecRef` on `Value::Null` is a safe no-op.

Non-local exits from inside nested blocks uphold the exact same ARC release guarantees without waiting for the closing brace. When a `break` or `continue` exits across one or more nested blocks toward an enclosing loop or `switch`, the emitter walks `allocator.scopes_allocated_from(loop_depth)` to emit `OpCode::DecRef` for every inner reference register after running any intervening `finally` blocks (`emit_active_finally_blocks_up_to`). When a `return` exits from inside a block, `emit_return_arc_cleanup` decrements every active reference register across `all_allocated_registers()` except the preserved return register. When an exception unwinds past a block boundary via `throw`, the VM stack unwinder drops frame references using the function's reference-register bitmap and exception handler tables ([Stack Unwinding](../../../runtime/memory/unwinding.md)).

## Verified Examples and Anti-Patterns

The valid example below illustrates how nested `BlockStatement` scopes isolate temporary bindings, permit inner-scope shadowing of outer variables without conflict, and release scoped `string` references deterministically before the outer scope completes.

```solix
package app.block_demo;

import solix.io.Console;

public class Main {
    public static int32 format_and_count(bool include_detail) {
        int32 total_length = 0;
        {
            string header_label = "summary";
            total_length += header_label.length;
        }

        if (include_detail) {
            // Shadows nothing in the outer scope because header_label already exited
            string header_label = "detailed-report";
            total_length += header_label.length;
        }

        {
            int32 total_length_shadow = total_length * 2;
            Console::println("double length=" + total_length_shadow.to_string());
        }
        return total_length;
    }

    public static int32 main() {
        int32 final_count = Main::format_and_count(true);
        Console::println("final_count=" + final_count.to_string());
        return 0;
    }
}
```

In contrast, the anti-pattern below highlights three compile-time errors tied directly to block scoping: redeclaring a variable in the same lexical block (`E0202`), placing an unbraced local declaration directly inside an `if` branch (`E0120`), and leaving a bare empty semicolon (`E0192`) or unclosed brace (`E0161`).

```solix
// Anti-Pattern: duplicate local in same block, solitary declaration, and empty semicolon
package app.block_invalid;

public class Main {
    public static int32 main() {
        int32 counter = 1;
        // int32 counter = 2;          // E0202: DuplicateSymbol in the same block scope
        // ;                           // E0192: UnexpectedSemicolon (empty statements forbidden)

        // if (counter > 0)
        //     int32 inner_flag = 1;   // E0120: SolitaryDeclarationInBranchOrLoop (wrap in { ... })

        return counter;
    }
}
// Missing closing brace on a block triggers E0161 (ExpectedCloseBrace) at EOF
```

---

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Lists all sixteen Solix control-flow statements and clauses in this category.
- [Local Variable Declaration](../declarations/variable.md) — Specifies block-scoped `[const] Type name [= expr];` binding rules and `E0202` duplicate checks.
- [Expression Statement](../expression_statement.md) — Specifies valid side-effecting statements inside blocks and `E0192` empty-semicolon rejection.
- [Register Allocator](../../../compilation/pipeline/emitter/register_allocator.md) — Documents `enter_scope()`, `exit_scope()`, `scopes_allocated_from()`, and register recycling.
- [ARC Insertion](../../../compilation/pipeline/emitter/arc_insertion.md) — Explains compiler `OpCode::DecRef` insertion on block exits and non-local jumps.
- [ARC Memory Model](../../../runtime/memory/arc.md) — Defines runtime reference-count decrements and zero-count object deallocation.
- [Parser Errors](../../../compilation/diagnostics/parser_errors.md) — Catalogs `E0117`, `E0120`, `E0128`, `E0139`, `E0155`, `E0161`, `E0192`, and `E0195`.
- [Binder Errors](../../../compilation/diagnostics/binder_errors.md) — Catalogs `E0202` (`DuplicateSymbol`) and `E0212` (`MissingReturn`).

### Used By / Referenced From
- [Control Flow Index](README.md) — Indexes `BlockStatement` as the foundational lexical scope container for all control-flow bodies.
- [Statements Index](../README.md) — Categorizes block-scoped statements as distinct from top-level and class-level declarations.
- [Expression Statement](../expression_statement.md) — Executes sequentially inside `BlockStatement` scopes.
- [If Branch Statement](if.md) — Uses `BlockStatement` bodies whenever a branch executes multiple statements or declares local variables.
- [Switch Statement](switch.md) — Allows nested `BlockStatement` scopes inside `case` and `default` arms to isolate local lifetimes.
