# Finally Clause

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs), [`crates/solix-compilation/src/phases/emitter/exceptions.rs`](../../../../../crates/solix-compilation/src/phases/emitter/exceptions.rs), [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `finally` clause defines a deterministic cleanup block attached to a [Try Statement](try.md) that executes regardless of how control leaves the guarded `try` region or its associated [Catch Clauses](catch.md). Whether execution finishes `try` normally, recovers inside a `catch` block, jumps out early via `return`, `break`, or `continue`, or unwinds due to an uncaught or rethrown exception, the `finally` block runs once before control proceeds outward.

To uphold this guarantee without dynamic runtime finally-subroutine overhead, the compiler lowers `finally` using a dual inline-and-table strategy across [`crates/solix-compilation/src/phases/emitter/exceptions.rs`](../../../../../crates/solix-compilation/src/phases/emitter/exceptions.rs), [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs), and [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../../crates/solix-compilation/src/phases/emitter/emitter.rs). Normal exits and `catch` completions jump to a shared inline `finally` body, early control-flow exits inline active `finally` blocks from `finally_stack` in LIFO order before jumping or returning, and uncaught exceptions route through catch-all `ExceptionHandlerEntry` records into the `finally` body before conditionally rethrowing the pending exception.

> [!IMPORTANT]
> Only an explicit `exit(code);` ([Exit Statement](exit.md)) or fatal VM trap terminates execution immediately without running enclosing `finally` blocks; normal fallthrough, `return`, `break`, `continue`, and `throw` all execute active `finally` blocks deterministically.

## Syntax and Lexical Grammar

```ebnf
finally_clause ::= "finally" block ;
```

In [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `finally` is parsed exclusively at the tail of `parse_try_statement` after `try_block` and all `catch` clauses. When `TokenKind::KeywordFinally` is matched, the parser verifies that the next token is `{`, returning `E0177` (`ExpectedCatchOrFinallyBlock`) if an opening brace is missing, and parses the cleanup block via `parse_block()`. A `try { ... } finally { ... }` statement with zero `catch` clauses is valid Solix syntax, whereas `finally` without a preceding `try`, multiple `finally` clauses on the same `try`, or a `catch` following `finally` are rejected as syntax errors (`E0147` or `E0177`). Refer to [Parser Pipeline](../../../compilation/pipeline/parser.md) for block parsing rules.

## Contextual Rules, Modifiers, and Type Semantics

A `finally` clause has no parameter list, return value, or declaration modifiers and is permitted solely as the final clause of a `try` statement inside an executable function, method, constructor, destructor, operator, or lambda body. Statements inside `finally` may invoke cleanup methods, mutate outer-scoped variables, allocate objects, or even nest further `try` statements, `return`, `break`, `continue`, or `throw`.

During Pass 3 semantic analysis in [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), `visit_try_statement` resets `initialized_locals = before_try` immediately before visiting `finally_block` rather than carrying over assignments made inside `try_block` or `catch_clauses`. Because an exception can occur before any statement inside `try` completes, a variable initialized only inside `try` is not guaranteed to be initialized upon entering `finally`, so reading it there triggers `E0272` (`UninitializedVariableUsed`). After visiting `finally_block`, the binder merges `after_try_catch` into `initialized_locals` (`self.initialized_locals.extend(after_try_catch)`), combining variables guaranteed initialized by both `try`/`catch` and `finally`. Furthermore, `statement_definitely_returns` treats an entire `try` statement as definitely terminating whenever `finally_block` definitely returns, throws, or exits.

> [!WARNING]
> Because `return` snapshots local return values before `finally` runs, mutating a local return variable inside `finally` does not alter the already-captured return value; however, issuing a new `return`, `throw`, `break`, or `continue` inside `finally` overrides the original exit path and suppresses any pending exception on that path.

## Ownership, Lowering, and Runtime Behavior

In [`crates/solix-compilation/src/phases/emitter/exceptions.rs`](../../../../../crates/solix-compilation/src/phases/emitter/exceptions.rs), `emit_try_statement` allocates a dedicated temporary `pending_register` initialized with `OpCode::LoadNull` and tracked in `self.function.reference_registers` whenever `finally_block` is present. It pushes `finally_block` onto `self.finally_stack` while emitting `try_block` and again while emitting each `catch` clause. If code inside `try` or `catch` executes `return`, [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs) evaluates the return expression first—copying and emitting `OpCode::IncRef` into a fresh temporary when returning a local variable if `finally_stack` is non-empty so `finally` mutations or releases cannot corrupt or free the returned object—and then calls `emit_active_finally_blocks_up_to(0)` in [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../../crates/solix-compilation/src/phases/emitter/emitter.rs). Similarly, `break` and `continue` call `emit_active_finally_blocks_up_to(target_finally_depth)` to inline only the `finally` blocks enclosed within the exited loop or `switch`. Inside `emit_active_finally_blocks_up_to`, blocks are popped from `finally_stack` one at a time during recursive emission so nested `return`/`break`/`continue` statements inside an inner `finally` still unwind outer `finally` blocks without infinite recursion.

To handle uncaught exceptions thrown from `try` or propagated out of a `catch` block, `emit_try_statement` sets `finally_pc` on all `try` handlers and emits catch-all (`catch_type_symbol: None`, `catch_reg: pending_register`) `ExceptionHandlerEntry` records covering both `[try_start_pc, try_end_pc)` and each non-empty `[handler_pc, catch_end_pc)` targeting `finally_pc`. Normal completion jumps and `catch` completion jumps converge at `finally_pc`, execute `emit_block_statement(finally_block)`, and then test `pending_register` with `OpCode::JumpIfFalse` to skip rethrowing when `pending_register` is null, or execute `OpCode::Throw` on `pending_register` to resume stack unwinding toward enclosing handlers. See [Exception Tables Emitter](../../../compilation/pipeline/emitter/exception_tables.md) and [Runtime Unwinding](../../../runtime/memory/unwinding.md) for runtime unwinding behavior.

## Verified Examples and Anti-Patterns

The valid example below demonstrates `try..finally` executing cleanup across normal return paths as well as exception unwinding, while showing that returning a local variable preserves its snapshot value even when `finally` mutates the local afterward.

```solix
package examples.control_flow.finally_clause;

import solix.core.Exception;
import solix.io.Console;

public class Main {
    public static int32 compute_with_cleanup(bool should_fail) {
        int32 computed = 42;
        try {
            if (should_fail) {
                throw new Exception("aborted during work");
            }
            return computed;
        } finally {
            computed = 0;
            Console::println("Cleanup ran; local mutated to " + computed);
        }
    }

    public static int32 main() {
        int32 ok_value = Main::compute_with_cleanup(false);
        Console::println("Returned value: " + ok_value);

        try {
            Main::compute_with_cleanup(true);
        } catch (Exception caught_error) {
            Console::println("Caller caught: " + caught_error.message);
        }
        return 0;
    }
}
```

The anti-pattern below shows two compile-time diagnostics: placing a `finally` clause without braces triggers `E0177` (`ExpectedCatchOrFinallyBlock`), and reading a variable inside `finally` that was only initialized inside the `try` block triggers `E0272` (`UninitializedVariableUsed`).

```solix
// Anti-Pattern: reading try-initialized variable in finally (E0272) and unbraced finally (E0177)
package examples.control_flow.finally_antipattern;

import solix.io.Console;

public class Main {
    public static int32 main() {
        int32 maybe_ready;
        try {
            maybe_ready = 10;
        } finally {
            Console::println("Read: " + maybe_ready);
        }

        try {
            Console::println("Work");
        } finally
            Console::println("Missing braces");

        return 0;
    }
}
```

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Catalogs all Solix branching, looping, jump, and exception statements.
- [Try Statement](try.md) — Defines the guarded `try` container that owns the optional `finally` block.
- [Catch Clause](catch.md) — Precedes `finally` and routes thrown or rethrown exceptions through `finally_pc`.
- [Return Statement](return.md) — Snapshots return values and invokes `emit_active_finally_blocks_up_to(0)` before returning.
- [Break Statement](break.md) — Unwinds inner `finally` blocks in LIFO order when breaking out of a loop or `switch`.
- [Continue Statement](continue.md) — Unwinds inner `finally` blocks in LIFO order before jumping to the next iteration.
- [Runtime Unwinding](../../../runtime/memory/unwinding.md) — Details catch-all `finally_pc` dispatch and pending-exception rethrowing.

### Used By / Referenced From
- [Control Flow Index](README.md) — Indexes `finally` as Solix's deterministic cleanup clause.
- [Statements Index](../README.md) — Top-level statement specification hierarchy.
- [Try Statement](try.md) — Delegates cleanup execution semantics across all exit paths to `finally`.
