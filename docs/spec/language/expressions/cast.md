# Explicit Cast Expression

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), [`crates/solix-runtime/src/vm/fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

An explicit cast expression (`cast(expression, TargetType)` or `(TargetType)unary_expression`) converts a value from its static source type to an explicit destination type, supporting narrowing numeric conversions (`float64` to `int32`, `int64` to `uint8`), signed/unsigned reinterpretation, explicit numeric widening, dynamic tuple element extraction, and checked nominal class/interface downcasting. Both syntactic spellings lower identically to `Expression::Cast` in the AST.

Solix requires explicit casts for every narrowing or precision-losing conversion—including `int64` or `uint64` to `float64`—and pairs compile-time hierarchy pruning with runtime vtable verification so type safety is never silently subverted. During Pass 3, casting between two unrelated concrete classes fails immediately at compile time (`E0269` `InvalidCastType`), while valid downcasts from a superclass, interface, or untyped `tuple` element emit runtime verification instructions that trap cleanly with `R0006` (`InvalidCast`) if the runtime object's class does not inherit from or implement `TargetType`.

> [!TIP]
> Prefer the canonical `cast(expression, TargetType)` form across Solix codebases because it parses deterministically without parenthesized lookahead ambiguity and explicitly delineates arbitrarily complex operand expressions before the comma.

From parsing through execution, `Expression::Cast` bridges static type-checking and VM conversion primitives. `parse_primary` handles both `cast(expr, TargetType)` and speculative C-style `(Type)expr` syntax; Pass 3 validates class hierarchy relatedness and permits constant-context casts (`is_constant_expression`); [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) lowers float/integer conversions to `OpCode::ConvFToI` or `OpCode::ConvIToF` and lowers width-narrowing, generic, and class/interface casts to `OpCode::CastCheck` executed by [`execute_cast_check`](../../../../crates/solix-runtime/src/vm/fast.rs).

## Syntax and Lexical Grammar

```ebnf
cast_expr ::= "cast" "(" expression "," type_annotation ")"
            | "(" type_annotation ")" unary_expr ;
```

In [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_primary` recognizes both syntactic variants. For the canonical `cast(...)` form, when `Identifier` equals `"cast"` followed immediately by `(`, the parser consumes both tokens, parses the inner `expression`, requires a comma `,` (`E0169` `ExpectedCommaInCast` if missing), verifies `is_type_start` (`E0110` `ExpectedTypeInCast` if invalid), parses `parse_type_annotation()`, and consumes the closing `)` (`E0104`). Note that `cast` is a contextual identifier rather than a reserved keyword only when followed by `(`.

For the C-style `(Type)expr` form, `parse_primary` checks `is_type_start` right after consuming `(`. It snapshots `cursor.position` and `errors.len()` and speculatively attempts to parse `parse_type_annotation()` followed by `)` and a token satisfying `is_expression_start` that is **not** a statement or delimiter boundary (`;`, `)`, `]`, `}`, `,`, `=>`), parsing the operand with `parse_unary()`. That `parse_unary()` bound matches C-style prefix precedence: `(int32)first + second` parses as `(cast(first, int32)) + second`, and `(Target)obj.method()` chains postfix `.method()` before the cast applies. If the speculative lookahead fails—for example on parenthesized identifiers `(total_count)` or tuple expressions `(first, second)`—the parser restores `cursor.position` and `errors` cleanly and falls through to grouping or tuple parsing.

## Contextual Rules, Modifiers, and Type Semantics

Cast expressions are valid in any value-producing context, including variable initializers, method arguments, binary operands, and `const` initializers whenever the inner expression satisfies `is_constant_expression` (for example `const int32 truncated_pi = cast(3.14159, int32);`). Because `Expression::Cast` is never a mutable l-value (`is_lvalue` returns `false`), it cannot appear on the left-hand side of an assignment (`E0106`) or increment/decrement (`E0107`), and because casting performs no observable side effect on its own, a standalone cast statement (`cast(val, int32);`) is rejected in Pass 3 with `E0324` (`InvalidExpressionStatement`).

Inside Pass 3 in [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), `evaluate_expression_type_internal` evaluates `expression` (`src_type`) and resolves `target_type` (`tgt_type`), returning `tgt_type` as the expression's static type. When both `src_type` and `tgt_type` resolve to nominal `Type::Class` types, Pass 3 checks bidirectional subtyping across the Pass 2 class hierarchy: at least one of `check_is_subtype(src_cls, tgt_cls)` (upcast or same class) or `check_is_subtype(tgt_cls, src_cls)` (downcast) must hold. If neither class inherits from the other, Pass 3 emits `E0269` (`InvalidCastType`) in [Binder Errors](../../compilation/diagnostics/binder_errors.md).

Because `Type::Interface` targets can be implemented by subclasses or sibling classes dynamically at runtime, casts involving an interface source or target pass static compilation and defer subtype verification to runtime `CastCheck` against the object's vtable/itable. Likewise, scalar casts—including `float64` to `int32` (truncating toward zero), `int64` to `int8`/`uint8` (wrapping/truncating to target bit width), `uint32` to `int32`, `char` to `int32`, and `int64` to `float64`—are permitted explicitly via `cast`, as are casts extracting typed values out of untyped `tuple` elements or generic parameters. Note that casting a `null` reference to a class or interface type is valid and preserves `null` at runtime without trapping.

> [!WARNING]
> Before relying on a class downcast `cast(base_ref, SubClass)` at runtime, guard the reference with [`instanceof`](instanceof.md) whenever the dynamic subclass is uncertain; an invalid runtime downcast traps immediately with `R0006` (`InvalidCast`), unwinding the call stack unless caught.

## Ownership, Lowering, and Runtime Behavior

In [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), casting preserves ARC reference-counting semantics without leaking or double-freeing objects. Crucially, [`is_borrowed_reference`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) delegates through `Expression::Cast` to its inner `expression`: casting a local variable or field (`cast(base_var, SubClass)`) remains a **borrowed** reference, so assigning the cast result to a new variable emits `OpCode::IncRef`, whereas casting a fresh allocation or call result (`cast(create_node(), SubClass)`) remains an **owned** reference (`rc` already `1`). Scalar numeric casts (`ConvFToI`, `ConvIToF`, and integer/boolean `CastCheck`) produce unboxed `Value` scalars (`Value::I32`, `Value::I64`, `Value::F64`, `Value::Bool`) requiring zero ARC barriers.

Instruction selection in `emitter.rs` splits into four lowering paths based on `expr_type` and `result_type`:

1. **Float-to-`int64` (`ConvFToI`):** Whenever `expr_type` is `float32` or `float64` and `result_type` is `int64`, the emitter emits `OpCode::ConvFToI` (Format A), converting IEEE-754 `f64` in `src` to `Value::I64` in `dst`.
2. **Signed Integer-to-`float64` (`ConvIToF`):** Whenever `expr_type` is `int8`, `int16`, or `int32` and `result_type` is `float64`, the emitter emits `OpCode::ConvIToF` (Format A).
3. **Class and Interface Casts (`CastCheck` with `vtable_id`):** When `result_type` is `Type::Class` or `Type::Interface` with a known positive `vtable_id`, the emitter emits `OpCode::CastCheck` with `flags = 0` and `src2 = vtable_id` (falling back to `OpCode::Mov` if no `vtable_id` entry applies).
4. **Generic and Tagged Scalar Casts (`CastCheck` with `type_tag`):** When `result_type` is an unmonomorphized `GenericParameter` (substituted via enclosing generic context) or any remaining numeric/primitive/string conversion (including `float <-> int8..uint64`, `int <-> int` width/sign changes, `float64 -> float32`, and `char`), the emitter encodes a numeric `type_tag` (`1`=`int8`, `2`=`int16`, `3`=`int32`, `4`=`int64`, `5`=`uint8`, `6`=`uint16`, `7`=`uint32`, `8`=`uint64`, `9`=`float32`, `10`=`float64`, `11`=`bool`, `12`=`char`, `13`=`string`) into `flags` and `src_is_unsigned` (`1` or `0`) into `src2` of `OpCode::CastCheck`.

At runtime in [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs), `execute_cast_check` branches on `tag != 0` versus `tag == 0`. When `tag != 0`, it accepts all numeric scalars (`I32`, `I64`, `F64`) for numeric/`char` tags (`1..=10 | 12`), `Bool` for `11`, and `BlockTag::String` heap reference for `13`, trapping with `R0006` (`InvalidCast`) in [Runtime Trap Codes](../../runtime/errors/runtime_traps.md) on mismatch, and then performs exact two's-complement truncation, zero/sign-extension, or float rounding/conversion. When `tag == 0`, `Value::Null` (address `0`) returns `Ok(Value::Null)` immediately; for any non-null reference, the VM verifies `BlockTag::Object | BlockTag::ObjectPod`, reads the object's `vtable_id` at offset `0`, queries `self.is_instance_of(obj_vtable_id, target_vtable_id)` across [Object VTables & ITables](../../runtime/execution/objects_and_vtables.md), and either returns `Value::Ref(obj_addr)` or traps with `R0006`.

## Verified Examples and Anti-Patterns

The valid example below shows scalar narrowing (`float64` -> `int32` and `int32` -> `uint8`), explicit `int64` to `float64` conversion, C-style `(Target)expr` syntax, and an `instanceof`-guarded class downcast:

```solix
package app.cast_demo;

import solix.io.Console;

public class ShapeBase {
    public virtual int32 area_units() {
        return 0;
    }
}

public class SquareShape extends ShapeBase {
    public int32 side_length;

    public SquareShape(int32 initial_side) {
        this.side_length = initial_side;
    }

    public override int32 area_units() {
        return this.side_length * this.side_length;
    }
}

public class Main {
    public static int32 main() {
        float64 raw_measurement = 19.75;
        int32 truncated_units = cast(raw_measurement, int32);
        uint8 clamped_byte = (uint8)260;

        int64 wide_total = 100000;
        float64 precise_ratio = cast(wide_total, float64) / 4.0;
        Console::println("ratio=" + precise_ratio);

        ShapeBase shape_ref = new SquareShape(truncated_units);
        if (shape_ref instanceof SquareShape) {
            SquareShape square_ref = cast(shape_ref, SquareShape);
            return square_ref.area_units() + clamped_byte;
        }
        return 0;
    }
}
```

In `Main::main`, `cast(raw_measurement, int32)` emits `OpCode::ConvFToI` yielding `19`, `(uint8)260` truncates through `CastCheck` (`tag = 5`) to `4`, `cast(wide_total, float64)` converts `int64` to `float64` via `OpCode::ConvIToF` where implicit widening is disallowed, and `cast(shape_ref, SquareShape)` executes `CastCheck` (`vtable_id`) safely after the `instanceof` guard.

```solix
// Anti-Pattern: illustrates compile-time and runtime cast failures
package app.cast_invalid;

public class AudioStream {
    public int32 sample_rate;
}

public class VideoStream {
    public int32 frame_rate;
}

public class BaseNode {
    public int32 node_id;
}

public class LeafNode extends BaseNode {
    public string label;
}

public class Main {
    public static int32 main() {
        // E0269 (InvalidCastType): AudioStream and VideoStream are unrelated classes
        // AudioStream audio_handle = new AudioStream();
        // VideoStream bad_video = cast(audio_handle, VideoStream);

        // E0169 (ExpectedCommaInCast): cast(expr, Type) requires comma before TargetType
        // int32 missing_comma = cast(3.5 int32);

        // E0110 (ExpectedTypeInCast): missing TargetType after comma
        // int32 missing_type = cast(3.5, 42);

        // E0324 (InvalidExpressionStatement): bare cast expression without side effect
        // cast(3.5, int32);

        // R0006 (InvalidCast): compiles statically (same hierarchy), traps at runtime
        BaseNode plain_base = new BaseNode();
        LeafNode failing_downcast = cast(plain_base, LeafNode);
        return failing_downcast.node_id;
    }
}
```

Uncommenting the commented lines raises `E0269` for cross-hierarchy class casts, `E0169` / `E0110` for malformed `cast(...)` syntax, and `E0324` for a standalone cast statement, while executing `cast(plain_base, LeafNode)` compiles cleanly (since `LeafNode` extends `BaseNode`) and traps at runtime with `R0006` (`InvalidCast`).

---

## References

### Uses / Redirects To
- [Expressions Index](README.md) — Indexes `cast(expr, TargetType)` and `(TargetType)expr` among Solix expressions.
- [Instanceof Expression](instanceof.md) — Provides safe runtime subtype guards before executing class or interface downcasts.
- [Static Type System](../types.md) — Defines implicit widening boundaries versus conversions requiring explicit `cast`.
- [Class Declaration](../statements/declarations/class.md) — Defines single-inheritance hierarchies checked by `E0269` and runtime `CastCheck`.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Implements Pass 3 `E0269` hierarchy validation and `is_constant_expression` checks.
- [Parser Errors](../../compilation/diagnostics/parser_errors.md) — Catalogs `E0110` (`ExpectedTypeInCast`) and `E0169` (`ExpectedCommaInCast`).
- [64-Bit Register VM ISA](../../runtime/execution/isa.md) — Specifies `ConvFToI`, `ConvIToF`, and `CastCheck` opcodes.
- [Object VTables & ITables](../../runtime/execution/objects_and_vtables.md) — Explains `is_instance_of` vtable/itable subtype traversal executed by `CastCheck`.
- [Runtime Trap Codes](../../runtime/errors/runtime_traps.md) — Documents `R0006` (`InvalidCast`) raised when a dynamic cast check fails.

### Used By / Referenced From
- [Expressions Index](README.md) — Indexes explicit cast conversions within the expressions reference.
- [Expression Statement](../statements/expression_statement.md) — Rejects standalone cast statements (`E0324`) because casting produces no side effect.
- [Static Type System](../types.md) — Delegates narrowing numeric conversions and checked downcasts to `cast(...)`.
- [Variables & Types Guide](../../../guide/04_variables_and_types.md) — Demonstrates scalar narrowing and explicit type conversions in tutorials.
