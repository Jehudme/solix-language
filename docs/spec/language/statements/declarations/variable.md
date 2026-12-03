# Local Variable Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

A local variable declaration introduces a lexically scoped binding inside a function, method, constructor, destructor, operator, lambda, or nested [Block Statement](../control_flow/block.md). Modeled as `VariableDeclarationStatement` in [`control_flow.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs), every local variable requires an explicit [Static Type System](../../types.md) annotation, an optional `const` immutability qualifier, and an optional initialization expression—supporting both single bindings and comma-separated multi-declarator lists sharing one type annotation.

Solix enforces explicit local variable typing and definite-assignment tracking to keep register allocation, numeric coercions, and Automatic Reference Counting ([ARC](../../../runtime/memory/arc.md)) completely deterministic without garbage-collector stack scanning or runtime type tags on primitive values. Uninitialized local variables are tracked statically across branches and loops so reading an unassigned variable triggers a compile-time error (`E0272`), while reference-typed locals that omit an initializer are safely zeroed to `null` at the bytecode level so block-exit ARC cleanup (`DecRef`) never dereferences an uninitialized register.

> [!NOTE]
> Unlike class and top-level [Field Declarations](field.md), local variables exist exclusively inside executable statement blocks, permit only the [`const`](../../modifiers/const.md) modifier, and reside in per-frame virtual machine registers rather than `VirtualHeap` object slots or the static partition.

Across the compiler pipeline, `ParserState::parse_statement_in_block` parses `[const] Type ident [= expr] {, ident [= expr]};`, rejects non-`const` modifiers (`E0117`, `E0155`), and forbids bare variable declarations as solitary unbraced `if`/`else`/`while` bodies (`E0120`). During [Pass 3 Type Checking](../../../compilation/pipeline/binder/type_checking.md), `visit_variable_declaration` resolves the declared type, prevents same-scope redeclaration (`E0202`), verifies `const` constant-expression constraints (`E0287`), checks initializer assignability (`E0203`), and seeds definite-assignment dataflow tracking (`E0272`). Finally, [`emit_variable_declaration_statement`](../../../compilation/pipeline/emitter/control_flow.md) allocates a virtual register, emits debug metadata for DAP inspection, handles numeric or ARC initialization, and schedules deterministic `DecRef` cleanup when the enclosing lexical scope exits.

## Syntax and Lexical Grammar

```ebnf
var_decl   ::= [ "const" ] type_annotation declarator { "," declarator } ";" ;
declarator ::= ident [ "=" expression ] ;
```

In [`parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_statement_in_block` dispatches local variable declarations along two paths. When the leading token is `TokenKind::KeywordConst`, the parser consumes `const`, parses a required `type_annotation`, and consumes one or more comma-separated `ident [ "=" expression ]` declarators before requiring `;`, producing a `Vec<VariableDeclarationStatement>` where every declarator shares `is_const: true` and a cloned `var_type`. When no `const` keyword appears, the parser first checks for disallowed modifiers (`public`, `private`, `protected`, `internal`, `static`, `virtual`, `override`, `abstract`, `final`, `inline`, `native`, `weak`, emitting `E0117` `ModifierOnLocalVariable`; or `extern`, emitting `E0155` `ExternInsideFunction`), then checks `is_declaration_start()` to disambiguate `Type ident ...;` from expression statements starting with an identifier.

Because `Type ident` could also look like an illegal nested function (`int32 helper() { ... }`), `parse_statement_in_block` checks immediately after consuming `name_span` whether `(` or `<` follows; if so, it emits `E0123` (`MethodInsideMethod`) and recovers via method parsing. Otherwise, it parses the optional `= expression` initializer and any `, ident [= expression]` sibling declarators, requiring a terminating `;` (`E0101` `ExpectedSemicolon` or `E0193` `MissingOperatorInExpression`). Inside `parse_branch_statement` (used for `if`, `else`, and `while` single-statement bodies), encountering `const` or `is_declaration_start()` without enclosing `{ ... }` braces emits `E0120` (`SolitaryDeclarationInBranchOrLoop`), because a variable declared as the sole statement of a branch would have no distinct block scope.

## Contextual Rules, Modifiers, and Type Semantics

Local variable declarations are valid inside any executable statement block—including function/method bodies, constructors, destructors, operator overloads, lambda bodies, `for` loop headers (`for (int32 index = 0; ...)`), `try`/`catch`/`finally` blocks, and nested `{ ... }` blocks—and are invalid at file top level (`E0195` `InvalidTopLevelToken`) or directly inside a class body (`E0128`). The only permitted modifier on a local variable is `const`. When `const` is present, [Pass 3 Type Checking](../../../compilation/pipeline/binder/type_checking.md) enforces two strict rules: an initializer must be provided, and that initializer must satisfy `is_constant_expression` (literal values, arithmetic/logical/bitwise combinations of constants, or references to other compile-time constants); omitting the initializer or using a runtime expression emits `E0287` (`InvalidExpressionInConstantContext`). Subsequent assignments (`=`, `+=`, `++`, `--`) targeting a `const` local variable trigger `E0210` (`CannotAssignToConst`).

During Pass 3, `visit_variable_declaration` resolves `var_type` and validates several type invariants before inserting the variable into the current lexical scope. Ambiguous unqualified names imported from multiple wildcard packages emit `E0224` (`AmbiguousImport`), unresolved type names emit `E0201` (`UndefinedSymbol`), and declaring a variable of type `void` emits `E0254` (`VoidTypeNotAllowedHere`). Redeclaring a variable name that already exists in the innermost lexical block (`scope_stack.last()`) triggers `E0202` (`DuplicateSymbol`); however, declaring a variable with the same name in a nested inner block cleanly shadows the outer binding for the duration of the inner block. If `var_type` is an instantiated generic class, Pass 3 triggers on-demand monomorphization via `GenericBlueprintRegistry::monomorphize_class` (`E0216` / `E0318` on invalid arity or bounds).

> [!IMPORTANT]
> Initializer expressions are evaluated left-to-right (in declarator order for comma-separated declarations) with `declared_type` passed as the expected target type. Passing the expected type enables parameter-type inference on [Lambda Expressions](../../expressions/lambda.md) and checked coercion of integer and floating-point literals; incompatible initializer types emit `E0203` (`TypeMismatch`).

Solix tracks definite assignment for every local variable through `tracked_locals` and `initialized_locals`. A variable declared with `= expression` is added to `initialized_locals` immediately after its initializer is checked. A variable declared without an initializer (`int32 result;`) remains untracked as initialized until assigned along every reachable control-flow path—for example, inside both the `then` and `else` arms of an `if` statement or every branch of an exhaustive `switch`. Reading a local variable before it is definitely initialized emits `E0272` (`UninitializedVariableUsed`).

## Ownership, Lowering, and Runtime Behavior

At bytecode emission, `emit_variable_declaration_statement` in [`control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs) reserves a local register index via `RegisterAllocator::alloc_local` and records a `LocalVariableDebugInfo` entry (`register`, `name`, `type_name`, `var_type`, `start_pc`, `end_pc`, `is_parameter: false`) so source-level debuggers (DAP) and stack trace formatters can inspect local bindings. Primitive locals (`int8` through `uint64`, `float32`, `float64`, `bool`, `char`) and `enum` locals store their values directly inside the 64-bit [Call Frame](../../../runtime/execution/call_frames.md) register slot with zero heap allocation; assigning an integer initializer to a `float32` or `float64` local automatically emits `OpCode::ConvIToF`.

For reference-typed locals (`class`, `interface`, `array`, `tuple`, `function` pointer, or `string`), the emitter calls `track_reference_register(local_reg)` to bind the register to the current lexical block's ARC cleanup table. If an initializer is omitted, the emitter writes `OpCode::LoadNull` into `local_reg` so the register always holds a valid value before any branch or cleanup executes. If the initializer produces a borrowed reference (such as reading an existing variable, field, or array slot rather than allocating a fresh object via `new`), the emitter emits `OpCode::IncRef` to establish the local variable's own owning reference; newly allocated values (`new`) already arrive with reference count `1` and transfer ownership directly into `local_reg` without a redundant `IncRef`.

When execution reaches the end of the enclosing [Block Statement](../control_flow/block.md)—or leaves it early via `return`, `break`, `continue`, or exception unwinding—[ARC Insertion](../../../compilation/pipeline/emitter/arc_insertion.md) emits `OpCode::DecRef` for every tracked reference register in that scope in reverse declaration order (excluding the returned register when transferring ownership out of a function). If a local variable is captured by a lambda expression, [Closure Lowering](../../../compilation/pipeline/emitter/closures.md) captures the binding into the closure's heap-allocated environment (`BlockTag::Closure`) so the captured value outlives the declaring stack frame safely.

## Verified Examples and Anti-Patterns

The valid example below illustrates typed local variables, `const` compile-time local bindings, comma-separated multi-declarators, deferred definite initialization across `if`/`else` branches, inner-block shadowing, and deterministic ARC cleanup on block exit.

```solix
package app.variable_demo;

import solix.io.Console;

public class Session {
    private string session_label;

    public Session(string initial_label) {
        this.session_label = initial_label;
    }

    public string label() {
        return this.session_label;
    }
}

public class Main {
    public static int32 main() {
        const int32 max_retries = 3;
        int32 attempt_count = 0, step_delta = 1;
        string status_message;

        if (attempt_count < max_retries) {
            status_message = "ready";
        } else {
            status_message = "exhausted";
        }

        {
            Session active_session = new Session("primary");
            int32 attempt_count = 99;
            Console::println(active_session.label() + " " + status_message + " " + attempt_count);
        }

        return attempt_count + step_delta - 1;
    }
}
```

The anti-pattern below shows invalid local variable declarations: applying forbidden access or storage modifiers (`E0117`), declaring a `void` local (`E0254`), using a runtime expression in a `const` initializer (`E0287`), reassigning a `const` variable (`E0210`), redeclaring a variable in the same scope (`E0202`), reading an uninitialized local (`E0272`), and placing a solitary declaration in an unbraced `if` branch (`E0120`).

```solix
// Anti-Pattern: invalid local modifiers, const violations, and uninitialized reads
package app.variable_invalid;

public class Main {
    public static int32 compute_seed() {
        return 7;
    }

    public static int32 main() {
        // private int32 bad_visibility = 1;        // E0117: ModifierOnLocalVariable
        // void empty_local;                        // E0254: VoidTypeNotAllowedHere
        // const int32 dynamic_const = Main::compute_seed(); // E0287: InvalidExpressionInConstantContext

        const int32 fixed_scale = 4;
        // fixed_scale = 8;                         // E0210: CannotAssignToConst

        int32 duplicate_name = 10;
        // int32 duplicate_name = 20;               // E0202: DuplicateSymbol (same scope)

        int32 pending_value;
        // int32 invalid_read = pending_value + 1;  // E0272: UninitializedVariableUsed

        // if (duplicate_name > 0)
        //     int32 solitary_var = 5;              // E0120: SolitaryDeclarationInBranchOrLoop

        return fixed_scale;
    }
}
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Categorizes local `variable` declarations alongside top-level, member, and generic declarations.
- [Static Type System](../../types.md) — Defines valid variable type annotations, literal coercions, and assignability rules.
- [Const Modifier](../../modifiers/const.md) — Specifies compile-time constant expression rules (`E0287`) and immutability enforcement (`E0210`).
- [Block Statement](../control_flow/block.md) — Defines lexical block boundaries, variable shadowing, and deterministic ARC `DecRef` cleanup points.
- [Lambda Expression](../../expressions/lambda.md) — Explains expected-type inference and heap closure capture of local bindings.
- [Type Checking Pass](../../../compilation/pipeline/binder/type_checking.md) — Details definite-assignment flow analysis (`E0272`) and same-scope redeclaration checks (`E0202`).
- [Control-Flow Emitter](../../../compilation/pipeline/emitter/control_flow.md) — Specifies register allocation, `LoadNull` zeroing, `LocalVariableDebugInfo`, and scope cleanup emission.
- [ARC Insertion](../../../compilation/pipeline/emitter/arc_insertion.md) — Details `IncRef` and `DecRef` emission rules for local reference registers.
- [Call Frames](../../../runtime/execution/call_frames.md) — Specifies the 64-bit register windows storing local variable values at runtime.

### Used By / Referenced From
- [Declarations Index](README.md) — Indexes `variable` as the sole declaration construct permitted inside executable blocks.
- [Statements Index](../README.md) — Organizes local variable declarations within the statement hierarchy.
- [Block Statement](../control_flow/block.md) — Manages lexical scope lifetimes and exit cleanup for local variables declared inside blocks.
- [For Loop](../control_flow/for.md) — Uses local variable declarations in loop initializer clauses (`for (int32 index = 0; ...)`).
