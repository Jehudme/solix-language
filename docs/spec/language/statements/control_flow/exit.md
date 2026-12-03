# Exit Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs), [`crates/solix-runtime/src/vm/fast.rs`](../../../../../crates/solix-runtime/src/vm/fast.rs), [`crates/solix-runtime/src/vm/engine.rs`](../../../../../crates/solix-runtime/src/vm/engine.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `exit` statement immediately terminates the Solix virtual machine (`exit(code);`), recording an integer status code and halting instruction dispatch across all active call frames without unwinding the call stack or returning to callers. Represented in the AST by [`ExitStatement`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs) inside `Statement::Exit`, it models process-level or VM-level abortive termination from any depth in the call stack.

Solix deliberately separates `exit(code);` from both [`return`](return.md) and [`throw`](throw.md). Whereas `return` unwinds a single callable frame while running active `finally` handlers and releasing local ARC references—and `throw` walks exception handler tables up the call stack—`exit(code);` emits `OpCode::Exit` directly, freezing `vm.exit_code` and `vm.halted = true` so no further user bytecode instructions execute. Because it never returns normally, Pass 3 treats `exit(...)` as a definitely-terminating statement for non-void return completeness (`E0212`) and conditional initialization merging.

> [!WARNING]
> `exit(code);` bypasses all enclosing `finally` blocks, destructors on frame-local objects, and `emit_return_arc_cleanup`. When strict heap-leak verification (`verify_clean_memory()`) is enabled in an embedded host or test runner, calling `exit(...)` while frame-local heap objects are still live can leave unreleased blocks on the virtual heap; use `return` from `main` or `throw` for clean unwinding whenever deterministic cleanup is required.

Across the toolchain, `exit` is checked for integer type compatibility during Pass 3 (`E0203` `TypeMismatch`), lowered to a single `OpCode::Exit` instruction in [`emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs), validated by the load-time [Bytecode Verifier](../../../runtime/loader/bytecode_verifier.md) and sentinel return analyzer, and executed inside [`vm/fast.rs`](../../../../../crates/solix-runtime/src/vm/fast.rs) and [`vm/engine.rs`](../../../../../crates/solix-runtime/src/vm/engine.rs) to propagate the resulting `i32` status code back to the embedding host or CLI process.

## Syntax and Lexical Grammar

```ebnf
exit_stmt ::= "exit" "(" expression ")" ";" ;
```

In [`parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `ParserState::parse_exit_statement` consumes `TokenKind::KeywordExit` inside `parse_statement_in_block()`, requires `(` (`E0160` `ExpectedOpenParen`), parses a single mandatory status-code expression via `parse_expression()`, requires `)` (`E0104` `ExpectedClosingDelimiter`), and requires a trailing `;` via `consume_semicolon()` (`E0101` `ExpectedSemicolon` or `E0193` `MissingOperatorInExpression`).

Because `exit` is parsed strictly as a statement keyword rather than a value-producing call expression, writing `exit(0)` without parentheses (`exit 0;`), omitting the argument (`exit();`), or attempting to assign its result (`int32 code = exit(0);`) fails syntax parsing.

## Contextual Rules, Modifiers, and Type Semantics

`ExitStatement` is valid in any executable statement block or nested control-flow arm (methods, free functions, constructors, destructors, operator overloads, `try`/`catch`/`finally` handlers, loops, and lambdas) and is forbidden at file scope (`E0195`) or directly in class bodies (`E0128`). It accepts zero modifiers (`E0117`, `E0155`).

In [`pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), `TypeCheckingVisitor::visit_exit_statement` evaluates `node.code` via `evaluate_expression_type` and checks `!code_type.is_signed_integer() && !code_type.is_unsigned_integer() && code_type != Type::Error`. Any non-integer expression—such as `bool`, `float32`, `float64`, `char`, `string`, `void`, or a class reference—emits `E0203` (`TypeMismatch`, expected `int32`). Integer primitives across `int8`, `int16`, `int32`, `int64`, `uint8`, `uint16`, `uint32`, and `uint64` (as well as enum variants, which are integer-typed or integer-backed depending on expression type) pass Pass 3's integer gate; however, runtime extraction in `read_i32_fast` / `read_i32_slow` enforces that `Value::I64` values must fit within signed 32-bit `i32::MIN ..= i32::MAX` or trap with `R0017` (`TypeMismatch`) at execution time.

> [!NOTE]
> `statement_definitely_returns` treats `Statement::Exit(_)` identically to `Statement::Return(_)` and `Statement::Throw(_)`. Consequently, a branch ending with `exit(1);` satisfies `block_definitely_returns` for `E0212` (`MissingReturn`) in non-void methods and enables sibling `if`/`else` definite-assignment refinement in `visit_if_statement`.

## Ownership, Lowering, and Runtime Behavior

In [`emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs), `emit_exit_statement` evaluates `exit_stmt.code` into a temporary register `r_code`, emits `Instruction::format_a(OpCode::Exit, 0, r_code, 0, 0)`, and immediately frees `r_code`. Unlike `emit_return_statement`, it emits neither `emit_active_finally_blocks_up_to(0)` nor `emit_return_arc_cleanup(...)` before `OpCode::Exit`. Both [`bytecode_optimizer.rs`](../../../compilation/pipeline/optimizer/bytecode_optimizer.md) and [`escape_analysis.rs`](../../../../../crates/solix-compilation/src/phases/optimizer/escape_analysis.rs) recognize `OpCode::Exit` as a basic-block terminator alongside `Return`, `ReturnValue`, and `Throw`, and [`context.rs`](../../../../../crates/solix-runtime/src/context.rs) recognizes a trailing `OpCode::Exit` as non-fallthrough so no redundant sentinel `OpCode::Return` is appended after it.

During AOT bytecode loading in [`verifier.rs`](../../../../../crates/solix-runtime/src/verifier.rs), `OpCode::Exit` passes register-index bounds checking via `check_reg(instruction.dst(), "exit_code")` against the function's allocated frame register count (`num_registers`).

At runtime in [`vm/fast.rs`](../../../../../crates/solix-runtime/src/vm/fast.rs), `OpCode::Exit` reads `reg_base[dst]` via `read_i32_fast` (accepting `Value::I32` directly or `Value::I64` within `i32` range via `read_i32_slow`, and otherwise raising `RuntimeError::TypeMismatch` `R0017`), assigns `self.exit_code = Some(code)`, sets `self.halted = true`, and breaks out of `'dispatch_loop`. Control returns to `VirtualMachine::run_internal()` in [`vm/engine.rs`](../../../../../crates/solix-runtime/src/vm/engine.rs), which still releases entry-point CLI `args` and `static_slots` references after `run_loop` exits and returns `Value::I32(code)` (even if `exit` fired during static initialization `@init`, where `if self.halted` short-circuits entry-point invocation). Calling `VirtualMachine::execute()` returns `code` directly as the process `i32` exit status, while `RuntimeErrorCode::ExplicitExit` (`R0021`) represents explicit non-zero exit status in [Runtime Traps](../../../runtime/errors/runtime_traps.md) and [Virtual Machine Embedding](../../../runtime/embedding/virtual_machine.md).

## Verified Examples and Anti-Patterns

The valid example below uses `exit(1);` inside an error-handling branch of a non-void helper function—demonstrating that Pass 3 recognizes `exit` as a terminating control-flow path (`E0212`)—and terminates cleanly with `return 0;` on normal execution.

```solix
package app.exit_demo;

import solix.io.Console;

public class Main {
    public static int32 parse_positive_port(int32 port_number) {
        if (port_number <= 0 || port_number > 65535) {
            Console::println("fatal: invalid port " + port_number.to_string());
            exit(1);
        }
        return port_number;
    }

    public static int32 main() {
        int32 active_port = Main::parse_positive_port(8080);
        Console::println("listening on " + active_port.to_string());
        return 0;
    }
}
```

The anti-pattern below illustrates invalid `exit` invocations: passing a `string` or `bool` instead of an integer (`E0203`), omitting the required argument (`exit();`), and relying on `finally` cleanup after calling `exit(...)` (the `finally` block will not execute).

```solix
// Anti-Pattern: non-integer exit code, missing code argument, and bypassed finally block
package app.exit_invalid;

import solix.io.Console;

public class Main {
    public static void risky_shutdown() {
        try {
            // exit("fatal");           // E0203: TypeMismatch (expected 'int32', found 'string')
            // exit(false);             // E0203: TypeMismatch (expected 'int32', found 'bool')
            // exit();                  // Syntax error: expected integer expression inside exit(...)
            exit(2);
        } finally {
            // Unreachable at runtime: OpCode::Exit halts the VM without running finally blocks
            Console::println("this cleanup will not run");
        }
    }

    public static int32 main() {
        Main::risky_shutdown();
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Int32 Primitive](../../primitives/int32.md) — Specifies the signed 32-bit integer status representation read by `OpCode::Exit`.
- [Return Statement](return.md) — Contrasts stack-unwinding callable returns (with `finally` and ARC cleanup) against immediate `exit(code);` VM halts.
- [Throw Statement](throw.md) — Contrasts structured exception unwinding against un-catchable `OpCode::Exit` termination.
- [Runtime VM ISA](../../../runtime/execution/isa.md) — Defines `OpCode::Exit` instruction encoding and interpreter halt behavior.
- [Bytecode Verifier](../../../runtime/loader/bytecode_verifier.md) — Documents load-time register bounds validation for `OpCode::Exit`.
- [Virtual Machine Embedding](../../../runtime/embedding/virtual_machine.md) — Documents `VirtualMachine::run()`, `execute()`, `exit_code`, and `verify_clean_memory()` interactions.
- [Runtime Traps](../../../runtime/errors/runtime_traps.md) — Documents `R0017` (`TypeMismatch`) and `R0021` (`ExplicitExit`).
- [Binder Errors](../../../compilation/diagnostics/binder_errors.md) — Catalogs `E0203` (`TypeMismatch`) and `E0212` (`MissingReturn`).

### Used By / Referenced From
- [Control Flow Index](README.md) — Indexes `ExitStatement` as Solix's immediate VM termination statement.
- [Interpreter Execution Loop](../../../runtime/execution/interpreter.md) — Implements `OpCode::Exit` loop termination and `halted` flag handling.
