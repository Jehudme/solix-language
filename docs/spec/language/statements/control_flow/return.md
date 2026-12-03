# Return Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs), [`crates/solix-runtime/src/vm/fast.rs`](../../../../../crates/solix-runtime/src/vm/fast.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `return` statement immediately terminates execution of the innermost enclosing callable—method, free function, constructor, destructor, operator overload, or lambda body—and transfers control back to its caller, optionally passing an evaluated return value. Represented in the AST by [`ReturnStatement`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs) inside `Statement::Return`, it serves both as the primary value-yielding mechanism for non-`void` callables and as an early-exit control transfer in `void` functions and constructors.

Solix enforces strict static return contracts alongside deterministic cleanup. Non-`void` concrete methods must satisfy `block_definitely_returns` across every reachable execution path (`E0212` `MissingReturn`), returned expressions must match or implicitly convert to the declared return type (`E0213` `ReturnTypeMismatch`), destructors (`~ClassName()`) forbid returning any value (`E0211` `ReturnOutsideFunction`), and `return` statements outside callable bodies are rejected in both parsing (`E0124`) and Pass 3 (`E0211`).

> [!IMPORTANT]
> Returning from inside one or more active `try { ... } finally { ... }` blocks executes every enclosing `finally` block from innermost to outermost **before** releasing the current frame's local ARC references and popping the call frame. When returning an owned local variable (`return local_obj;`), the emitter snapshots and retains the value prior to running `finally` so mutations or nullifications inside `finally` cannot corrupt or prematurely free the returned object.

At the bytecode and VM layers, `return` lowers in [`emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs) into optional `OpCode::ConvIToF` integer-to-float widening, ARC `OpCode::IncRef` retention for returned borrowed references, `emit_active_finally_blocks_up_to(0)`, `emit_return_arc_cleanup(...)` across all other frame registers, and finally `OpCode::Return` or `OpCode::ReturnValue`. In [`vm/fast.rs`](../../../../../crates/solix-runtime/src/vm/fast.rs), the `pop_and_return_value!` macro pops the active `CallFrame`, writes the return value into the caller's destination register (or `vm.last_return_value` at the entry frame), and resumes execution at the caller's saved `pc` ([Call Frames](../../../runtime/execution/call_frames.md)).

## Syntax and Lexical Grammar

```ebnf
return_stmt ::= "return" [ expression ] ";" ;
```

In [`parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `ParserState::parse_return_statement` consumes `KeywordReturn` and immediately checks `self.inside_function()` (`self.scope_depth > 0`). If `return` appears at file scope or directly inside a class body outside any block, the parser records `E0124` (`ReturnOutsideFunction`) while continuing to parse the remainder of the statement for clean recovery. Next, if the upcoming token is `PunctuationSemicolon` (`;`), `value` is `None`; otherwise, `parse_expression()` parses the returned expression before `consume_semicolon()` enforces the terminating `;` (`E0101` `ExpectedSemicolon` or `E0193` `MissingOperatorInExpression`).

`ReturnStatement` accepts zero modifiers (`E0117`, `E0155`). Because `return` is a full `Statement`, it may appear directly as the single unbraced arm of `if`, `else`, `while`, `do..while`, or `for`, as well as inside `BlockStatement` bodies and `switch` `case`/`default` clauses.

## Contextual Rules, Modifiers, and Type Semantics

Pass 3 semantic checking in `TypeCheckingVisitor::visit_return_statement` ([`pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs)) validates `return` differently across four callable contexts:

1. **Destructors (`is_inside_destructor == true`):** Bare `return;` (`node.value.is_none()`) is valid for early exit from `~ClassName()`, whereas any `return expr;` (`node.value.is_some()`) emits `E0211` (`ReturnOutsideFunction`).
2. **Lambdas (`!self.lambda_stack.is_empty()`):** Evaluates `node.value` with `expected_return` (or `Type::Primitive(PrimitiveKind::Void)` if `None`). When an explicit or contextual `expected_return` exists, checks `is_assignable_to` or `is_literal_compatible_with_type`, coerces compatible literals (`coerce_literal_node_type`), and emits `E0213` (`ReturnTypeMismatch`) on failure. Regardless, it pushes `returned_type` onto `active_lambda.return_types` to support lambda return-type inference ([Lambda Expression](../../expressions/lambda.md), [Closures Emitter](../../../compilation/pipeline/emitter/closures.md)).
3. **Methods, free functions, constructors, and operator overloads:** Reads `self.current_method_return_type` (`Void` for constructors and `void` methods). If `None`, emits `E0211` (`ReturnOutsideFunction`). Otherwise, evaluates `node.value` against `expected_return_opt` (or `Void` when `value` is `None`), performs literal range/element coercion when compatible (allowing e.g. `return 42;` in an `int8` method or `return [1, 2];` in an `int32[]` method), and emits `E0213` (`ReturnTypeMismatch`) if incompatible. Note that returning `null` is valid for reference return types (`Class`, `Interface`, `Array`, `Tuple`, `FunctionPointer`) and rejected by `E0213` for primitives and enums; returning any signed or unsigned integer expression from a `float32` or `float64` method is accepted via `is_assignable_to` widening.
4. **Non-void completeness (`visit_method_declaration`):** For every method whose return type is not `void` and which lacks `abstract`, `native`, `extern`, and syntax errors, Pass 3 runs `block_definitely_returns(body)` and emits `E0212` (`MissingReturn`) if any reachable execution path can fall off the end of the body without executing `return`, `throw`, or `exit`.

Notice that AST optimization passes ([Dead Code Elimination](../../../compilation/pipeline/optimizer/dead_code_elimination.md)) and [AST Inliner](../../../compilation/pipeline/optimizer/ast_inliner.md) also recognize trailing `Statement::Return` statements inside callee bodies to convert direct tail returns into `Expression::Block` values when inlining small functions into callers.

## Ownership, Lowering, and Runtime Behavior

In [`emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs), `emit_return_statement` carefully sequences value evaluation, numeric conversion, `finally` preservation, ARC reference counting, and opcode emission:

When `return_stmt.value` is `Some(return_value_expression)`, the emitter evaluates the expression into `evaluated_return_register`. If `function.return_type.is_floating_point()` and `expression_type` is a signed or unsigned integer, it emits `OpCode::ConvIToF` into a fresh `converted_register`, frees `evaluated_return_register`, and swaps `evaluated_return_register` to the float register. Next, it determines whether the expression directly names an owned local reference variable (`aliases_local` matching `allocator.lookup_local(...)` and `function.reference_registers.contains(&evaluated_return_register)`).

Two distinct ARC paths follow based on whether `finally` handlers are active:
- **Enclosing `finally` blocks active (`!self.finally_stack.is_empty() && aliases_local`):** The emitter allocates a dedicated temporary `saved_reg`, copies `evaluated_return_register` via `OpCode::Mov`, and emits `OpCode::IncRef` on `saved_reg` whenever the value is a reference, generic, or unresolved type. Because `finally` runs before frame cleanup, snapshotting into `saved_reg` ensures mutations like `local_obj = null;` inside `finally` cannot overwrite or deallocate the returned value.
- **Borrowed reference without `finally` snapshot:** When `!is_returning_owned_local`, the returned expression is a reference/generic/unresolved type, and `self.is_borrowed_reference(return_value_expression)` is `true` (for example, returning a field `this.cached_item`, an array element `items[0]`, or a non-local identifier), the emitter emits `OpCode::IncRef` on `evaluated_return_register` so the caller receives an independent owned strong reference. By contrast, returning a freshly constructed object (`return new Item();`) or owned local (`return local_item;`) transfers the existing +1 reference directly to the caller without an extra `IncRef`/`DecRef` pair.

After preparing the return register, `emit_return_statement` calls `emit_active_finally_blocks_up_to(0)` to inline all active enclosing `finally` blocks in innermost-to-outermost order, calls `emit_return_arc_cleanup(Some(active_return_register))`—which iterates over `allocator.all_allocated_registers()` and emits `OpCode::DecRef` for every reference register **except** `active_return_register`—and emits `Instruction::format_a(OpCode::ReturnValue, 0, active_return_register, 0, 0)`. When `return_stmt.value` is `None`, it simply runs `emit_active_finally_blocks_up_to(0)`, `emit_return_arc_cleanup(None)` (dropping every active local and parameter reference register), and `OpCode::Return`.

At load time, [`context.rs`](../../../../../crates/solix-runtime/src/context.rs) checks `can_fall_through` and appends a sentinel `OpCode::Return` at the end of functions whose execution could reach `instructions.len()`. At runtime in [`vm/fast.rs`](../../../../../crates/solix-runtime/src/vm/fast.rs), `OpCode::Return` writes `Value::Null` and `OpCode::ReturnValue` writes `prev_reg_base[src_idx]` into `caller_reg_base[frame.caller_dst]` (or into `self.last_return_value` when popping the entry frame, where `VirtualMachine::execute()` maps `Value::I32(code)` / `Value::I64(code)` / `Value::Null` to the final process exit code). Note that the bytecode verifier (`verifier.rs`) checks `ReturnValue`'s destination register index bounds, and eligible leaf functions without ARC references may execute tail calls via `OpCode::TailCallDirect`.

## Verified Examples and Anti-Patterns

The valid example below demonstrates early `void` return, integer-to-`float64` return widening, returning a freshly allocated object, and returning an owned local `string` whose value is preserved across a `finally` block that reassigns the local variable.

```solix
package app.return_demo;

import solix.io.Console;

public class Main {
    public static void log_positive(int32 candidate_value) {
        if (candidate_value <= 0) {
            return;
        }
        Console::println("positive=" + candidate_value.to_string());
    }

    public static float64 to_ratio(int32 sample_count) {
        return sample_count;
    }

    public static string snapshot_across_finally() {
        string result_text = "preserved-value";
        try {
            return result_text;
        } finally {
            result_text = "overwritten-in-finally";
            Console::println("cleanup ran");
        }
    }

    public static int32 main() {
        Main::log_positive(-5);
        Main::log_positive(12);
        Console::println("ratio=" + Main::to_ratio(7).to_string());
        Console::println(Main::snapshot_across_finally());
        return 0;
    }
}
```

The anti-pattern below shows compile-time return violations: omitting a return path in a non-void method (`E0212`), returning an incompatible type (`E0213`), returning a value from a `void` method (`E0213`) or destructor (`E0211`), and placing `return` outside any function (`E0124`).

```solix
// Anti-Pattern: missing return path, type mismatch, destructor value return, and top-level return
package app.return_invalid;

// return 1;                             // E0124: ReturnOutsideFunction (and E0195)

public class ResourceGuard {
    public ~ResourceGuard() {
        // return 0;                     // E0211: ReturnOutsideFunction (destructors cannot return a value)
        return;
    }
}

public class Main {
    public static int32 compute_status(bool flag_enabled) {
        if (flag_enabled) {
            // return "ready";           // E0213: ReturnTypeMismatch (expected 'int32', found 'string')
            return 1;
        }
        // Falling off the end without returning triggers E0212 (MissingReturn)
        return 0;
    }

    public static void notify_only() {
        // return 42;                    // E0213: ReturnTypeMismatch (expected 'void', found 'int32')
    }

    public static int32 main() {
        return Main::compute_status(true);
    }
}
```

---

## References

### Uses / Redirects To
- [Method Declaration](../declarations/method.md) — Defines declared return types and concrete vs `abstract`/`native`/`extern` return contracts.
- [Destructor Declaration](../declarations/destructor.md) — Specifies `~ClassName()` restrictions permitting bare `return;` while forbidding value returns (`E0211`).
- [Finally Clause](finally.md) — Details `finally` execution order and local return-value snapshotting prior to cleanup.
- [Lambda Expression](../../expressions/lambda.md) — Explains `return` type checking and inference inside block-bodied lambdas.
- [Call Frames](../../../runtime/execution/call_frames.md) — Specifies `CallFrame` register windows, `caller_dst` return handoff, and frame popping.
- [ARC Insertion](../../../compilation/pipeline/emitter/arc_insertion.md) — Explains `emit_return_arc_cleanup`, `is_borrowed_reference`, and `IncRef`/`DecRef` balance on return.
- [Parser Errors](../../../compilation/diagnostics/parser_errors.md) — Catalogs `E0124` (`ReturnOutsideFunction`) and semicolon diagnostics.
- [Binder Errors](../../../compilation/diagnostics/binder_errors.md) — Catalogs `E0211`, `E0212` (`MissingReturn`), and `E0213` (`ReturnTypeMismatch`).

### Used By / Referenced From
- [Control Flow Index](README.md) — Indexes `ReturnStatement` as Solix's callable termination and value-return statement.
- [Else Branch Clause](else.md) — Relies on `statement_definitely_returns` across `if`/`else` paths to satisfy `E0212`.
- [Bytecode Verifier](../../../runtime/loader/bytecode_verifier.md) — Validates `OpCode::Return` and `OpCode::ReturnValue` register operands at load time.
