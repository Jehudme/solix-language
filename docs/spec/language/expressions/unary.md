# Unary Expressions

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Unary expressions apply single-operand logical, arithmetic, bitwise, or mutating increment/decrement operations before or after an expression, represented in the AST as [`Expression::Unary`](../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs). Prefix unary operators cover logical negation (`!`), arithmetic negation (`-`), unary numeric promotion (`+`), bitwise complement (`~`), and prefix increment/decrement (`++target`, `--target`), while postfix operators cover postfix increment/decrement (`target++`, `target--`).

During parsing in [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), prefix unary operators sit immediately below postfix chaining (`target++`, `.member`, `[]`, `(...)`) and immediately above multiplicative arithmetic (`*`, `/`, `%`). Special parser handling lifts negated minimum signed integer literals (`-2147483648` for `int32` and `-9223372036854775808` for `int64`) directly during numeric literal parsing so writing minimum signed bounds does not overflow `i32::MAX` or `i64::MAX` before unary negation applies. Additionally, prefix and postfix `++`/`--` verify immediately at parse time that the operand is a mutable l-value identifier, member access, or array subscript (`E0107` `InvalidIncrementTarget`).

Semantic type checking in [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs) validates each operator against strict operand types: `!` requires `bool`, `~` requires signed or unsigned integer types (`E0288` `BitwiseOperatorOnNonInteger`), `-` and `+` accept signed/unsigned numeric primitives (rejecting `bool`, `char`, and object references), and `++`/`--` require mutable non-`const` numeric targets ([Const Modifier](../modifiers/const.md)).

> [!NOTE]
> Postfix `target++` and `target--` evaluate `target`, capture its pre-mutation value as the expression result, and store `target +/- 1` back into the variable, field, or array slot; prefix `++target` and `--target` yield the post-mutation value. Consult [Assignment Expressions](assignment.md) and [Statement Execution](../../compilation/pipeline/emitter/bytecode_emitter.md) for register lowering details.

---

## Syntax and Lexical Grammar

Postfix increment and decrement share the high-precedence postfix tier with member access and calls, whereas prefix operators associate right-to-left (`!!flag`, `- -count`).

```ebnf
unary_expr   ::= prefix_op unary_expr
               | "(" type_annotation ")" unary_expr
               | postfix_expr [ "++" | "--" ] ;
prefix_op    ::= "!" | "-" | "+" | "~" | "++" | "--" ;
```

C-style prefix casts `(TargetType)expr` share the prefix precedence slot, letting casts bind tighter than binary operators (`(float64) -count` or `-(float64)count`). Invalid `++` or `--` targets such as `++(a + b)` or `5++` fail during parsing with `E0107` (`InvalidIncrementTarget`).

---

## Contextual Rules, Modifiers, and Type Semantics

Type rules partition unary operators cleanly across boolean, bitwise, arithmetic, and l-value mutating operations. Logical NOT (`!`) accepts strictly `bool` and yields `bool`; Solix does not perform implicit C-style integer truthiness coercion. Bitwise complement (`~`) accepts any signed or unsigned integer (`int8`..`int64`, `uint8`..`uint64`) and preserves the operand's exact integer width, rejecting floating-point, `bool`, `char`, or object types with `E0288` (`BitwiseOperatorOnNonInteger`).

Arithmetic negation (`-`) and unary plus (`+`) preserve the operand's numeric primitive type across signed integers and IEEE floats (`float32`, `float64`); negating a `const` compile-time expression folds at compile time inside constant evaluators. For `++` and `--`, the target must satisfy l-value mutability rules—meaning `const` variables or `const` static fields are rejected just as they are in [Assignment Expressions](assignment.md). Unlike `+` and `==` on user classes, unary operators on non-primitive classes do not implicitly coerce unless explicitly overloaded via [Operator Overloading](../statements/declarations/operator.md).

---

## Ownership, Lowering, and Runtime Behavior

Because unary operators accept only scalar primitives (`bool`, integer widths, `float32`, `float64`), they never allocate heap blocks or modify ARC reference counts. In [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), `-` lowers to typed `NegI64` / `NegF64` opcodes, `!` lowers to `NotBool`, `~` lowers to `BitNot`, and unary `+` is a semantic check emitting the operand unchanged.

For prefix and postfix `++`/`--`, the emitter distinguishes local register targets, static global targets (`GetStatic` + `AddI64Imm` + `SetStatic`), object field targets (`GetField` + increment + `SetField` with receiver evaluated only once), and array index targets (evaluating base array and index once before reading, mutating, and writing back). Integer wrapping or signed overflow semantics mirror two's complement machine register widths inside [VM Execution](../../runtime/execution/interpreter.md).

---

## Verified Examples and Anti-Patterns

The valid example below demonstrates logical negation, bitwise complement, signed negation, and the difference between prefix and postfix increment return values.

```solix
package app.unary_demo;

import solix.io.Console;

public class Main {
    public static int32 main() {
        int32 bit_mask = 0x0F;
        int32 inverted_mask = ~bit_mask;
        bool is_ready = false;
        bool should_wait = !is_ready;

        int32 step_count = 10;
        int32 before_inc = step_count++;
        int32 after_inc = ++step_count;

        if (should_wait && before_inc == 10 && after_inc == 12) {
            Console::println("Inverted=" + inverted_mask + ", Final=" + step_count);
        }
        return 0;
    }
}
```

Applying bitwise complement `~` to a floating-point or boolean value fails static checking with `E0288`, and incrementing a non-lvalue literal fails parsing with `E0107`:

```solix
package app.unary_anti_pattern;

public class Main {
    public static int32 main() {
        float64 ratio = 1.5;
        // Anti-Pattern: bitwise '~' on float64 triggers E0288 (BitwiseOperatorOnNonInteger)
        float64 invalid_bits = ~ratio;
        return cast(invalid_bits, int32);
    }
}
```

---

## References

### Uses / Redirects To
- [Expressions Index](README.md) — Surveys all 21 surface expression forms and precedence tiers.
- [Binary Expressions](binary.md) — Covers arithmetic, bitwise, and logical binary operators at lower precedence.
- [Assignment Expressions](assignment.md) — Defines l-value mutability and `const` target checks shared by `++` and `--`.
- [Bytecode Emitter](../../compilation/pipeline/emitter/bytecode_emitter.md) — Explains unary opcode emission and single-evaluation lowering for `++`/`--`.
- [Parser Errors](../../compilation/diagnostics/parser_errors.md) — Documents `E0107` (`InvalidIncrementTarget`).
- [Binder Errors](../../compilation/diagnostics/binder_errors.md) — Documents `E0288` (`BitwiseOperatorOnNonInteger`).

### Used By / Referenced From
- [Expressions Index](README.md) — Classifies unary operators between postfix and multiplicative precedence tiers.
- [Expression Statement](../statements/expression_statement.md) — Permits `counter++` and `--remaining` as standalone statements.
- [Language Architecture](../../../architecture/language.md) — Summarizes precedence climbing and scalar operator contracts.
