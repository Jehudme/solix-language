# Expression Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

An expression statement evaluates a single side-effecting or allocating expression followed by a terminating semicolon (`;`), discarding any produced value while preserving state mutations, object allocations, and invocation effects. In the compiler AST, it is represented by [`ExpressionStatement`](../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs) inside the `Statement::Expression` variant and serves as the primary imperative action form inside functions, methods, constructors, destructors, operator overloads, and lambda bodies.

Solix enforces a deliberate purity gate on standalone expression statements rather than silently ignoring unused computations. During Pass 3 semantic checking, `TypeCheckingVisitor::visit_expression_statement` in [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs) requires every expression statement to perform an observable action—such as invoking a callable, mutating storage via assignment or `++`/`--`, allocating an object or array, executing an inline block expression, or branching via a ternary whose both arms carry side effects—and rejects pure standalone expressions such as uncalled function references, literals, or arithmetic operations with diagnostic `E0324` (`InvalidExpressionStatement`).

> [!NOTE]
> Expression statements delegate subexpression precedence and type rules to the [Expressions Index](../expressions/README.md), while bytecode emission handles value discarding and temporary ARC reference cleanup via [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md).

Mechanically, expression statements flow through every stage of compilation in lockstep with local register allocation and Automatic Reference Counting. When parsing block statements, `ParserState::parse_statement_in_block` falls through to expression-statement parsing only after ruling out control-flow keywords, `const`, illegal nested declarations, and typed variable declarations (`is_declaration_start`). During emission, assignments compile directly with no destination result register (`emit_discarded_expression`), whereas discarded calls, allocations, and block expressions whose semantic type is a reference type immediately emit an `OpCode::DecRef` on the temporary result register before freeing that register for reuse.

## Syntax and Lexical Grammar

```ebnf
expression_stmt ::= expression ";" ;
```

In [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_statement_in_block` parses an `ExpressionStatement` when the current token does not begin a structured statement keyword (`if`, `while`, `do`, `for`, `switch`, `try`, `throw`, `return`, `break`, `continue`, `assert`, `exit`), a `const` declaration, a compound block (`{ ... }`), a forbidden local declaration keyword (`class`, `interface`, `enum`, `package`, `import`, `operator`), or a typed variable declaration detected by `is_declaration_start`. Because `is_declaration_start` performs bounded lookahead across parenthesized tuple types, primitive keywords, and `::`-qualified generic type paths followed by an identifier, expressions such as `total_count += 1;` or `solix::io::Console::println("ok");` resolve unambiguously to `parse_expression()` followed by `consume_semicolon()`.

Notice that Solix does not permit empty semicolon statements (`;`). Encountering a bare `;` inside a block or at file top level immediately raises `E0192` (`UnexpectedSemicolon`). If an expression statement lacks its terminating semicolon, `consume_semicolon()` emits `E0193` (`MissingOperatorInExpression`) whenever the subsequent token satisfies `is_expression_start`—catching adjacent expressions missing an operator or separator—and `E0101` (`ExpectedSemicolon`) otherwise. When a caller omits parentheses on a control-flow keyword typo such as `whle (cond) { ... }`, `parse_statement_in_block` checks identifiers up to length `8` followed by `(...) { ... }` using `levenshtein_distance` (edit distance at most `2` against `while`, `if`, `for`, and `switch`) to emit `E0158` (`UnknownControlFlowKeyword`); standard expression statements terminated by `;` bypass this check completely.

## Contextual Rules, Modifiers, and Type Semantics

Expression statements are permitted exclusively inside executable `BlockStatement` contexts (methods, free functions, constructors, destructors, operator overloads, and block-bodied lambdas) or as the single body statement of `if`, `else`, `while`, `do..while`, and `for` constructs, as well as inside `switch` `case` or `default` clauses after the case label. Placing an expression statement at file top level violates Solix's declaration-only compilation unit rule and causes `parse_top_level_element` to emit `E0195` (`InvalidTopLevelToken`). Placing one directly inside a `class` body fails with `E0128` (`StatementDirectlyInClass`), placing one inside a `switch` body before any `case` or `default` label fails with `E0122` (`StatementBeforeCaseInSwitch`), and prefixing a statement inside a block with visibility or storage modifiers triggers `E0117` (`ModifierOnLocalVariable`) or `E0155` (`ExternInsideFunction` for `extern`). Expression statements themselves accept zero modifiers.

Within Pass 3 (`visit_expression_statement`), `evaluate_expression_type` first resolves and type-checks the inner expression, including operand coercions, overload resolution, and definite-assignment checks (`E0272` for uninitialized local reads). If the expression evaluates to `Type::Error`, validation exits early so upstream type errors do not cascade. Otherwise, `Self::is_valid_statement_expression` enforces that the top-level AST shape of `node.expression` is one of the side-effect-producing forms: `Expression::MethodCall`, `Expression::Assignment`, `Expression::NewInstance`, `Expression::ArrayCreation`, `Expression::Block`, `Expression::Unary` strictly with prefix or postfix `++` or `--`, or `Expression::Ternary` where both `then_branch` and `else_branch` recursively satisfy `is_valid_statement_expression`.

> [!WARNING]
> Standalone pure expressions—such as `count + 1;`, `true;`, `sample_value;`, or referencing a function `compute_total;` without `()`—fail Pass 3 with `E0324` (`InvalidExpressionStatement`). When an uncalled `Identifier` or `MemberAccess` resolves to a `Type::FunctionPointer`, the compiler tailors the `E0324` diagnostic to suggest adding `()`.

Any valid Solix type (`void`, numeric/boolean/character scalars, `string`, arrays, tuples, enums, classes, interfaces, or function pointers) may be produced and discarded by a valid expression statement, and no special coercion is applied to the discarded result. Subexpressions within an expression statement follow Solix's standard left-to-right operand evaluation order: receiver evaluation precedes argument evaluation from left to right on calls, target l-value evaluation precedes right-hand value evaluation on compound or indexed assignments, and ternary conditions evaluate before whichever selected branch executes.

## Ownership, Lowering, and Runtime Behavior

Because an expression statement executes solely for its side effects, the bytecode emitter avoids allocating unnecessary result copies while upholding strict ARC lifetime invariants. During emission pre-analysis, `collect_unsafe_locals_in_expr` in [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) inspects `Statement::Expression` nodes for assignments (`=`) and `++`/`--` mutations targeting local identifiers so downstream register and null-safety passes accurately track mutable local state. Both AST dead-code elimination ([Dead Code Elimination](../../compilation/pipeline/optimizer/dead_code_elimination.md)) and AST inlining traverse `Statement::Expression` nodes when eliminating unreachable code after `return` or `throw` (`E0271`) and when cloning inlined function bodies.

During bytecode generation in [`control_flow.rs`](../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs), `Statement::Expression` branches on whether the inner node is an assignment. An `Expression::Assignment` routes straight to `emit_discarded_expression`, which invokes `emit_assignment(None, ...)` with no destination register so no trailing `Mov` instruction is emitted; the assignment emitter itself inserts `IncRef` on borrowed reference sources and `DecRef` on the overwritten local or field reference slot before storing the new value. All other valid expression statements emit into a temporary register `temp` (or a hinted local register via `resolve_assignment_target_local`) and then check `query_type(expr_stmt.expression.span()).is_reference_type()`: whenever a `MethodCall`, `NewInstance`, `ArrayCreation`, `ArrayLiteral`, `TupleCreation`, `Lambda`, or `Block` produces an owned ARC reference that the statement discards, the emitter immediately emits `OpCode::DecRef` (Format A) on `temp` before releasing the temporary slot via `allocator.free_temp(temp)`. This deterministic release ensures ignored return objects (such as a discarded `string` builder call or `new Task();`) never leak heap blocks across VM frames ([ARC Runtime](../../runtime/memory/arc.md), [Bytecode ISA](../../runtime/execution/isa.md)).

## Verified Examples and Anti-Patterns

The valid example below shows idiomatic expression statements inside a class method: constructor instantiation whose reference is discarded, static scope-resolved method invocation (`::`), compound assignment (`+=`), postfix increment (`++`), and a side-effecting ternary statement where both arms invoke a method.

```solix
package app.expr_stmt_demo;

import solix.io.Console;

public class JobTicket {
    public int32 ticket_id;

    public JobTicket(int32 initial_id) {
        this.ticket_id = initial_id;
    }
}

public class Main {
    public static void log_even() {
        Console::println("even step");
    }

    public static void log_odd() {
        Console::println("odd step");
    }

    public static int32 main() {
        int32 total_runs = 0;
        total_runs += 2;
        total_runs++;

        new JobTicket(total_runs);
        (total_runs % 2 == 0) ? Main::log_even() : Main::log_odd();
        Console::println("done");
        return 0;
    }
}
```

In contrast, the anti-pattern below illustrates constructs rejected at compile time: referencing a callable without parentheses (`E0324`), evaluating a pure binary expression as a statement (`E0324`), writing a bare `;` (`E0192`), or placing an expression statement at file top level (`E0195`).

```solix
// Anti-Pattern: pure expression statements, missing call parens, and top-level placement
package app.expr_stmt_invalid;

import solix.io.Console;

// Console::println("top-level"); // E0195: InvalidTopLevelToken (executable statement at file top level)

public class Main {
    public static void helper_task() {
        Console::println("task");
    }

    public static int32 main() {
        int32 sample_value = 10;
        // Main::helper_task;     // E0324: InvalidExpressionStatement (suggests 'Main::helper_task()')
        // sample_value + 5;      // E0324: InvalidExpressionStatement (expression has no side effects)
        // ;                      // E0192: UnexpectedSemicolon (empty statements are forbidden)
        return sample_value;
    }
}
```

---

## References

### Uses / Redirects To
- [Call Expression](../expressions/call.md) — Specifies method, static, and free-function invocation syntax and argument evaluation used in call statements.
- [Assignment Expression](../expressions/assignment.md) — Specifies simple and compound assignment operators (`=`, `+=`, `-=`, etc.) and target mutability rules.
- [Unary Expression](../expressions/unary.md) — Defines prefix and postfix `++`/`--` mutation semantics accepted as standalone expression statements.
- [Ternary Expression](../expressions/ternary.md) — Details conditional expression evaluation when both branches carry statement-level side effects.
- [Instantiation Expression](../expressions/instantiation.md) — Covers `new ClassName(...)` allocation expressions and immediate `DecRef` release when discarded.
- [Binder Errors](../../compilation/diagnostics/binder_errors.md) — Catalogs `E0324` (`InvalidExpressionStatement`) and related Pass 3 semantic diagnostics.
- [Parser Errors](../../compilation/diagnostics/parser_errors.md) — Catalogs `E0101`, `E0122`, `E0128`, `E0158`, `E0192`, `E0193`, and `E0195`.
- [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md) — Explains emitter `DecRef` insertion for discarded temporary reference values.

### Used By / Referenced From
- [Statements Index](README.md) — Groups expression statements alongside declarations and control-flow statements.
- [Block Statement](control_flow/block.md) — Serves as the lexical container executing sequences of expression and control-flow statements.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Invokes `visit_expression_statement` to enforce side-effect purity (`E0324`).
- [Call Expression](../expressions/call.md) — Evaluates inside statement blocks as discarded expression statements.
- [Assignment Expression](../expressions/assignment.md) — Evaluates inside statement blocks via `emit_discarded_expression`.
- [Unary Expression](../expressions/unary.md) — Evaluates `++` and `--` mutations inside statement blocks.
