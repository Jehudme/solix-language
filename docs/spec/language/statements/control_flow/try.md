# Try Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs), [`crates/solix-compilation/src/phases/emitter/exceptions.rs`](../../../../../crates/solix-compilation/src/phases/emitter/exceptions.rs), [`crates/solix-runtime/src/exceptions/unwinder.rs`](../../../../../crates/solix-runtime/src/exceptions/unwinder.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `try` statement establishes a guarded execution region paired with zero or more typed [Catch Clauses](catch.md) and an optional deterministic [Finally Clause](finally.md). By separating exception interception from normal control flow, Solix allows methods and functions to recover from runtime failures signaled via [Throw Statements](throw.md), release external resources deterministically, and preserve [Automatic Reference Counting (ARC)](../../../runtime/memory/arc.md) memory safety across non-local stack unwinding.

Solix compiles `try` blocks using zero-cost table-driven exception handling rather than runtime frame-registration instructions on normal execution paths. In [`crates/solix-compilation/src/phases/emitter/exceptions.rs`](../../../../../crates/solix-compilation/src/phases/emitter/exceptions.rs), a `try..catch` statement emits zero setup instructions at entry when no `finally` block is present, recording instruction intervals `[try_start_pc, try_end_pc)` in `CompiledFunction::exception_handlers` alongside `try_ref_regs` for deterministic ARC cleanup. When an exception is thrown, the VM unwinder in [`crates/solix-runtime/src/vm/fast.rs`](../../../../../crates/solix-runtime/src/vm/fast.rs) locates the narrowest enclosing range, releases live references in the guarded scope, and transfers execution to the matching handler.

> [!NOTE]
> A `try` statement without any `catch` or `finally` clause is invalid (`E0140`), and every `try`, `catch`, and `finally` body must be a braced [Block Statement](block.md) rather than a solitary unbraced statement.

## Syntax and Lexical Grammar

```ebnf
try_stmt ::= "try" block { catch_clause } [ finally_clause ] ;
```

In [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_try_statement` consumes `TokenKind::KeywordTry` and immediately invokes `parse_block()` to parse the protected `try_block`, returning `E0139` (`ExpectedBlock`) if an opening brace `{` does not follow `try`. It then loops while `TokenKind::KeywordCatch` is present, parsing ordered `CatchClause` nodes, and checks once for an optional trailing `TokenKind::KeywordFinally` followed by a braced `BlockStatement` (`E0177` `ExpectedCatchOrFinallyBlock` if `{` is absent).

If both `catch_clauses` is empty and `finally_block` is `None`, the parser records `E0140` (`TryMissingCatchOrFinally`) while still producing a `TryStatement` node for downstream error recovery. Ordering is strict: all `catch` clauses must precede the single optional `finally` block, and placing a second `finally` block or another `catch` after `finally` falls outside the `try` grammar and triggers unexpected-token errors (`E0147`). See the [Parser Pipeline](../../../compilation/pipeline/parser.md) and [Parser Errors](../../../compilation/diagnostics/parser_errors.md) for full diagnostic definitions.

## Contextual Rules, Modifiers, and Type Semantics

A `try` statement is valid inside any executable statement block within a method, constructor, destructor, free function, operator, or lambda body; declaration modifiers cannot annotate `try`. Inside `try_block`, local variables, loops, `switch` blocks, nested `try` statements, `return`, `break`, `continue`, and `throw` statements are all valid and integrate with enclosing loop and `finally` depths.

During Pass 3 semantic analysis in [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), `visit_try_statement` snapshots `initialized_locals` into `before_try` before analyzing `try_block`, and computes `try_terminates = block_definitely_returns(&node.try_block)`. Each `catch` clause is validated to ensure its parameter type is a class extending `solix.core.Exception` (`E0203` or `E0315`), is not duplicated (`E0202`), and does not follow a broader superclass `catch` (`E0203`). Definite initialization after `try..catch` equals the intersection of `initialized_locals` across `try` and every non-terminating `catch` block, and if a `finally` block is present, the binder resets `initialized_locals = before_try` before checking `finally_block` before merging `after_try_catch` back in. Definite-return analysis (`statement_definitely_returns`) treats a `try` statement as definitely returning if `finally_block` definitely returns, or if `try_block` definitely returns and either no `catch` clauses exist or every `catch` clause also definitely returns.

> [!IMPORTANT]
> When a `try` block throws before completing, assignments made inside `try` are not guaranteed to have executed when `finally` begins, which is why the binder resets `initialized_locals` to `before_try` prior to visiting `finally_block` and rejects uninitialized reads there with `E0272`.

## Ownership, Lowering, and Runtime Behavior

In `emit_try_statement` inside [`crates/solix-compilation/src/phases/emitter/exceptions.rs`](../../../../../crates/solix-compilation/src/phases/emitter/exceptions.rs), `try` entry is zero-cost whenever `finally_block` is absent; when `finally_block` is present, the emitter allocates one pending-exception register initialized via `OpCode::LoadNull` and tracks it in `reference_registers`. The emitter pushes `finally_block` onto `self.finally_stack` while lowering `try_block`, records `[try_start_pc, try_end_pc)` and the newly allocated `try_ref_regs` inside that block, pops `finally_stack`, and emits a forward `OpCode::Jump` skipping the `catch` handlers on normal completion. Crucially, `self.allocator.exclude_from_free(&try_ref_regs)` keeps `try`-body reference registers reserved across `catch` compilation so a caught handler cannot overwrite registers still listed in `try_ref_regs` before unwinding releases them.

For each `catch` clause, the emitter registers an `ExceptionHandlerEntry` with `catch_type_symbol`, `catch_reg`, `handler_pc`, `finally_pc`, and `try_ref_regs`, and when `finally_block` exists it also emits catch-all (`catch_type_symbol: None`) unwinding entries over `[try_start_pc, try_end_pc)` and each `[handler_pc, catch_end_pc)` targeting `finally_pc` before inlining the `finally` body and conditional rethrow (`JumpIfFalse` + `OpCode::Throw`). At runtime, [`crates/solix-runtime/src/vm/jit/compiler.rs`](../../../../../crates/solix-runtime/src/vm/jit/compiler.rs) marks functions with non-empty `exception_handlers` as ineligible for Cranelift JIT (`JitCompileState::Unsupported`), executing them in the [Bytecode Interpreter](../../../runtime/execution/interpreter.md) where `execute_throw` resolves the narrowest matching `[try_start_pc, try_end_pc)` span, prefers typed `catch` entries over catch-all `finally` entries on equal spans, releases `try_ref_regs`, and enters the handler. See [Exception Tables Emitter](../../../compilation/pipeline/emitter/exception_tables.md) and [Runtime Unwinding](../../../runtime/memory/unwinding.md) for table layouts and unwinding mechanics.

## Verified Examples and Anti-Patterns

The valid example below illustrates a nested `try..catch..finally` structure handling a specific `IllegalArgumentException` before falling back to a base `Exception` handler and executing deterministic `finally` cleanup.

```solix
package examples.control_flow.try_stmt;

import solix.core.Exception;
import solix.core.IllegalArgumentException;
import solix.io.Console;

public class Main {
    public static int32 parse_positive(int32 raw_input) {
        if (raw_input <= 0) {
            throw new IllegalArgumentException("raw_input", "value must be positive");
        }
        return raw_input * 2;
    }

    public static int32 main() {
        int32 final_result = 0;

        try {
            final_result = Main::parse_positive(-4);
        } catch (IllegalArgumentException arg_error) {
            Console::println("Argument rejected: " + arg_error.message);
            final_result = -1;
        } catch (Exception base_error) {
            Console::println("Unexpected failure: " + base_error.message);
            final_result = -2;
        } finally {
            Console::println("Finished guarded computation.");
        }

        Console::println("Final result: " + final_result);
        return 0;
    }
}
```

The anti-pattern below triggers `E0140` (`TryMissingCatchOrFinally`) because `try` lacks both `catch` and `finally`, and `E0139` (`ExpectedBlock`) because an unbraced statement cannot serve as the `try` body.

```solix
// Anti-Pattern: bare try without catch/finally (E0140) and unbraced try body (E0139)
package examples.control_flow.try_antipattern;

import solix.core.Exception;
import solix.io.Console;

public class Main {
    public static int32 main() {
        try {
            Console::println("Unprotected block");
        }

        try
            Console::println("Missing braces");
        catch (Exception caught_error) {
            Console::println(caught_error.message);
        }

        return 0;
    }
}
```

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Catalogs all branching, looping, jump, and exception-handling statements.
- [Catch Clause](catch.md) — Specifies typed exception parameter matching, `const` binding, and ordering rules.
- [Finally Clause](finally.md) — Details guaranteed cleanup across normal exit, `return`, `break`, `continue`, and unwinding.
- [Throw Statement](throw.md) — Explains exception raising, type constraints, and runtime unwinding initiation.
- [Block Statement](block.md) — Defines the mandatory braced scope grammar required by `try`, `catch`, and `finally`.
- [Solixlib Exceptions](../../../solixlib/core/exceptions.md) — Documents `solix.core.Exception` and the standard exception hierarchy.
- [Exception Tables Emitter](../../../compilation/pipeline/emitter/exception_tables.md) — Explains `ExceptionHandlerEntry` emission and `try_ref_regs` reservation.
- [Runtime Unwinding](../../../runtime/memory/unwinding.md) — Covers `execute_throw`, span resolution, and ARC frame cleanup.

### Used By / Referenced From
- [Control Flow Index](README.md) — Lists `try` as the root structured exception-handling statement.
- [Statements Index](../README.md) — Parent statement taxonomy in the language specification.
- [Error Handling Guide](../../../../guide/08_error_handling.md) — Demonstrates idiomatic `try`/`catch`/`finally` usage.
