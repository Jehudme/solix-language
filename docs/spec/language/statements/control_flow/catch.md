# Catch Clause

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs), [`crates/solix-compilation/src/phases/emitter/exceptions.rs`](../../../../../crates/solix-compilation/src/phases/emitter/exceptions.rs), [`crates/solix-runtime/src/vm/fast.rs`](../../../../../crates/solix-runtime/src/vm/fast.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

A `catch` clause attaches a typed exception handler to an enclosing [Try Statement](try.md), intercepting thrown objects whose runtime class matches or inherits from the declared parameter type and binding the exception instance to an immutable local variable within a braced handler block. Because multiple `catch` clauses are evaluated in source order from most specific to most general, programs can handle distinct failure categories separately without losing static type safety.

Solix enforces strict exception-hierarchy typing on `catch` parameters: only classes inheriting from `solix.core.Exception` are valid (`E0315`), duplicate handlers for the same class are rejected (`E0202`), and placing a subclass handler after a superclass handler is flagged as unreachable (`E0203`). During emission, each `catch` clause becomes an `ExceptionHandlerEntry` in `CompiledFunction::exception_handlers` targeting `handler_pc`, while the VM unwinder cleans up `try`-block [ARC](../../../runtime/memory/arc.md) registers before storing the thrown reference into `catch_reg` and transferring control.

> [!IMPORTANT]
> The exception variable declared in `catch (ExceptionType error_name)` is implicitly `const` (`is_const: true` in Pass 3 symbol binding); attempting to reassign `error_name` inside the `catch` block emits `E0210` (`CannotAssignToConst`).

## Syntax and Lexical Grammar

```ebnf
catch_clause ::= "catch" "(" type_annotation ident ")" block ;
```

In [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `catch` clauses are parsed exclusively inside `parse_try_statement` immediately after the `try` block and before any `finally` clause. When `TokenKind::KeywordCatch` is matched, the parser requires an opening parenthesis `(`, returning `E0141` (`MalformedCatchParameter`) if missing. An empty parameter list `catch ()` records `E0141`, advances past `)`, and synthesizes a placeholder `void` `CatchClause` so parsing of the following block can continue.

For valid clauses, the parser parses `exception_type` via `parse_type_annotation()`, consumes a single identifier for `variable_name`, requires `)` (`E0104` `ExpectedClosingDelimiter`), and requires `{` to begin a braced `BlockStatement` (`E0177` `ExpectedCatchOrFinallyBlock`). Bare catch-all syntax without parameters (`catch { ... }`) and multi-type union catches (`catch (TypeA | TypeB name)`) are not part of Solix grammar; authors handle multiple related classes by catching a common base class such as `RuntimeException` or `Exception`. Consult [Parser Pipeline](../../../compilation/pipeline/parser.md) and [Parser Errors](../../../compilation/diagnostics/parser_errors.md) for details.

## Contextual Rules, Modifiers, and Type Semantics

A `catch` clause is valid only as a direct clause of a [Try Statement](try.md) and cannot appear standalone or after a `finally` block. Modifiers such as `const`, `static`, `public`, or `weak` cannot appear inside the `catch (...)` parameter header or before `catch`.

During Pass 3 semantic analysis in [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), `visit_try_statement` resolves `exception_type` and checks three invariants across the clause list. First, the type must resolve to a `Type::Class` (`E0203` `TypeMismatch` if primitive, interface, array, or unresolved). Second, the class must inherit from `Exception` or `solix.core.Exception`—with a standalone fallback checking `*Exception`, `*Error`, `*Err`, or `*Fault` suffixes when core stdlib symbols are absent—emitting `E0315` (`CatchTypeNotException`) otherwise. Third, `caught_symbols` tracks earlier exception classes on the same `try`: repeating an identical class emits `E0202` (`DuplicateSymbol`), and placing a subclass after an already-caught superclass emits `E0203` (`TypeMismatch`, unreachable catch clause).

Inside `visit_catch_clause`, the binder opens a dedicated lexical scope (`enter_scope()`), inserts `variable_name` with `is_const: true` and `symbol_type = exception_type`, and visits all statements in the handler block before exiting the scope. Reassigning the bound catch identifier fails with `E0210` (`CannotAssignToConst`). Meanwhile, `visit_try_statement` resets `initialized_locals` to `before_try` before visiting each `catch` clause and intersects surviving non-returning branches so variables initialized only inside one `catch` branch are not falsely marked definitely initialized afterward.

> [!WARNING]
> Putting `catch (Exception base_err)` before `catch (IOException io_err)` makes the second handler unreachable and triggers `E0203`; always order `catch` clauses from narrowest subclass to broadest base exception.

## Ownership, Lowering, and Runtime Behavior

In [`crates/solix-compilation/src/phases/emitter/exceptions.rs`](../../../../../crates/solix-compilation/src/phases/emitter/exceptions.rs), each `catch` clause enters a register allocator scope, allocates a local register `catch_reg` bound to `variable_name`, registers `catch_reg` in `self.function.reference_registers`, and pushes an `ExceptionHandlerEntry` covering `[try_start_pc, try_end_pc)` with `catch_type_symbol: Some(mangled_type)`, `handler_pc`, and `try_ref_regs`. Because `try_ref_regs` are excluded from reuse until all `catch` clauses finish emitting, live references from `try` cannot collide with `catch`-local registers. If the enclosing `try` also has a `finally` block, `self.finally_stack` remains active while emitting the `catch` body, and the emitter registers an additional `<any>` (`catch_type_symbol: None`) unwinding entry spanning `[handler_pc, catch_end_pc)` so exceptions thrown or rethrown inside `catch` still run `finally` once before propagating outward.

At runtime, `execute_throw` in [`crates/solix-runtime/src/vm/fast.rs`](../../../../../crates/solix-runtime/src/vm/fast.rs) scans `func.exception_handlers` for entries where `cur_pc >= try_start_pc && cur_pc < try_end_pc`, checking `is_instance_of` against the thrown object's vtable ID (as well as special string matching for `AssertionError:` assertion strings). Among matching entries, the unwinder chooses the narrowest enclosing span (`try_end_pc - try_start_pc`) and prefers typed `catch` handlers over catch-all `finally` handlers of equal span length. Before jumping to `handler_pc`, it releases every register in `try_ref_regs` except `catch_reg` and except any register pointing to the thrown `exception_address` itself, writes `exc_val` into `catch_reg`, and resumes execution at `handler_pc`. On normal exit from the `catch` block, `emit_block_exit_arc_cleanup` decrements `catch_reg` and `catch`-scoped locals before jumping to `finally` or `exit_pc`. See [Exception Tables Emitter](../../../compilation/pipeline/emitter/exception_tables.md) and [Runtime Unwinding](../../../runtime/memory/unwinding.md) for details.

## Verified Examples and Anti-Patterns

The valid example below orders specific `IllegalArgumentException` and `RuntimeException` handlers ahead of a base `Exception` handler and inspects the immutable caught exception's `message` field.

```solix
package examples.control_flow.catch_clause;

import solix.core.Exception;
import solix.core.IllegalArgumentException;
import solix.core.RuntimeException;
import solix.io.Console;

public class Main {
    public static void trigger_failure(int32 failure_kind) {
        if (failure_kind == 1) {
            throw new IllegalArgumentException("failure_kind", "invalid selector");
        }
        throw new RuntimeException("general runtime failure");
    }

    public static int32 main() {
        try {
            Main::trigger_failure(1);
        } catch (IllegalArgumentException arg_error) {
            Console::println("IllegalArgument: " + arg_error.message);
        } catch (RuntimeException runtime_error) {
            Console::println("Runtime: " + runtime_error.message);
        } catch (Exception fallback_error) {
            Console::println("Fallback: " + fallback_error.message);
        }
        return 0;
    }
}
```

The anti-pattern below demonstrates three compile-time errors on `catch` clauses: catching a non-exception class (`PlainPayload`) emits `E0315` (`CatchTypeNotException`), catching a subclass after `Exception` emits `E0203` (`TypeMismatch`, unreachable clause), and reassigning the `const` catch binding emits `E0210` (`CannotAssignToConst`).

```solix
// Anti-Pattern: non-exception catch type (E0315), shadowed subclass (E0203), and const reassignment (E0210)
package examples.control_flow.catch_antipattern;

import solix.core.Exception;
import solix.core.RuntimeException;

public class PlainPayload {
    public string detail;
    public PlainPayload(string detail) {
        this.detail = detail;
    }
}

public class Main {
    public static int32 main() {
        try {
            throw new RuntimeException("boom");
        } catch (PlainPayload bad_payload) {
            bad_payload = null;
        } catch (Exception base_error) {
            base_error = new Exception("reassigned");
        } catch (RuntimeException unreachable_error) {
            throw unreachable_error;
        }
        return 0;
    }
}
```

## References

### Uses / Redirects To
- [Control Flow Index](README.md) — Lists all branching, looping, jump, and exception-handling statements.
- [Try Statement](try.md) — Defines the enclosing guarded block and handler list container.
- [Finally Clause](finally.md) — Executes deterministically after `catch` completion or when `catch` throws.
- [Throw Statement](throw.md) — Raises the typed exception object matched by `catch`.
- [Const Modifier](../../modifiers/const.md) — Explains immutability semantics enforced on `catch` bindings (`E0210`).
- [Solixlib Exceptions](../../../solixlib/core/exceptions.md) — Documents `solix.core.Exception` and its standard subclasses.
- [Exception Tables Emitter](../../../compilation/pipeline/emitter/exception_tables.md) — Details `ExceptionHandlerEntry` generation and `try_ref_regs` exclusion.
- [Runtime Unwinding](../../../runtime/memory/unwinding.md) — Explains `is_instance_of` handler matching and `catch_reg` binding.

### Used By / Referenced From
- [Control Flow Index](README.md) — Indexes `catch` among Solix's structured exception constructs.
- [Statements Index](../README.md) — Top-level statement specification catalog.
- [Try Statement](try.md) — Delegates typed exception interception semantics to `catch`.
