# Assert Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs), [`crates/solix-runtime/src/vm/fast.rs`](../../../../../crates/solix-runtime/src/vm/fast.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `assert` statement verifies a runtime invariant expressed as a strict `bool` condition (`assert(condition);` or `assert(condition, message);`), continuing execution silently when `condition` evaluates to `true` and raising a structured assertion error when `condition` evaluates to `false`. Represented in the AST by [`AssertStatement`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs) inside `Statement::Assert`, `assert` is a first-class statement keyword rather than an optional preprocessor macro, guaranteeing uniform runtime safety checks across debug and release builds.

Solix enforces strict static typing on both arguments to `assert` so invariant checks remain self-documenting and free of silent coercions. In [`pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), `TypeCheckingVisitor::visit_assert_statement` requires `condition` to have exact type `bool` (`E0203` `TypeMismatch`) and requires any optional second `message` expression to evaluate to `string` (`E0317` `AssertMessageNotString`).

> [!IMPORTANT]
> At bytecode lowering, `assert` does **not** emit a special assert opcode: [`emit_assert_statement`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs) branches past a failure block with `OpCode::JumpIfTrue`, formats a `"AssertionError: ..."` string, and raises it via `OpCode::Throw`. Consequently, failed assertions execute enclosing `finally` blocks, can be caught by `AssertionError`, `Exception`, `RuntimeException`, or `string` handlers, and surface as `R0014` (`UserException`) when uncaught (distinct from the internal native builtin trap `R0018` `AssertionFailed` in [Runtime Builtins](../../../runtime/execution/builtins.md)).

Because failed `assert` statements lower directly to `OpCode::Throw`, assertion failures participate seamlessly in Solix's deterministic Automatic Reference Counting (ARC) and stack-unwinding machinery ([Stack Unwinding](../../../runtime/memory/unwinding.md)). When `condition` evaluates `true`—the hot path—execution takes a single forward `JumpIfTrue` without allocating any failure string or touching the heap.

## Syntax and Lexical Grammar

```ebnf
assert_stmt ::= "assert" "(" expression [ "," expression ] ")" ";" ;
```

In [`parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `ParserState::parse_assert_statement` consumes `KeywordAssert` and immediately requires `PunctuationOpenParen` (`(`), emitting `E0160` (`ExpectedOpenParen`) if absent. It then parses the mandatory `condition` expression via `parse_expression()`. If the next token is `PunctuationComma` (`,`), it consumes the comma and parses the optional `message` expression; otherwise `message` remains `None`. Finally, it mandates `)` (`E0104` `ExpectedClosingDelimiter`) and terminates via `consume_semicolon()` (`E0101` `ExpectedSemicolon` or `E0193` `MissingOperatorInExpression`).

Unlike function-call expressions, `assert(...)` cannot be invoked as a value-producing expression inside assignments or subexpressions; it is parsed exclusively by `parse_statement_in_block()` when the leading token is `TokenKind::KeywordAssert`. Omitting `condition` entirely (writing `assert();`) fails expression parsing inside parentheses and synchronizes via `synchronize_in_block()`.

## Contextual Rules, Modifiers, and Type Semantics

`AssertStatement` is permitted only inside executable statement blocks and control-flow arms (methods, free functions, constructors, destructors, operator overloads, and block-bodied lambdas), rejecting file top-level (`E0195`), class-body (`E0128`), and modifier-prefixed (`E0117`, `E0155`) contexts. The statement accepts zero modifiers.

During Pass 3 (`visit_assert_statement`), `evaluate_expression_type(&node.condition)` evaluates `condition` first (evaluating any subexpressions strictly left to right). Unless `condition_type` is `Type::Error` (which suppresses cascading diagnostics), any type other than `Type::Primitive(PrimitiveKind::Bool)`—including `int32`, `float64`, `string`, or class references—emits `E0203` (`TypeMismatch`, expected `bool`). Next, if `node.message` is `Some(message_expr)`, `evaluate_expression_type(message_expr)` checks whether the message type is `"std::string"`, `"std.string"`, `"string"`, or `"solix.core.String"` ([String Primitive](../../primitives/string.md)); any other non-error type emits `E0317` (`AssertMessageNotString`).

Notice that `statement_definitely_returns` returns `false` for `Statement::Assert` even when the condition is the literal `false`. Therefore, an `assert(false, "unreachable");` inside a non-void method branch does **not** satisfy `block_definitely_returns` for `E0212` (`MissingReturn`), nor does it mark sibling `if`/`else` local variable initializations as guaranteed; developers who need a compiler-recognized terminating exit in a non-void branch must follow or replace it with `throw` ([Throw Statement](throw.md)), `return` ([Return Statement](return.md)), or `exit` ([Exit Statement](exit.md)).

## Ownership, Lowering, and Runtime Behavior

In [`emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs), `emit_assert_statement` compiles `assert` with zero heap overhead on passing checks. First, it evaluates `assert_stmt.condition` into `condition_register`, emits `Instruction::format_c(OpCode::JumpIfTrue, 0, condition_register, 0)` (`jump_patch_pc`), and immediately frees `condition_register`. Next, inside the failure path (executed only when `condition` is `false`), it allocates `error_register` and constructs the thrown payload according to three cases:

1. **No custom message:** Adds `"AssertionError: Assertion failed"` to the module constant pool and emits `OpCode::LoadConst` into `error_register`.
2. **String-literal message (`assert(cond, "text");`):** Prepends `"AssertionError: "` at compile time (`format!("AssertionError: {literal_string}")`), interns the combined constant string directly in the constant pool, and emits a single `OpCode::LoadConst`—requiring zero runtime string concatenation.
3. **Dynamic string expression (`assert(cond, build_msg());`):** Evaluates `message_expression` into `message_temp` only inside the failure branch (lazy evaluation—the message expression is never evaluated when `condition` is `true`!), loads `"AssertionError: "` into `prefix_register`, copies both into a 2-register argument window, invokes `OpCode::CallSymbol` on `__builtin_str_concat` to produce `error_register`, and frees the temporary window and registers.

After populating `error_register`, the emitter emits `Instruction::format_a(OpCode::Throw, 0, error_register, 0, 0)`, frees `error_register`, and backpatches `jump_patch_pc` (`OpCode::JumpIfTrue`) to `pass_pc` immediately after `Throw`.

At runtime in [`vm/fast.rs`](../../../../../crates/solix-runtime/src/vm/fast.rs), executing `OpCode::Throw` on a `BlockTag::String` heap object whose UTF-8 content begins with `"AssertionError:"` triggers structured exception handler matching: `catch` clauses typed as `AssertionError`, `Exception`, `RuntimeException`, or `string` (including package-qualified names) match the thrown string, execute any enclosing `finally` blocks, and release frame ARC references along unwound frames. If no matching `catch` handler exists on the call stack, the VM finishes unwinding and returns `RuntimeError::UserException` (`R0014`) carrying the `"AssertionError: ..."` message ([Runtime Traps](../../../runtime/errors/runtime_traps.md)).

> [!TIP]
> Because `message` is emitted strictly inside the failure block after `OpCode::JumpIfTrue`, expensive string formatting in `assert(is_valid, "bad state: " + state.to_string());` executes **only** when `is_valid` is `false`.

## Verified Examples and Anti-Patterns

The valid example below shows one-argument and two-argument `assert` statements (both literal and lazily evaluated dynamic messages) alongside `try` / `catch` interception of an assertion failure.

```solix
package app.assert_demo;

import solix.io.Console;

public class Main {
    public static int32 divide_checked(int32 numerator, int32 denominator) {
        assert(denominator != 0, "denominator must not be zero");
        return numerator / denominator;
    }

    public static int32 main() {
        int32 safe_quotient = Main::divide_checked(42, 6);
        assert(safe_quotient == 7);

        try {
            assert(safe_quotient > 100, "unexpected quotient=" + safe_quotient.to_string());
        } catch (string failure_message) {
            Console::println("caught: " + failure_message);
        }
        return 0;
    }
}
```

The anti-pattern below shows the two primary compile-time diagnostics for `assert`: passing a non-`bool` integer predicate (`E0203`) and passing a non-`string` diagnostic message (`E0317`), as well as relying on `assert(false)` to satisfy non-void method return checking (`E0212`).

```solix
// Anti-Pattern: non-bool condition, non-string message, and missing return after assert(false)
package app.assert_invalid;

public class Main {
    public static int32 validate_count(int32 item_count) {
        // assert(item_count);                 // E0203: TypeMismatch (expected 'bool', found 'int32')
        // assert(item_count > 0, 404);        // E0317: AssertMessageNotString (found 'int32')

        if (item_count < 0) {
            assert(false, "negative count");
            // Missing `return` or `throw` here triggers E0212 (MissingReturn) on `validate_count`
            return -1;
        }
        return item_count;
    }

    public static int32 main() {
        return Main::validate_count(5);
    }
}
```

---

## References

### Uses / Redirects To
- [Bool Primitive](../../primitives/bool.md) — Specifies the strict `bool` condition type enforced on `assert` (`E0203`).
- [String Primitive](../../primitives/string.md) — Specifies the `string` / `solix.core.String` message contract enforced by `E0317`.
- [Throw Statement](throw.md) — Documents `OpCode::Throw` exception unwinding, which `assert` lowers to upon failure.
- [Try Statement](try.md) — Details guarded PC ranges capable of intercepting or cleaning up after failed assertions.
- [Catch Clause](catch.md) — Explains runtime matching for `AssertionError`, `Exception`, `RuntimeException`, and `string` handlers.
- [Binder Errors](../../../compilation/diagnostics/binder_errors.md) — Catalogs `E0203` (`TypeMismatch`), `E0212` (`MissingReturn`), and `E0317` (`AssertMessageNotString`).
- [Control Flow Emitter](../../../compilation/pipeline/emitter/control_flow.md) — Documents `JumpIfTrue` bypass emission, constant formatting, and `__builtin_str_concat` calls.
- [Runtime Traps](../../../runtime/errors/runtime_traps.md) — Distinguishes uncaught assertion `R0014` (`UserException`) from internal native builtin `R0018` (`AssertionFailed`).

### Used By / Referenced From
- [Control Flow Index](README.md) — Indexes `AssertStatement` among Solix's diagnostic and control-flow statements.
- [String Primitive](../../primitives/string.md) — References `assert`'s `E0317` string message requirement.
- [Stack Unwinding](../../../runtime/memory/unwinding.md) — Unwinds stack frames and drops ARC references when an assertion fails via `OpCode::Throw`.
