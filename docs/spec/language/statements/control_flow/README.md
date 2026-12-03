# Control Flow Statements Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Index of all 16 branching, looping, jump, exception-handling, assertion, and termination statements in Solix.

## Control Flow Constructs

| Construct | Behavior |
| :--- | :--- |
| [Block Statement](block.md) | Lexical scope `{ stmt* }` releasing local ARC reference registers on exit (normal fallthrough, `return`, `break`, `continue`, or `throw`). |
| [If Branch Statement](if.md) | Evaluates a strict `bool` condition and executes `then_block` when true; optionally chains `else` or `else if`. |
| [Else Branch Clause](else.md) | Optional fallback clause paired with `if`; executes strictly when the preceding `if` predicate evaluates `false`. |
| [Switch Statement](switch.md) | Multi-way constant branch over `case <const>:` labels and optional `default:` fallback (`E0322` when non-constant case values appear). |
| [For Loop Statement](for.md) | Counter/condition loop `(init; cond; update) body`; unit-stride integer loops enable fast `ForLoopI32` superinstruction optimization. |
| [While Loop Statement](while.md) | Pre-condition loop executing `body` repeatedly while `bool_expr` evaluates `true`. |
| [Do-While Loop Statement](do_while.md) | Post-condition loop executing `body` at least once before evaluating `bool_expr`. |
| [Break Statement](break.md) | Immediately terminates the nearest enclosing `for`, `while`, `do..while`, or `switch` statement after releasing inner block ARC references (`E0316` outside loop/switch). |
| [Continue Statement](continue.md) | Jumps directly to the next iteration condition/step of the nearest enclosing loop (`E0317` outside loop). |
| [Return Statement](return.md) | Exits the active method/constructor/operator, releasing local ARC references and passing the optional return value to caller. |
| [Throw Statement](throw.md) | Raises an exception object onto the VM exception unwinder, walking exception handler tables (`try`/`catch`/`finally`) and dropping active ARC locals. |
| [Try Statement](try.md) | Establishes a guarded region paired with one or more typed `catch` handlers and/or a deterministic `finally` cleanup block. |
| [Catch Clause](catch.md) | Intercepts thrown exceptions matching the parameter class type (or base `Exception`), binding the instance inside the catch scope. |
| [Finally Clause](finally.md) | Executes deterministically on normal `try` exit, `catch` completion, `return`, `break`, `continue`, or uncaught exception propagation. |
| [Assert Statement](assertion.md) | Evaluates a `bool` predicate at runtime (`assert(cond)` or `assert(cond, message)`); traps with `RuntimeErrorCode::AssertionFailed` (`R0007`) if `false`. |
| [Exit Statement](exit.md) | Halts VM execution immediately (`exit(code);`), terminating call frames and propagating the integer exit code to the host or OS. |

---

## References

### Uses / Redirects To
- [Block Statement](block.md) — Lexical scope `{ stmt* }` releasing local ARC reference registers on exit (normal fallthrough, `return`, `break`, `continue`, or `throw`).
- [If Branch Statement](if.md) — Evaluates a strict `bool` condition and executes `then_block` when true; optionally chains `else` or `else if`.
- [Else Branch Clause](else.md) — Optional fallback clause paired with `if`; executes strictly when the preceding `if` predicate evaluates `false`.
- [Switch Statement](switch.md) — Multi-way constant branch over `case <const>:` labels and optional `default:` fallback (`E0322` when non-constant case values appear).
- [For Loop Statement](for.md) — Counter/condition loop `(init; cond; update) body`; unit-stride integer loops enable fast `ForLoopI32` superinstruction optimization.
- [While Loop Statement](while.md) — Pre-condition loop executing `body` repeatedly while `bool_expr` evaluates `true`.
- [Do-While Loop Statement](do_while.md) — Post-condition loop executing `body` at least once before evaluating `bool_expr`.
- [Break Statement](break.md) — Immediately terminates the nearest enclosing `for`, `while`, `do..while`, or `switch` statement after releasing inner block ARC references (`E0316` outside loop/switch).
- [Continue Statement](continue.md) — Jumps directly to the next iteration condition/step of the nearest enclosing loop (`E0317` outside loop).
- [Return Statement](return.md) — Exits the active method/constructor/operator, releasing local ARC references and passing the optional return value to caller.
- [Throw Statement](throw.md) — Raises an exception object onto the VM exception unwinder, walking exception handler tables (`try`/`catch`/`finally`) and dropping active ARC locals.
- [Try Statement](try.md) — Establishes a guarded region paired with one or more typed `catch` handlers and/or a deterministic `finally` cleanup block.
- [Catch Clause](catch.md) — Intercepts thrown exceptions matching the parameter class type (or base `Exception`), binding the instance inside the catch scope.
- [Finally Clause](finally.md) — Executes deterministically on normal `try` exit, `catch` completion, `return`, `break`, `continue`, or uncaught exception propagation.
- [Assert Statement](assertion.md) — Evaluates a `bool` predicate at runtime (`assert(cond)` or `assert(cond, message)`); traps with `RuntimeErrorCode::AssertionFailed` (`R0007`) if `false`.
- [Exit Statement](exit.md) — Halts VM execution immediately (`exit(code);`), terminating call frames and propagating the integer exit code to the host or OS.
- [Control Flow Emitter](../../../compilation/pipeline/emitter/control_flow.md) — Bytecode branch & loop lowering.

### Used By / Referenced From
- [Statements Index](../README.md) — Parent statements group.
- [Control Flow Guide](../../../../guide/05_control_flow.md) — Tutorial showcase.
- [Error Handling Guide](../../../../guide/08_error_handling.md) — `try`/`catch`/`finally`/`throw` tutorial.
