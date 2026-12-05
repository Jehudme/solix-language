# Switch Statement

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `switch` statement dispatches execution across multiple `case` arms and an optional `default` fallback based on the value or runtime type of a single evaluated `discriminant` expression. Represented in the AST by [`SwitchStatement`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs) and [`CaseClause`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs), Solix's `switch` generalizes traditional scalar branching to support integer, floating-point, `bool`, `char`, `string`, `null`, [Enum Declaration](../declarations/enum.md) variants, structural [Tuple](../../primitives/tuple.md) patterns, `instanceof` type patterns, and user-defined classes implementing `operator ==` or `operator !=`.

Unlike C-style switches that fall through implicitly from one populated `case` into the next when `break;` is omitted, Solix guarantees **automatic non-fallthrough** for every non-empty `case` clause: once a non-empty `case` completes its statement list, the emitter inserts an unconditional exit jump past the end of the `switch`. At the same time, Solix supports grouped case labels (`case A: case B: ...`) by routing empty `case` clauses directly into the next non-empty `case` body or `default` fallback, while permitting optional `break;` statements for early exit or familiar C-style readability.

> [!IMPORTANT]
> Switching over an `enum` discriminant without a `default:` clause enforces compile-time variant exhaustiveness (`E0322` `InexhaustiveEnumSwitch`), and switching over a non-`string` class value without `instanceof` or `null` patterns requires `operator ==` or `operator !=` (`E0292` `SwitchClassMissingEqualityOperator`).

Across compilation, `switch` coordinates tightly across parser, binder, and emitter phases. In [`parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_switch_statement` enforces structural delimiters (`E0142`, `E0183`, `E0167`), rejects duplicate `default:` clauses (`E0184`) and statements preceding any label (`E0122`), and validates syntactic case-label forms (`E0121`). In [`pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), `visit_switch_statement` catches duplicate constants (`E0294`), non-constant primitive case identifiers (`E0225`), invalid `instanceof` target types (`E0295`), tuple arity mismatches (`E0296`), incompatible case types (`E0293`), and inexhaustive enum switches (`E0322`). During emission in [`emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs), the discriminant evaluates once into a temporary register and lowers into sequential typed comparisons, vtable `Instanceof` or `TupleInstanceof` checks, `LoopContext` break patching, and automatic branch-exit jumps.

## Syntax and Lexical Grammar

```ebnf
switch_stmt    ::= "switch" "(" expression ")" "{" { case_clause } [ default_clause ] "}" ;
case_clause    ::= "case" ( "instanceof" type_annotation | expression ) ":" { statement_in_block } ;
default_clause ::= "default" ":" { statement_in_block } ;
```

In [`parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `ParserState::parse_switch_statement` consumes `KeywordSwitch` and checks for `(` (`PunctuationOpenParen`), recording `E0142` (`MalformedSwitch`) if missing before continuing to parse the discriminant expression and requiring `)` (`E0104` `ExpectedClosingDelimiter`). It then mandates `{` (`E0183` `ExpectedSwitchBrace`) to open the switch body. Inside `{ ... }`, any statement encountered before the first `case` or `default` label triggers `E0122` (`StatementBeforeCaseInSwitch`), and encountering more than one `default:` clause aborts with `E0184` (`DuplicateDefaultInSwitch`). Every `case` and `default` label must terminate with `:` (`E0167` `ExpectedColonInCase`).

For each `case` label, the parser checks first for `KeywordInstanceof` (`case instanceof Type:`), constructing an internal `Expression::Instanceof` wrapping the discriminant expression and parsed `TypeAnnotation`. Otherwise, it parses a general expression and requires its top-level AST form to be a syntactic constant or pattern: `Literal`, `MemberAccess` (such as `Status::Active`), `Identifier`, `TupleCreation`, `Instanceof`, or unary `+`/`-` applied directly to a `Literal` (such as `case -1:`). Any other expression—such as `case a + b:` or a function call—immediately records `E0121` (`CaseLabelNotConstant`).

Each `case` or `default` body collects zero or more statements via `parse_statement_in_block()` until the next `case`, `default`, or closing `}`. Because a `case` arm is a flat sequence of statements rather than a `BlockStatement`, local variables declared directly inside one `case` share the enclosing block's scope unless wrapped in an explicit `{ ... }` [Block Statement](block.md). Notice also that although the parser places `default:` statements into `default_case: Option<Vec<Statement>>` regardless of position, `emit_switch_statement` always emits all explicit `cases` first and emits `default_case` at the tail—meaning `default:` always acts as the fallback after every `case` has been tested.

## Contextual Rules, Modifiers, and Type Semantics

`SwitchStatement` is valid in any executable block or control-flow body and accepts zero modifiers (`E0117`, `E0155`). During Pass 3 (`visit_switch_statement`), the binder increments `switch_depth` so [Break Statement](break.md) (`break;`) binds to the `switch` without triggering `E0316`, whereas [Continue Statement](continue.md) (`continue;`) skips past the `switch` toward any enclosing loop (or emits `E0317` if no enclosing loop exists).

Pass 3 executes five semantic validation passes across `node.cases` and `node.default_case`:

First, duplicate case detection trims the source slice of each `case_value` (falling back to literal formatting) and inserts it into `seen_cases`, reporting `E0294` (`DuplicateSwitchCaseConstant`) if two `case` labels have identical textual representations. Second, `case instanceof <Type>` resolves `target_type` and verifies that it denotes a nominal `Type::Class`, `Type::Interface`, or `Type::Tuple`; targeting primitives (`int32`, `bool`, `void`) or unresolved non-nominal forms emits `E0295` (`InvalidSwitchPatternTarget`). Third, tuple patterns `case (elem1, elem2, ...)` require `discriminant_type` to be `Type::Tuple`, emit `E0296` (`TupleArityMismatchInCase`) when element counts differ, and emit `E0293` (`IncompatibleSwitchCaseType`) when any pattern element is neither mutually assignable with nor both-integer-compatible against the corresponding tuple slot. Fourth, `case null:` checks that `discriminant_type` is a reference-capable type (`Class`, `Interface`, `Tuple`, `Array`, or `is_reference_type()`), emitting `E0293` on scalar primitives or enums.

Fifth, all remaining scalar, enum, string, and class `case` values undergo constantness and compatibility checking. When `discriminant_type` is numeric (`is_integer()` or `is_floating_point()`) or `bool`, passing a bare `Expression::Identifier` (such as a local variable) emits `E0225` (`NonConstantCaseValue`). When `discriminant_type` is a `Type::Class` other than `string`/`std::string`/`std.string`, `class_implements_equality_operator` verifies that the class declares `@op_==` (`operator ==`) or `@op_!=` (`operator !=`), emitting `E0292` (`SwitchClassMissingEqualityOperator`) otherwise ([Operator Declaration](../declarations/operator.md)). Each `case_type` must then match `discriminant_type` via integer-pair compatibility, floating-point-pair compatibility, or bidirectional assignability (`E0293`). Finally, if `discriminant_type` is `Type::Enum` and `default_case` is `None`, Pass 3 collects resolved member `SymbolId`s across `cases` and emits `E0322` (`InexhaustiveEnumSwitch`) unless every declared variant is covered.

> [!WARNING]
> Definite-assignment (`initialized_locals`) and definite-return (`statement_definitely_returns`) analyses require exhaustiveness. A `switch` satisfies `block_definitely_returns` for `E0212` (`MissingReturn`) **only** when `default_case` is present and every non-empty `case` (plus `default`) definitely terminates via `return`, `throw`, or `exit`—empty grouped `case` labels inherit the return status of the next non-empty `case` or `default`. Similarly, post-`switch` `initialized_locals` merges branch initializations only when the `switch` has `default:` or exhaustively covers an `enum` without a trailing empty `case`.

## Ownership, Lowering, and Runtime Behavior

In [`emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs), `emit_switch_statement` evaluates `switch_stmt.discriminant` once into `reg_discriminant` and pushes `LoopContext { is_switch: true, scope_depth, finally_depth, ... }` onto `loop_stack`. It then iterates through `cases`, emitting a typed predicate test and `OpCode::JumpIfFalse` to the next `case` on mismatch: `OpCode::TupleInstanceof` per slot for `case instanceof Tuple<...>`, `OpCode::Instanceof` with the target class `vtable_id` for `case instanceof ClassOrInterface`, `OpCode::GetTuple` plus per-element equality (`EqString`, `EqI64`, `EqF64`, `EqBool`, `EqI32`) for tuple patterns, `CallDirect` to `@op_==` (or `@op_!=` inverted with `OpCode::Not`, falling back to `EqRef` if unresolved) for non-string classes, and `EqString`, `EqI64`, `EqF64`, `EqBool`, `EqRef` (for `null`), or `EqI32` for scalar and string discriminants.

When a `case` clause has an empty statement list (`case A: case B:`), the emitter emits an unconditional forward `OpCode::Jump` recorded in `pending_body_jumps` rather than an exit jump; as soon as a non-empty `case` (or `default_case`) begins, all `pending_body_jumps` are backpatched to `body_start_pc` so grouped labels share the exact same body code without duplicating instructions. After emitting a non-empty `case`'s statements, `emit_switch_statement` appends an automatic `OpCode::Jump` recorded in `case_exit_patches`, guaranteeing non-fallthrough exit to `exit_pc`. Explicit `break;` statements inside any `case` additionally emit inner `finally` blocks (`emit_active_finally_blocks_up_to`) and `OpCode::DecRef` for reference variables allocated inside nested blocks (`scopes_allocated_from`) before jumping to `exit_pc`. After emitting `default_case` (if present), the emitter patches all `case_exit_patches` and `break_patches` to `exit_pc` and frees `reg_discriminant`.

## Verified Examples and Anti-Patterns

The valid example below illustrates exhaustive enum switching with grouped empty `case` labels (establishing definite assignment of `state_label` without `default:`), a `switch` over a `tuple` discriminant with structural matching, and a `case instanceof` type-pattern dispatch with automatic non-fallthrough.

```solix
package app.switch_demo;

import solix.io.Console;

public enum TaskState {
    Queued,
    Running,
    Succeeded,
    Failed
}

public class Shape {}

public class Circle extends Shape {
    public int32 radius;
    public Circle(int32 initial_radius) {
        this.radius = initial_radius;
    }
}

public class Square extends Shape {
    public int32 side;
    public Square(int32 initial_side) {
        this.side = initial_side;
    }
}

public class Main {
    public static string describe_state(TaskState state_value) {
        string state_label;
        switch (state_value) {
            case TaskState::Queued:
            case TaskState::Running:
                state_label = "active";
            case TaskState::Succeeded:
                state_label = "complete";
            case TaskState::Failed:
                state_label = "error";
        }
        return state_label;
    }

    public static int32 route_pair(tuple<int32, string> packet_pair) {
        switch (packet_pair) {
            case (200, "ok"):
                return 0;
            case (404, "missing"):
                return 1;
            default:
                return 2;
        }
    }

    public static string classify_shape(Shape target_shape) {
        switch (target_shape) {
            case instanceof Circle:
                return "circle";
            case instanceof Square:
                return "square";
            default:
                return "shape";
        }
    }

    public static int32 main() {
        Console::println(Main::describe_state(TaskState::Queued));
        int32 exit_status = Main::route_pair((200, "ok"));
        Shape sample_shape = new Circle(10);
        Console::println("route=" + exit_status.to_string() + " kind=" + Main::classify_shape(sample_shape));
        return 0;
    }
}
```

The anti-pattern below demonstrates errors enforced on invalid `switch` constructs: omitting `default:` on an incomplete `enum` switch (`E0322`), duplicating a `case` constant (`E0294`), passing a non-constant local variable as a `case` label (`E0225`), and switching on a custom class lacking `operator ==` or `operator !=` (`E0292`).

```solix
// Anti-Pattern: inexhaustive enum switch, duplicate case, variable case, and missing operator ==
package app.switch_invalid;

public enum ModeKind {
    Fast,
    Safe,
    Debug
}

public class CustomBox {
    public int32 box_id;
    public CustomBox(int32 initial_id) {
        this.box_id = initial_id;
    }
}

public class Main {
    public static int32 main() {
        ModeKind current_mode = ModeKind::Fast;
        // switch (current_mode) {         // E0322: InexhaustiveEnumSwitch (Debug not covered)
        //     case ModeKind::Fast:
        //         break;
        //     case ModeKind::Safe:
        //         break;
        // }

        int32 target_code = 10;
        int32 candidate_code = 10;
        switch (target_code) {
            case 10:
                break;
            // case 10:                    // E0294: DuplicateSwitchCaseConstant
            //     break;
            // case candidate_code:        // E0225: NonConstantCaseValue
            //     break;
            default:
                break;
        }

        CustomBox first_box = new CustomBox(1);
        CustomBox second_box = new CustomBox(1);
        // switch (first_box) {            // E0292: SwitchClassMissingEqualityOperator
        //     case second_box:
        //         break;
        //     default:
        //         break;
        // }
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Enum Declaration](../declarations/enum.md) — Defines enum variants used as `case` constants and checked for `E0322` exhaustiveness.
- [Tuple Primitive](../../primitives/tuple.md) — Specifies structural tuple `case (a, b):` matching (`E0296`) and `TupleInstanceof` slot inspection.
- [Instanceof Expression](../../expressions/instanceof.md) — Defines runtime vtable and tuple subtype checks invoked by `case instanceof <Type>:`.
- [Operator Declaration](../declarations/operator.md) — Specifies `operator ==` and `operator !=` required for value-based class `switch` dispatch (`E0292`).
- [Break Statement](break.md) — Documents early switch exit, `LoopContext` patching, and inner block ARC cleanup.
- [Parser Errors](../../../compilation/diagnostics/parser_errors.md) — Catalogs `E0104`, `E0121`, `E0122`, `E0142`, `E0167`, `E0183`, and `E0184`.
- [Binder Errors](../../../compilation/diagnostics/binder_errors.md) — Catalogs `E0225`, `E0292`, `E0293`, `E0294`, `E0295`, `E0296`, and `E0322`.
- [Control Flow Emitter](../../../compilation/pipeline/emitter/control_flow.md) — Details comparison opcode selection, grouped empty-label patching, and automatic exit jumps.

### Used By / Referenced From
- [Control Flow Index](README.md) — Indexes `SwitchStatement` among Solix's multi-way branching statements.
- [Tuple Primitive](../../primitives/tuple.md) — Cross-references tuple `case` pattern matching and `E0296` diagnostics.
- [String Primitive](../../primitives/string.md) — Documents `OpCode::EqString` comparison bypass for `string` switch discriminants.
- [Control Flow Guide](../../../../guide/05_control_flow.md) — Introduces basic `switch` syntax in user-facing examples.
