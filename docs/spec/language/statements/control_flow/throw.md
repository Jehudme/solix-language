# Throw Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs), [`crates/solix-compilation/src/phases/emitter/exceptions.rs`](../../../../../crates/solix-compilation/src/phases/emitter/exceptions.rs), [`crates/solix-runtime/src/exceptions/unwinder.rs`](../../../../../crates/solix-runtime/src/exceptions/unwinder.rs), [`crates/solix-runtime/src/vm/fast.rs`](../../../../../crates/solix-runtime/src/vm/fast.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `throw` statement raises an exception object into the Solix virtual machine's table-driven exception unwinder, immediately aborting sequential execution in the current block and unwinding active scopes and call frames until a matching [Catch Clause](catch.md) intercepts the exception or the process terminates with an unhandled exception trap (`R0014`). Solix requires every `throw` statement to specify an explicit expression evaluating to a non-null instance of `solix.core.Exception` or one of its subclasses.

During compilation, the parser builds `ThrowStatement`, the Pass 3 type checker enforces non-null `Exception` inheritance rules (`E0298`, `E0203`, `E0316`) and marks `throw` as unconditionally terminating (`E0271` for trailing dead code), and [`crates/solix-compilation/src/phases/emitter/exceptions.rs`](../../../../../crates/solix-compilation/src/phases/emitter/exceptions.rs) lowers the statement to `OpCode::Throw`. At runtime, `execute_throw` in [`crates/solix-runtime/src/vm/fast.rs`](../../../../../crates/solix-runtime/src/vm/fast.rs) transfers ownership of the in-flight exception object so unwinding [ARC](../../../runtime/memory/arc.md) frame drops cannot free it prematurely, executes every enclosing [Finally Clause](finally.md) in order, and invokes class destructors on popped frame locals.

> [!NOTE]
> Solix does not support bare `throw;` rethrow syntax; inside a `catch (Exception caught_error)` block, rethrowing is written explicitly as `throw caught_error;`.

## Syntax and Lexical Grammar

```ebnf
throw_stmt ::= "throw" expression ";" ;
```

In [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_throw_statement` consumes `TokenKind::KeywordThrow`, parses a required `expression` via `parse_expression()`, and consumes a mandatory `;` via `consume_semicolon()`, combining both spans into `ThrowStatement { span, expression }`. Because `expression` is non-optional, writing `throw;` immediately fails expression parsing (`E0103` `ExpectedExpression`). Consult [Instantiation Expressions](../../expressions/instantiation.md) and the [Parser Pipeline](../../../compilation/pipeline/parser.md) for constructor invocation grammar (`throw new Exception("...");`) and semicolon diagnostics.

## Contextual Rules, Modifiers, and Type Semantics

A `throw` statement is valid only inside executable statement contexts such as methods, constructors, destructors, free functions, operators, and lambdas; it accepts no declaration modifiers and produces no expression type because control never continues past `throw`.

In [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), `visit_throw_statement` enforces four static type rules on `node.expression`. First, throwing a `null` literal or an expression statically typed as `Type::Null` emits `E0298` (`CannotThrowNull`). Second, throwing an uninstantiated class identifier such as `throw Exception;` emits `E0203` (`TypeMismatch`: uninstantiated class identifier). Third, throwing any primitive value (`int32`, `bool`, `float64`, `char`, etc.) emits `E0203` (`TypeMismatch`: throw target must be an `Exception` reference type). Fourth, for a `Type::Class`, the binder verifies inheritance from `Exception` or `solix.core.Exception` (falling back to `*Exception`, `*Error`, `*Err`, or `*Fault` suffix checks in standalone mode without stdlib symbols); throwing any unrelated class triggers `E0316` (`ThrowTypeNotException`). Because `statement_definitely_returns` treats `Statement::Throw(_)` as `true`, placing unreachable statements after `throw` inside the same block emits `E0271` (`DeadCodeAfterReturnOrThrow`).

> [!WARNING]
> Although the binder blocks static `null` expressions (`E0298`), throwing an `Exception`-typed variable whose runtime value is `null` passes static checking and triggers a runtime `NullReferenceException` allocation (or `NullReferenceAccess` trap `R0005` if `NullReferenceException` is absent in standalone binaries) inside `execute_throw`.

## Ownership, Lowering, and Runtime Behavior

In `emit_throw_statement` inside [`crates/solix-compilation/src/phases/emitter/exceptions.rs`](../../../../../crates/solix-compilation/src/phases/emitter/exceptions.rs), the compiler emits the target expression into a temporary register `r_val`, emits `Instruction::format_a(OpCode::Throw, 0, r_val, 0, 0)`, and frees `r_val`. The AOT bytecode verifier in [`crates/solix-runtime/src/verifier.rs`](../../../../../crates/solix-runtime/src/verifier.rs) validates that `r_val` lies within the function's allocated `num_registers` window before execution begins.

When the VM executes `OpCode::Throw`, `execute_throw` in [`crates/solix-runtime/src/vm/fast.rs`](../../../../../crates/solix-runtime/src/vm/fast.rs) synchronizes `caller_frame.pc` and safeguards the thrown object's ARC reference count: if `exc_reg` is an owned local (`func.reference_registers`) or temporary (`exc_reg >= func.param_count`), the VM clears that register slot to `Value::Null` to move ownership into flight; if `exc_reg` is a borrowed parameter, it calls `inc_ref` so popping the throwing frame will not drop the object. It then loops up the call stack, searching `func.exception_handlers` for intervals `[try_start_pc, try_end_pc)` enclosing `cur_pc`—selecting the narrowest span and preferring typed `catch` handlers over catch-all `finally` entries on equal spans. When a handler matches, the VM releases `try_ref_regs` (preserving `exc_val`), writes `exc_val` into `handler.catch_reg`, and jumps to `handler.handler_pc`. When no handler matches in a frame, the VM releases every register in `func.reference_registers` (invoking destructors as counts reach zero) and pops the `CallFrame`; if unwinding exhausts all frames down to `target_depth`, any retained flight reference is released and the VM returns `RuntimeError::UserException` (`R0014`). See [Runtime Unwinding](../../../runtime/memory/unwinding.md) and [Runtime Traps](../../../runtime/errors/runtime_traps.md) for trap codes.

## Verified Examples and Anti-Patterns

The valid example below constructs and throws a `solix.core.IllegalArgumentException`, catches it in an intermediate handler that logs and rethrows `arg_error`, and intercepts it cleanly in `main`.

```solix
package examples.control_flow.throw_stmt;

import solix.core.Exception;
import solix.core.IllegalArgumentException;
import solix.io.Console;

public class Main {
    public static void validate_port(int32 port_number) {
        if (port_number <= 0 || port_number > 65535) {
            throw new IllegalArgumentException("port_number", "port out of range");
        }
    }

    public static void open_endpoint(int32 port_number) {
        try {
            Main::validate_port(port_number);
        } catch (IllegalArgumentException arg_error) {
            Console::println("Audit log before rethrow: " + arg_error.message);
            throw arg_error;
        }
    }

    public static int32 main() {
        try {
            Main::open_endpoint(70000);
        } catch (Exception fatal_error) {
            Console::println("Caught rethrown exception: " + fatal_error.message);
        }
        return 0;
    }
}
```

The anti-pattern below illustrates four compile-time rejections around `throw`: throwing `null` (`E0298` `CannotThrowNull`), throwing a primitive integer (`E0203` `TypeMismatch`), throwing a non-exception class (`E0316` `ThrowTypeNotException`), and placing unreachable code immediately after `throw` (`E0271` `DeadCodeAfterReturnOrThrow`).

```solix
// Anti-Pattern: throw null (E0298), primitive (E0203), non-Exception class (E0316), and dead code (E0271)
package examples.control_flow.throw_antipattern;

import solix.core.Exception;
import solix.io.Console;

public class CustomRecord {
    public int32 record_id;
    public CustomRecord(int32 record_id) {
        this.record_id = record_id;
    }
}

public class Main {
    public static void bad_throws(int32 selector) {
        if (selector == 1) {
            throw null;
        }
        if (selector == 2) {
            throw 404;
        }
        if (selector == 3) {
            throw new CustomRecord(1);
        }
        throw new Exception("terminal");
        Console::println("Unreachable statement");
    }

    public static int32 main() {
        return 0;
    }
}
```

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Lists all branching, looping, jump, and exception-handling statements.
- [Try Statement](try.md) — Establishes guarded PC intervals intercepted when `throw` unwinds.
- [Catch Clause](catch.md) — Matches thrown exception instances by class hierarchy (`is_instance_of`).
- [Finally Clause](finally.md) — Executes cleanup blocks along unwinding paths via `finally_pc` and pending rethrow.
- [Solixlib Exceptions](../../../solixlib/core/exceptions.md) — Documents `solix.core.Exception` and the standard exception hierarchy.
- [Exception Tables Emitter](../../../compilation/pipeline/emitter/exception_tables.md) — Explains `ExceptionHandlerEntry` generation consumed during `OpCode::Throw`.
- [Runtime Unwinding](../../../runtime/memory/unwinding.md) — Specifies `execute_throw`, reference ownership transfer, and frame cleanup.
- [Runtime Traps](../../../runtime/errors/runtime_traps.md) — Documents `R0014` (`UserException`) and `R0005` (`NullReferenceAccess`).

### Used By / Referenced From
- [Control Flow Index](README.md) — Indexes `throw` as Solix's exception-raising statement.
- [Statements Index](../README.md) — Top-level statement specification hierarchy.
- [Error Handling Guide](../../../../guide/08_error_handling.md) — Introduces `throw` alongside `try`/`catch`/`finally`.
