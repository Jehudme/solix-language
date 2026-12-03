# Ternary Conditional Expression

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The ternary conditional expression (`condition ? then_branch : else_branch`) evaluates a strict boolean predicate and yields the value of whichever branch corresponds to the runtime truth value, skipping evaluation of the unselected arm. Represented by `Expression::Ternary` in the AST, it sits immediately above [Assignment Expressions](assignment.md) and below logical-OR (`||`) in Solix's precedence hierarchy, associating right-to-left so chained `cond_a ? val_a : cond_b ? val_b : val_c` ladders compose naturally without extra parentheses.

Solix enforces strict boolean predicates, branch type compatibility, and statement-level side-effect symmetry on ternary expressions so control flow remains unambiguous and type-safe. Unlike C-family languages that allow arbitrary integers or pointers in ternary conditions or silently widen unrelated branch types, Solix requires the predicate to resolve strictly to `bool`, requires the two arms to be mutually assignable, and requires *both* arms to carry valid side effects whenever a ternary is executed as a standalone [Expression Statement](../statements/expression_statement.md).

> [!NOTE]
> For multi-statement conditional branching or blocks containing local variable declarations, use an [`if` / `else` statement](../statements/control_flow/if.md); ternary arms accept expressions only.

Mechanically, the compiler lowers ternary expressions across parsing, Pass 3 type checking, constant-expression eligibility, and conditional jump emission. `parse_ternary` enforces the `:` delimiter (`E0166`) and rejects stray leading `?` tokens (`E0171`); Pass 3 validates the `bool` predicate and branch assignability (`E0203`), and [`emit_ternary`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) emits an `OpCode::JumpIfFalse` guard around `then_branch`, an unconditional `OpCode::Jump` past `else_branch`, and deterministic `OpCode::IncRef` retention when either branch returns a borrowed ARC reference into the result register.

## Syntax and Lexical Grammar

```ebnf
ternary_expr ::= logical_or_expr [ "?" expression ":" ternary_expr ] ;
```

In [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_ternary` first parses the condition via `parse_logical_or()`, giving every [Binary Expression](binary.md) and [Unary Expression](unary.md) higher binding precedence than `? :`. When `TokenKind::OperatorQuestion` is present, the parser consumes it and parses `then_branch` via `parse_expression()`, permitting any valid expression—including nested ternaries or parent-level assignments—between `?` and `:`. Next, `parse_ternary` requires `TokenKind::PunctuationColon` (`:`); omitting `:` aborts with `E0166` (`ExpectedColonInTernary`) in [Parser Errors](../../compilation/diagnostics/parser_errors.md). Finally, `else_branch` parses recursively via `parse_ternary()`, establishing right-associativity for chained conditional expressions while preserving assignment precedence outside the outer ternary (`result = flag ? first : second` parses as `result = (flag ? first : second)`).

At the primary expression level (`parse_primary`), encountering an unexpected leading `TokenKind::OperatorQuestion` without a preceding condition expression emits `E0171` (`UnexpectedQuestionOperator`). Note that inside generic call lookahead (`is_generic_call_lookahead`), `?` is permitted only as a lookahead character and never creates a ternary node; inside expressions, `?` operates exclusively as the ternary conditional delimiter (Solix has no null-coalescing `??` or Elvis `?:` operators).

## Contextual Rules, Modifiers, and Type Semantics

Ternary expressions are valid in every expression position, including variable initializers, `const` initializers (provided `condition`, `then_branch`, and `else_branch` all satisfy `is_constant_expression` without `E0287`), `return` expressions, call arguments, and array indices. Because `Expression::Ternary` is not an l-value (`is_lvalue` returns `false`), a ternary expression cannot appear as the target on the left-hand side of an assignment (`E0106`) or increment/decrement operator (`E0107`). When used directly as a standalone [Expression Statement](../statements/expression_statement.md), `TypeCheckingVisitor::is_valid_statement_expression` permits a ternary statement **only** if both `then_branch` and `else_branch` recursively qualify as side-effect-producing expressions (such as calls, assignments, `new` allocations, or `++`/`--`); if either branch is pure (for instance `is_ready ? Main::run() : 0;`), Pass 3 rejects the statement with `E0324` (`InvalidExpressionStatement`).

During Pass 3 in [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), `evaluate_expression_type_internal` evaluates `condition` first and verifies that `cond_type == Type::Primitive(PrimitiveKind::Bool)` (ignoring `Type::Error` to suppress cascading diagnostics). Any non-boolean predicate—such as `int32`, `string`, or a nullable object reference—triggers `E0203` (`TypeMismatch`, expecting `bool`). The binder then evaluates `then_branch` (`then_type`) and `else_branch` (`else_type`), checking mutual assignability: either `then_type` must be assignable to `else_type` (`then_type.is_assignable_to(&else_type, ...)`) or `else_type` must be assignable to `then_type` (`else_type.is_assignable_to(&then_type, ...)`). If neither direction is assignable, Pass 3 emits `E0203` (`TypeMismatch`).

Notice two important semantic details of Pass 3's ternary typing rule. First, the expression's recorded static result type is `then_type`; if `then_branch` has a more specific subtype or narrower numeric type than `else_branch` (for example `DerivedNode` vs `BaseNode` or `int32` vs `int64`), `then_type` governs the expression's static type, whereas writing the supertype in `then_branch` (or casting `then_branch`) produces the supertype. Second, `evaluate_expression_type_internal` evaluates `then_branch` and `else_branch` without an outer expected target type, so lambda expressions or literals inside ternary branches do not inherit contextual expected types from an enclosing variable declaration (`const` or `let`) unless wrapped in explicit annotations or casts.

At runtime, evaluation is strictly short-circuiting: `condition` always evaluates first; if it evaluates to `true`, only `then_branch` executes and `else_branch` is completely skipped; if it evaluates to `false`, only `else_branch` executes and `then_branch` is completely skipped. Any side effects, method calls, division-by-zero traps (`R0003`), or null-dereference traps (`R0005`) inside the untaken branch never occur.

> [!WARNING]
> Definite-assignment tracking in Pass 3 checks expressions sequentially without splitting conditional initialization paths across ternary arms; relying on `then_branch` or `else_branch` to initialize an uninitialized local variable leaves that variable's initialization state unaltered along subsequent statements unless initialized prior to the ternary.

## Ownership, Lowering, and Runtime Behavior

In [`emit_ternary`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), the bytecode emitter allocates a temporary register `condition_register`, evaluates `condition` into it, emits `OpCode::JumpIfFalse` (Format C) targeting the start of `else_branch`, and immediately frees `condition_register` via `allocator.free_temp` because `condition` is always an unboxed `Value::Bool` scalar requiring zero ARC cleanup. Both `then_branch` and `else_branch` are then emitted directly into the ternary's single destination register `dst`, separated by an unconditional `OpCode::Jump` placed at the end of `then_branch` that jumps past `else_branch`.

ARC ownership invariants are preserved uniformly regardless of which branch executes at runtime. Before emitting the two arms, `emit_ternary` inspects `self.query_type(span).is_reference_type()`. If the ternary yields a reference type (`class`, `interface`, `string`, `array`, `tuple`, or captured closure), the caller expects to receive an **owned** reference (`rc` incremented for `dst`) that can safely outlive the ternary expression and be released later by `DecRef`. Consequently, after emitting `then_branch` into `dst`, if `self.is_borrowed_reference(then_branch)` is true (for example when `then_branch` is an identifier, field access, or array subscript rather than a fresh `new` allocation or method return), the emitter emits `OpCode::IncRef` on `dst`; the exact same `is_borrowed_reference(else_branch)` check emits `OpCode::IncRef` on `dst` along the `else` path. Because `is_direct_eval_safe` explicitly returns `false` for `Expression::Ternary` (due to its internal control-flow jumps), assignments such as `target = cond ? a : b` always evaluate the ternary into a fresh temporary register before running `emit_assignment`'s `DecRef`/`Mov` sequence on `target`.

At the VM level in [Interpreter Dispatch](../../runtime/execution/interpreter.md), `JumpIfFalse` inspects `Value::Bool(flag)` and adjusts `pc` by the signed 32-bit branch offset in a single dispatch step, with zero stack frames pushed and zero heap allocations beyond whatever the selected branch itself constructs.

## Verified Examples and Anti-Patterns

The valid example below exercises simple scalar selection, right-associative chained ternaries, reference-returning ternaries mixing a borrowed local variable and a fresh `new` allocation, and a statement-level ternary whose both arms invoke methods:

```solix
package app.ternary_demo;

import solix.io.Console;

public class LabelBox {
    public string text;

    public LabelBox(string initial_text) {
        this.text = initial_text;
    }
}

public class Main {
    public static void trace_high() {
        Console::println("tier: high");
    }

    public static void trace_standard() {
        Console::println("tier: standard");
    }

    public static int32 main() {
        int32 metric_score = 82;
        string tier_name = metric_score >= 90
            ? "gold"
            : metric_score >= 75
                ? "silver"
                : "bronze";

        LabelBox fallback_box = new LabelBox("default");
        LabelBox chosen_box = (metric_score > 50)
            ? new LabelBox(tier_name)
            : fallback_box;

        (metric_score >= 80) ? Main::trace_high() : Main::trace_standard();
        Console::println(chosen_box.text);
        return metric_score;
    }
}
```

In `Main::main`, the chained `metric_score >= 90 ? ... : metric_score >= 75 ? ... : ...` parses right-associatively. For `chosen_box`, the `then` branch produces an owned `LabelBox` (`rc = 1`) directly into `dst`, whereas the `else` branch borrows `fallback_box` and therefore emits `OpCode::IncRef` on `dst` so both paths leave `chosen_box` owning its reference cleanly when scope cleanup emits `DecRef`.

```solix
// Anti-Pattern: illustrates ternary syntax, predicate, branch-type, and purity errors
package app.ternary_invalid;

public class Main {
    public static void notify_ready() {
        int32 placeholder = 1;
    }

    public static int32 main() {
        int32 raw_flag = 1;
        bool is_ready = true;

        // E0203 (TypeMismatch): condition must be strictly bool, not int32
        // int32 bad_cond = raw_flag ? 10 : 20;

        // E0203 (TypeMismatch): unrelated branch types (string vs int32)
        // string bad_branches = is_ready ? "yes" : 42;

        // E0324 (InvalidExpressionStatement): statement ternary requires side effects in BOTH arms
        // is_ready ? Main::notify_ready() : 0;

        // E0166 (ExpectedColonInTernary): missing ':' separator
        // int32 missing_colon = is_ready ? 10;

        // E0171 (UnexpectedQuestionOperator): stray '?' without condition
        // int32 stray_question = ? 10 : 20;

        return raw_flag;
    }
}
```

Uncommenting any of the five examples surfaces its exact compile-time rejection: `E0203` for non-`bool` predicates or incompatible branch types, `E0324` when only one arm performs a side effect in statement position, `E0166` for a missing `:`, and `E0171` for a misplaced `?`.

---

## References

### Uses / Redirects To
- [Expressions Index](README.md) — Lists all Solix expression forms and situates ternary between logical-OR and assignment precedence.
- [Binary Expressions](binary.md) — Supplies `logical_or_expr` as the highest-precedence subexpression allowed as a ternary predicate.
- [Assignment Expressions](assignment.md) — Occupies the precedence tier directly below ternary and may appear inside the `then` arm.
- [Static Type System](../types.md) — Defines `bool` predicate rules and `Type::is_assignable_to` compatibility checked across ternary branches.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Enforces `E0203` predicate/branch checks and `E0324` statement-level ternary side-effect rules.
- [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md) — Explains `IncRef` emission on borrowed reference branches inside `emit_ternary`.
- [64-Bit Register VM ISA](../../runtime/execution/isa.md) — Documents `JumpIfFalse` and `Jump` Format C branch instructions emitted for ternary control flow.

### Used By / Referenced From
- [Expressions Index](README.md) — Indexes the ternary conditional operator among Solix's expression forms.
- [Expression Statement](../statements/expression_statement.md) — Accepts ternary statements only when both branches carry observable side effects (`E0324`).
- [Assignment Expressions](assignment.md) — Parses `parse_ternary()` as its left-hand target and right-hand base precedence level.
