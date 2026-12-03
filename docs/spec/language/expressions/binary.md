# Binary Expressions

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), [`crates/solix-runtime/src/vm/fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Binary expressions combine a left-hand operand, an infix operator token, and a right-hand operand inside `Expression::Binary` to perform arithmetic, string concatenation, bitwise manipulation, shift, relational ordering, equality, and short-circuit logical evaluation. Every binary operator in Solix participates in a strict eleven-level recursive-descent precedence hierarchy rooted below [Ternary Conditional Expressions](ternary.md) and above [Unary Expressions](unary.md), giving multiplicative operators highest infix binding power and logical `||` lowest binary precedence.

Solix enforces strict operand typing and deterministic evaluation across all binary forms to eliminate implicit boolean-to-integer coercion, lossy 64-bit integer-to-float promotion, and ambiguous operator precedence. Rather than silently promoting booleans or arbitrary class objects, the semantic binder separates numeric arithmetic, integer-only bitwise/shift operations, `bool`-typed short-circuit connectives, `string` concatenation via `+`, reference or value equality, and user-defined class [Operator Overloads](../statements/declarations/operator.md) dispatched through canonical `@op_<sym>` member names.

> [!NOTE]
> Readers examining prefix/postfix unary operators such as `!`, `-`, `~`, `++`, and `--` should consult [Unary Expressions](unary.md), while compound mutating operators (`+=`, `-=`, `*=`, `/=`, `%=`) are specified separately in [Assignment Expressions](assignment.md).

Across compilation and runtime execution, binary expressions flow cleanly from recursive-descent parsing into Pass 3 type checking and register-based bytecode generation. Pass 3 evaluates left-to-right, coerces compatible numeric literals to match a typed sibling operand, widens mixed numeric pairs along the precision ladder toward `float64`, and annotates `node_types`. During emission, [`emit_binary`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) lowers short-circuit logical operators into `JumpIfFalse`/`JumpIfTrue` control-flow branches, lowers string `+` to `__builtin_str_concat`, emits `CallDirect` or `CallExtern` for overloaded class operators, and selects signed, unsigned, or floating-point VM opcodes backed by deterministic divide-by-zero (`R0003`) and negative-shift (`R0026`) traps in the [Virtual Machine Interpreter](../../runtime/execution/interpreter.md).

## Syntax and Lexical Grammar

```ebnf
logical_or_expr     ::= logical_and_expr { "||" logical_and_expr } ;
logical_and_expr    ::= bitwise_or_expr { "&&" bitwise_or_expr } ;
bitwise_or_expr     ::= bitwise_xor_expr { "|" bitwise_xor_expr } ;
bitwise_xor_expr    ::= bitwise_and_expr { "^" bitwise_and_expr } ;
bitwise_and_expr    ::= equality_expr { "&" equality_expr } ;
equality_expr       ::= comparison_expr { ( "==" | "!=" ) comparison_expr } ;
comparison_expr     ::= shift_expr { ( "<" | "<=" | ">" | ">=" ) shift_expr
                                     | "instanceof" type_annotation } ;
shift_expr          ::= term_expr { ( "<<" | ">>" ) term_expr } ;
term_expr           ::= factor_expr { ( "+" | "-" ) factor_expr } ;
factor_expr         ::= unary_expr { ( "*" | "/" | "%" ) unary_expr } ;
```

In [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), each binary precedence tier is implemented as a dedicated left-associative `while` loop (`parse_logical_or` down through `parse_factor`), ensuring chained expressions such as `first - second - third` and `alpha / beta * gamma` associate strictly from left to right. The parser enforces a global recursion guard (`MAXIMUM_EXPRESSION_DEPTH = 32` per `parse_expression` entry) that aborts deeply nested parenthesized or recursive subexpressions with `E0148` (`ExpressionNestingDepthExceeded`) in [Parser Errors](../../compilation/diagnostics/parser_errors.md). Notice that `parse_comparison` shares its precedence tier with [`instanceof`](instanceof.md) so relational comparisons and runtime type tests evaluate at identical binding strength before feeding into `==` and `!=`.

Lexically, Solix recognizes exactly two shift tokens—`<<` (`OperatorShiftLeft`) and `>>` (`OperatorShiftRight`)—and does not define a separate triple-angle unsigned shift token; instead, unsigned right shift semantics are selected statically by the type of the left operand (`uint8`, `uint16`, `uint32`, or `uint64` versus signed integers). Inside generic type arguments and generic call lookahead (`List<Map<string, int32>>`), `TokenCursor` splits `>>` into two sequential `>` tokens on demand, whereas in expression position `>>` always lexes as `OperatorShiftRight`. Omitting a right-hand operand after any binary operator triggers `E0103` (`ExpectedExpression`), while placing two expressions adjacent without an intervening operator triggers `E0193` (`MissingOperatorInExpression`).

## Contextual Rules, Modifiers, and Type Semantics

Binary expressions are valid in any value-producing context, including variable initializers, `const` initializers, `return` statements, call arguments, array indices, loop predicates, and ternary branches. However, Pass 3 enforces strict purity rules when a binary expression appears directly as a standalone statement: `visit_expression_statement` rejects bare binary computations (such as `total + bonus;`) with `E0324` (`InvalidExpressionStatement`) because they produce no observable mutation or call side effect, as specified in [Expression Statement](../statements/expression_statement.md). When a binary expression appears inside a `const` field or constant variable initializer, `is_constant_expression` requires both operands to be constant-foldable and explicitly rejects integer `/` or `%` expressions whose right operand folds to `0` (`E0287` `InvalidExpressionInConstantContext`).

Evaluation order is strictly left-to-right across every binary operator, including both operands of `evaluate_expression_type_internal` during [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md). Immediately after evaluating `left` and `right`, the binder performs bidirectional contextual literal coercion: if one side has a non-literal numeric type and the other side is a numeric literal (or unary-negated numeric literal) whose value fits within the sibling type's bounds according to `is_literal_compatible_with_type`, the literal node's recorded type is rewritten in `node_types` to match the typed sibling. This rule allows idioms such as `byte_mask & 0x0F` or `ratio * 2` to resolve cleanly without forcing explicit casts on constant literals.

Arithmetic operators (`+`, `-`, `*`, `/`, `%`) dispatch across three mutually exclusive semantic rules. First, if the operator is `+` and either operand resolves to `std.string` (spelled `string`, `std.string`, or `std::string`), the expression resolves to `std.string` concatenation regardless of whether the other operand is a string, scalar primitive, or reference object. Second, if both operands are numeric primitives (`is_numeric()`), Pass 3 computes the promoted result type along a fixed precedence hierarchy: `float64` dominates `float32`, which dominates `int64`, which dominates `uint64`, which dominates `uint32`, with all remaining narrower integer pairs (`int8`, `int16`, `int32`, `uint8`, `uint16`) yielding `int32`; non-numeric non-string scalar combinations emit `E0203` (`TypeMismatch`). Third, if the left operand is a user-defined `Type::Class`, Pass 3 searches that class's member symbols for the matching operator overload (`@op_+`, `@op_-`, `@op_*`, `@op_/`, `@op_%`), returning the overload's return type or emitting `E0220` (`InvalidOperatorOverload`) if the class defines no matching operator.

Equality (`==`, `!=`) and relational (`<`, `<=`, `>`, `>=`) operators always produce `bool` for built-in types while supporting operator overloading for classes. On `==` and `!=`, comparing either side against `null` (`Type::Null` or literal `null`) bypasses class operator overloads so reference-identity null checks (`sample_node == null` or `sample_node != null`) always remain valid even when a class overrides `@op_==`. Comparing two distinct `enum` types with `==` or `!=` emits `E0203` (`TypeMismatch`). Relational ordering (`<`, `<=`, `>`, `>=`) checks class operator overloads (`@op_<`, `@op_<=`, `@op_>`, `@op_>=`) first and otherwise accepts pairs of numeric primitives, pairs of `char` values, or unresolved generic parameters, emitting `E0248` (`BinaryOperatorTypeMismatch`) on incompatible types such as `bool < bool` or unrelated classes without overloads.

Bitwise (`&`, `|`, `^`) and shift (`<<`, `>>`) operators accept strictly integer types (`is_integer()`, covering `int8`..`int64` and `uint8`..`uint64`), rejecting floats, booleans, characters, and objects on either operand with `E0288` (`BitwiseOperatorOnNonInteger`) and returning the left operand's type when both succeed. Logical connectives (`&&`, `||`) yield `bool` and execute with strict short-circuit semantics, evaluating the right-hand operand only when the left-hand result does not already determine the boolean outcome.

> [!WARNING]
> Floating-point modulo (`%` on `float32` or `float64`) is accepted by Pass 3 numeric checks, whereas `select_binary_opcode` handles `+`, `-`, `*`, and `/` for floating-point operands; integer division and modulo (`/` and `%`) always trap with `R0003` (`DivideByZero`) at runtime when the divisor evaluates to zero, whereas IEEE-754 floating-point division follows standard float division semantics without trapping.

## Ownership, Lowering, and Runtime Behavior

Scalar binary expressions operate entirely on unboxed 64-bit `Value` slots (`Value::I32`, `Value::I64`, `Value::F64`, `Value::Bool`) inside the active VM `CallFrame`, incurring zero `VirtualHeap` allocations and zero Automatic Reference Counting (`IncRef`/`DecRef`) traffic. When mixing integer and floating-point operands in arithmetic or comparison expressions, [`emit_binary`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) promotes either integer operand register to `Value::F64` via `OpCode::ConvIToF` before emitting `AddF64`, `SubF64`, `MulF64`, `DivF64`, or `EqF64`/`LtF64` comparisons. Integer opcode selection matches the signedness and width of the promoted operand type: `uint64` selects `DivU64`, `ModU64`, `Lshr` (logical zero-fill right shift), and unsigned comparisons (`LtU64`..`GteU64`); `int64` selects `DivI64`, `ModI64`, `Shr` (arithmetic sign-extending right shift), and `LtI64`..`GteI64`; `uint8`/`uint16`/`uint32` select `DivU32`, `ModU32`, `Lshr`, and `LtU32`..`GteU32`; and signed 8/16/32-bit integers select `DivI32`, `ModI32`, `Shr`, and `LtI32`..`GteI32`.

At runtime in [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs), shift instructions validate non-negative shift counts on the right operand and trap with `R0026` (`InvalidOperand`) if a negative shift distance is supplied, masking non-negative 32-bit shift counts with `& 31`. Signed and unsigned integer division/modulo (`DivI32`, `DivI64`, `DivU32`, `DivU64`, `ModI32`, `ModI64`, `ModU32`, `ModU64`) check for a zero divisor and raise `R0003` (`DivideByZero`) defined in [Runtime Trap Codes](../../runtime/errors/runtime_traps.md), which propagates along the VM unwinding table ([Stack Unwinding](../../runtime/memory/unwinding.md)) and cleans up live frame references deterministically.

Reference-typed binary operations—specifically `string` concatenation, string equality, reference equality, and class operator overloads—uphold strict ARC ownership barriers via [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md). String concatenation (`+`) allocates a two-slot register window, emits `CallSymbol` targeting `__builtin_str_concat` to produce a fresh heap-allocated `BlockTag::String` (`rc = 1`) in `dst`, and immediately emits `OpCode::DecRef` on either evaluated operand register that produced a non-borrowed temporary reference (such as an intermediate concatenation result or method return) before freeing the window. String equality (`==`, `!=`) emits `OpCode::EqString` or `OpCode::NeqString` for structural UTF-8 content comparison, whereas non-string class/interface/array equality without overloads emits `OpCode::EqRef` or `OpCode::NeqRef` for heap address identity, followed by `DecRef` on any temporary non-borrowed operand references. Overloaded class operators emit `CallDirect` (or `CallExtern` for imported package classes) passing `(left, right)` as `(this, rhs)` and releasing non-borrowed operand temporaries upon return.

Short-circuit logical operators (`&&`, `||`) bypass binary opcode emission completely. `&&` evaluates `left` directly into `dst`, emits `OpCode::JumpIfFalse` patching its forward jump offset to skip `right` when `left` is `false`, and otherwise evaluates `right` into `dst`; `||` mirrors this layout with `OpCode::JumpIfTrue`. Because `right` is skipped whenever `left` short-circuits, any allocations, method calls, or reference-counted temporaries inside `right` execute conditionally only on the taken path, while constant-time arithmetic and comparison hot paths remain eligible for lowering by the [Cranelift JIT Codegen](../../runtime/execution/jit/codegen.md).

## Verified Examples and Anti-Patterns

The valid program below demonstrates precedence across arithmetic, unsigned versus signed right shifts, bitwise masking, string concatenation, short-circuit `&&`, and class operator overloading (`@op_+`):

```solix
package app.binary_demo;

import solix.io.Console;

public class Vector2D {
    public int32 horizontal;
    public int32 vertical;

    public Vector2D(int32 initial_horizontal, int32 initial_vertical) {
        this.horizontal = initial_horizontal;
        this.vertical = initial_vertical;
    }

    public operator +(Vector2D other_vector): Vector2D {
        return new Vector2D(
            this.horizontal + other_vector.horizontal,
            this.vertical + other_vector.vertical
        );
    }
}

public class Main {
    public static int32 main() {
        uint32 unsigned_bits = 0x80000010;
        uint32 logical_shifted = unsigned_bits >> 4;
        int32 signed_negative = -32;
        int32 arithmetic_shifted = signed_negative >> 2;

        bool flag_active = (logical_shifted > 0) && (arithmetic_shifted == -8);
        Vector2D combined_pos = new Vector2D(3, 4) + new Vector2D(5, 6);
        string report_line = "sum_x=" + combined_pos.horizontal + ", ok=" + flag_active;
        Console::println(report_line);

        return combined_pos.horizontal + combined_pos.vertical;
    }
}
```

In `Main::main`, `unsigned_bits >> 4` emits `OpCode::Lshr` to shift zeros into the high bits, whereas `signed_negative >> 2` emits `OpCode::Shr` to preserve the sign bit (`-8`). The `+` operator on `Vector2D` resolves to `Vector2D::@op_+` via `CallDirect`, and `"sum_x=" + combined_pos.horizontal` invokes `__builtin_str_concat` to format the string result.

```solix
// Anti-Pattern: illustrates compile-time binary diagnostics and runtime division trap
package app.binary_invalid;

public class PlainBox {
    public int32 payload;
}

public class Main {
    public static int32 main() {
        int32 sample_value = 10;
        float64 ratio_value = 2.5;

        // E0324 (InvalidExpressionStatement): standalone pure binary expressions are forbidden
        // sample_value + 5;

        // E0288 (BitwiseOperatorOnNonInteger): bitwise and shift operators require integer operands
        // float64 bad_mask = ratio_value & 1;

        // E0248 (BinaryOperatorTypeMismatch): ordering requires numeric/char types or operator overload
        // bool bad_order = true < false;

        // E0220 (InvalidOperatorOverload): PlainBox does not declare operator '+'
        // PlainBox merged_box = new PlainBox() + new PlainBox();

        // R0003 (DivideByZero): compiles if divisor is non-constant, traps at runtime
        int32 zero_divisor = 0;
        int32 unused_quotient = sample_value / zero_divisor;
        return unused_quotient;
    }
}
```

Uncommenting the diagnostic lines exposes four distinct Pass 3 rejections (`E0324`, `E0288`, `E0248`, `E0220`), while executing the division by `zero_divisor` triggers `R0003` inside `div_i32_cold` at runtime.

---

## References

### Uses / Redirects To
- [Expressions Index](README.md) — Catalogs all expression forms and precedence relationships across the Solix language.
- [Unary Expressions](unary.md) — Defines higher-precedence prefix and postfix operators parsed beneath multiplicative binary tiers.
- [Ternary Conditional Expression](ternary.md) — Defines the lower-precedence conditional operator wrapping `logical_or_expr`.
- [Operator Overloads](../statements/declarations/operator.md) — Specifies class `@op_<sym>` declarations invoked by overloaded binary operators.
- [Static Type System](../types.md) — Defines numeric widening rules, `string` class identity, and `bool` typing enforced on binary operands.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Implements Pass 3 operand promotion, literal coercion, and operator overload resolution.
- [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md) — Governs `DecRef` release on temporary `string` and class-operator operand registers.
- [64-Bit Register VM ISA](../../runtime/execution/isa.md) — Specifies the arithmetic, bitwise, shift, comparison, and branch opcodes emitted by `emit_binary`.
- [Runtime Trap Codes](../../runtime/errors/runtime_traps.md) — Documents `R0003` (`DivideByZero`) and `R0026` (`InvalidOperand`) raised by integer division and negative shifts.

### Used By / Referenced From
- [Expressions Index](README.md) — Indexes binary expressions among Solix's value-producing expression forms.
- [Expression Statement](../statements/expression_statement.md) — Rejects standalone pure binary expressions with `E0324` while allowing side-effecting subexpressions inside assignments and calls.
- [Assignment Expressions](assignment.md) — Shares arithmetic and string concatenation semantics across compound assignment operators (`+=`, `-=`, `*=`, `/=`, `%=`).
- [Ternary Conditional Expression](ternary.md) — Uses `logical_or_expr` as its condition predicate expression.
