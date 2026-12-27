# Binary Expressions

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), [`crates/solix-runtime/src/vm/fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

Binary expressions combine a left-hand operand, an infix operator, and a right-hand operand to perform arithmetic, string concatenation, bitwise manipulation, bit shifts, relational ordering, equality checks, and short-circuit logical evaluation. Every binary operator belongs to a strict ten-tier left-associative precedence ladder positioned below [Ternary Conditional Expressions](ternary.md) and above [Unary Expressions](unary.md), giving multiplicative operators highest infix binding power and logical `||` lowest binary precedence.

Solix enforces strict operand typing and deterministic left-to-right evaluation across all binary forms to eliminate implicit boolean-to-integer coercion and ambiguous operator precedence. Rather than silently promoting booleans or arbitrary objects, the type checker partitions numeric arithmetic, integer-only bitwise/shift operations, `bool`-typed short-circuit connectives, `string` concatenation via `+`, reference or value equality, and user-defined class [Operator Overloads](../statements/declarations/operator.md) cleanly.

> [!NOTE]
> Prefix and postfix unary operators (`!`, `-`, `+`, `~`, `++`, `--`) are specified in [Unary Expressions](unary.md), while compound mutating operators (`+=`, `-=`, `*=`, `/=`, `%=`) are specified in [Assignment Expressions](assignment.md).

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

All binary tiers associate strictly from **left to right**, so `first - second - third` groups as `(first - second) - third` and `alpha / beta * gamma` groups as `(alpha / beta) * gamma`. Expression nesting is bounded to depth `32`, emitting `E0148` (`ExpressionNestingDepthExceeded`) if exceeded. Relational comparisons share their precedence tier with [`instanceof`](instanceof.md), binding tighter than `==` and `!=`.

Solix defines exactly two shift operators (`<<` and `>>`) with no separate `>>>` token; logical (zero-fill) versus arithmetic (sign-extending) right shift is selected statically from the signedness of the left operand (`uint8`..`uint64` versus `int8`..`int64`). Omitting a right-hand operand triggers `E0103` (`ExpectedExpression`), and placing two expressions adjacent without an operator triggers `E0193` (`MissingOperatorInExpression`).

## Quick-Scan Binary Operator Reference

| Operators | Category | Precedence | Allowed Operands | Result Type | Overloadable / Traps |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `*`, `/`, `%` | Multiplicative | 4 (highest binary) | Numeric primitives or left class with `@op_*`/`@op_/`/`@op_%` | Promoted numeric type or overload return | Overloadable; integer `/`, `%` by zero traps `R0003` |
| `+`, `-` | Additive / Concat | 5 | Numeric primitives; `+` with either side `string`; or left class overload | Promoted numeric type, `string` (`+`), or overload return | Overloadable; `+` concatenates when either side is `string` |
| `<<`, `>>` | Bitwise Shift | 6 | Integer primitives only (`E0288` on non-integer) | Left operand integer type | Not overloadable; negative shift count traps `R0026`; `>>` is arithmetic on signed, logical on unsigned |
| `<`, `<=`, `>`, `>=` | Relational | 7 | Numeric pairs, `char` pairs, or left class overload (`E0248` otherwise) | `bool` or overload return | Overloadable (`@op_<`..`@op_>=`) |
| `==`, `!=` | Equality | 8 | Scalars, `string` (UTF-8 value), matching enums (`E0203` if mismatched), references/`null` (identity), or class overload | `bool` or overload return | Overloadable (bypassed when either side is `null`) |
| `&` | Bitwise AND | 9 | Integer primitives only (`E0288` on non-integer) | Left operand integer type | Not overloadable |
| `^` | Bitwise XOR | 10 | Integer primitives only (`E0288` on non-integer) | Left operand integer type | Not overloadable |
| `\|` | Bitwise OR | 11 | Integer primitives only (`E0288` on non-integer) | Left operand integer type | Not overloadable |
| `&&` | Logical AND | 12 | `bool` operands (short-circuit: skips RHS if LHS is `false`) | `bool` | Not overloadable |
| `\|\|` | Logical OR | 13 (lowest binary) | `bool` operands (short-circuit: skips RHS if LHS is `true`) | `bool` | Not overloadable |

## Contextual Rules, Modifiers, and Type Semantics

Binary expressions are valid in any value-producing context, including initializers, `return` values, call arguments, array indices, loop predicates, and ternary branches. As a standalone statement, however, a pure binary expression (such as `total + bonus;`) fails compilation with `E0324` (`InvalidExpressionStatement`) per [Expression Statement](../statements/expression_statement.md). Inside `const` initializers, both operands must be compile-time constant expressions, and integer `/` or `%` with a constant zero divisor is rejected with `E0287` (`InvalidExpressionInConstantContext`).

Operand evaluation proceeds strictly **left to right**. When one operand is a typed numeric expression and the other is a numeric literal (or unary-negated numeric literal) whose constant value fits within the sibling type's bounds, the literal coerces contextually to the sibling's type (allowing `byte_mask & 0x0F` or `ratio * 2` without explicit casts). For mixed numeric arithmetic, result types promote along the fixed priority order documented in [Static Type System](../types.md): `float64` > `float32` > `int64` > `uint64` > `uint32` > `int32` (with narrower pairs `int8`, `int16`, `uint8`, `uint16` promoting to `int32`).

For `+`, if either operand has type `string`, the expression performs string concatenation and returns `string`, formatting the other operand as text. For user-defined classes on the left operand, arithmetic, equality, and relational operators dispatch to the corresponding `operator` member (`E0220` if an arithmetic operator is undefined on that class), except that `==` and `!=` against `null` always perform direct reference nullability checks without invoking a class operator overload. Comparing two distinct `enum` types with `==` or `!=` emits `E0203` (`TypeMismatch`).

> [!WARNING]
> Integer division and modulo (`/` and `%`) trap deterministically with `R0003` (`DivideByZero`) when the runtime divisor is `0`, and negative bit-shift counts trap with `R0026` (`InvalidOperand`). Non-negative 32-bit shift distances are masked to `0..=31` (`& 31`) and 64-bit shift distances to `0..=63` (`& 63`).

## Observable ARC & Runtime Guarantees

Scalar binary operations operate strictly on unboxed values with zero heap allocation and zero ARC overhead. String concatenation (`+`) allocates a fresh immutable UTF-8 `string` with reference count `1` and deterministically releases any temporary non-borrowed operand references once concatenation completes. Similarly, string/reference equality checks and overloaded class operators deterministically release temporary operand references after evaluation, and short-circuit `&&` / `||` never evaluate—or allocate temporaries for—the right-hand operand when the left-hand result already determines the outcome.

> [!NOTE]
> **Compiler & Runtime Lowering:** Type promotion, sibling literal coercion, and operator overload lookup are implemented in [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md). Bytecode opcode selection, short-circuit branch lowering, and temporary ARC release barriers are detailed in [Bytecode Emitter](../../compilation/pipeline/emitter/bytecode_emitter.md), [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md), the [64-Bit Register VM ISA](../../runtime/execution/isa.md), and [Runtime Trap Codes](../../runtime/errors/runtime_traps.md).

## Verified Examples and Anti-Patterns

The valid program below demonstrates precedence across arithmetic, unsigned (logical) versus signed (arithmetic) right shifts, string concatenation, short-circuit `&&`, and class operator overloading:

```solix,compile_fail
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

In `Main::main`, `unsigned_bits >> 4` performs a logical zero-fill shift because `unsigned_bits` is `uint32`, whereas `signed_negative >> 2` performs an arithmetic sign-extending shift yielding `-8`.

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

---

## References

### Uses / Redirects To
- [Expressions Index](README.md) — Catalogs all 21 expression forms and the complete 15-tier precedence ladder.
- [Unary Expressions](unary.md) — Defines higher-precedence prefix and postfix operators parsed beneath multiplicative binary tiers.
- [Ternary Conditional Expression](ternary.md) — Defines the lower-precedence conditional operator wrapping logical OR expressions.
- [Operator Overloads](../statements/declarations/operator.md) — Specifies class operator overload declarations invoked by binary operators.
- [Static Type System](../types.md) — Defines numeric widening, binary promotion priority, `string` typing, and `bool` semantics.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Documents Pass 3 operand promotion, literal coercion, and operator overload resolution.
- [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md) — Governs temporary reference release across string concatenation and overloaded operators.
- [64-Bit Register VM ISA](../../runtime/execution/isa.md) — Specifies the arithmetic, bitwise, shift, comparison, and branch opcodes.
- [Runtime Trap Codes](../../runtime/errors/runtime_traps.md) — Documents `R0003` (`DivideByZero`) and `R0026` (`InvalidOperand`).

### Used By / Referenced From
- [Expressions Index](README.md) — Indexes binary expressions among Solix's value-producing expression forms.
- [Expression Statement](../statements/expression_statement.md) — Rejects standalone pure binary expressions with `E0324` while allowing side-effecting subexpressions.
- [Assignment Expressions](assignment.md) — Shares arithmetic and string concatenation semantics across compound assignment operators (`+=`, `-=`, `*=`, `/=`, `%=`).
- [Ternary Conditional Expression](ternary.md) — Uses logical OR expressions as its condition predicate.
