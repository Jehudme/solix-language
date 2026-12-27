# Primitive Type: `float32`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/lexing/lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `float32` primitive is Solix's single-precision IEEE 754 floating-point type (`binary32`), occupying **4 bytes** in packed heap storage and spanning approximately `±3.4028235e38` with ~7 decimal digits of significand precision (24 significand bits, 8 exponent bits, 1 sign bit). It is tailored for memory-dense floating-point workloads such as 3D vector buffers, vertex meshes, audio DSP frames, neural weight tensors, and `float32[]` arrays where halving heap footprint relative to `float64` outweighs double-precision accuracy. Defined by `PrimitiveKind::Float32` in [the Static Type System](../types.md), `float32` is a non-nullable value scalar that passes by value and requires no heap allocation or ARC tracking.

Across compilation, `float32` interacts closely with contextual literal coercion and floating-point promotion rules. During [lexical analysis](../../compilation/pipeline/lexer.md), the keyword `float32` scans as `TokenKind::PrimitiveFloat32`, while fractional or scientific-notation literals (such as `12.5`, `1.5e-3`, `2e10`, or `0.5f`) scan as `Number` tokens. The [parser](../../compilation/pipeline/parser.md) strips underscores and any optional `f`/`F` suffix and stores the parsed value in `LiteralValue::Float(f64)`. In Pass 3 of [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md), standalone floating-point literals default to `float64`, whereas contextual coercion narrows any `LiteralValue::Float`, `LiteralValue::Int`, `LiteralValue::UInt`, or negated literal directly to `float32` whenever a `float32` target type is expected.

> [!NOTE]
> Inside the 64-bit register VM, `float32` values execute inside double-precision `Value::F64` register slots (`RegType::F64` in Cranelift JIT) using `AddF64`, `SubF64`, `MulF64`, `DivF64`, `NegF64`, and `EqF64`–`GteF64`, while class fields and `float32[]` arrays store compact 4-byte IEEE 754 `binary32` bit patterns (`(val as f32).to_bits()`).

Because `Type::is_reference_type()` returns `false`, `float32` incurs zero `IncRef` or `DecRef` ARC overhead and is omitted from GC field-offset tracing. In IEEE 754 execution, `DivF64` produces `±Infinity` or `NaN` rather than trapping with `R0003` (`DivideByZero`), whereas bitwise operators (`&`, `|`, `^`, `~`, `<<`, `>>`) and array indexing/length contexts reject `float32` at compile time.

## Syntax and Lexical Grammar

`float32` is an unconditionally reserved keyword (`TokenKind::PrimitiveFloat32`) registered in `lookup_keyword`, preventing its use as an identifier. In type grammar, `float32` acts as a `base_type` terminal that combines with array brackets (`float32[]`), typed tuples (`tuple<float32, float32>`), generic instantiations (`List<float32>`), function pointer signatures (`float32(*)(float32, float32)`), and `cast`/`sizeof`/`default` built-in expressions.

```ebnf
float32_type     ::= "float32" ;
type_annotation  ::= base_type [ "(*)" "(" [ type_list ] ")" ] { "[]" } ;
base_type        ::= float32_type | other_primitive_kw | qualified_ident [ "<" type_list ">" ] ;
float_literal    ::= dec_digits "." [ dec_digits ] [ exponent ] [ float_suffix ]
                   | dec_digits exponent [ float_suffix ] ;
dec_digits       ::= DEC { DEC | "_" } ;
exponent         ::= ( "e" | "E" ) [ "+" | "-" ] dec_digits ;
float_suffix     ::= "f" | "F" ;
```

During tokenization in [Lexical Grammar](../lexical.md), a `Number` token enters floating-point scanning either when followed by a single `.` (not `..` range/ellipsis, and when `.` is followed by digits, `e`/`E`, or a standalone `f`/`F` suffix) or when followed directly by an exponent (`1e10`). Underscores may appear between digits in the integer, fractional, and exponent segments, while leading, trailing, or consecutive underscores, or an exponent lacking digits (such as `1.0e+`), emit `E0017` (`MalformedNumericLiteral`). A leading zero followed by digits or underscores in the integer part (such as `01.5`) triggers `E0016` (`LeadingZeroIntegerLiteral`). Note that `f`/`F` is a lexical float suffix accepted by the scanner and stripped by `parse_numeric_literal`—it does **not** force a literal's default uncoerced type to `float32`; contextual typing determines whether the `LiteralValue::Float` becomes `float32` or `float64`.

## Contextual Rules, Modifiers, and Type Semantics

`float32` is valid in local variables, `const` bindings, class instance and `static` fields, method and free-function parameters and return types, `switch` discriminants (matching floating-point `case` literals), and generic type parameters. Conversely, `float32` is forbidden in `instanceof` checks (`E0270` `InvalidTypeForInstanceOf`), cannot hold `null`, cannot be used in `throw` (`E0316`) or `catch` (`E0315`), and is invalid as `main`'s return type (`E0243` `MainMethodSignatureInvalid`). Most importantly, `float32` is forbidden as an array allocation length (`new int32[size_f32]` emits `E0250` `ArrayLengthNotInteger`) and as an array subscript index (`arr[idx_f32]` emits `E0251` `IndexExpressionNotInteger`), and applying any bitwise or shift operator (`~`, `&`, `|`, `^`, `<<`, `>>`) to `float32` emits `E0288` (`BitwiseOperatorOnNonInteger`).

Modifier rules follow Solix's value-primitive constraints. Class fields of type `float32` accept one visibility modifier (`public`, `protected`, `private`, or `internal`) optionally combined with `static`, `const`, or `extern`; local `float32` variables accept only `const` (`E0117` rejects visibility modifiers on locals). Attaching `weak` to a `float32` field triggers `E0229` (`InvalidWeakModifier`) in Pass 2 because `weak` applies solely to heap references. Declaring a `const float32` without a constant-expression initializer emits `E0287` (`InvalidExpressionInConstantContext`), and reassigning a `const float32` emits `E0210` (`CannotAssignToConst`). Duplicate or invalid modifiers emit `E0172`, `E0173`, `E0273`–`E0275`, `E0174`, or `E0280`, and reading an uninitialized local `float32` triggers `E0272` (`UninitializedVariableUsed`).

> [!IMPORTANT]
> Only `int8`, `uint8`, `int16`, and `uint16` widen implicitly to `float32`; `int32`, `uint32`, `int64`, `uint64`, and `float64` do **not** widen implicitly to `float32` because 32-bit floats have only 24 significand bits and cannot represent 32-bit/64-bit integers or 64-bit doubles without precision loss.

Coercion rules distinguish untyped literals from typed expressions. Any `LiteralValue::Float`, `LiteralValue::Int`, `LiteralValue::UInt`, or unary `-Literal` coerces contextually to `float32` in variable initializers, assignments, field initializers, default parameters, return statements, array literals, and single-literal binary operations. However, once a literal or expression has already resolved to `float64` (for example, assigning a `float64` variable to a `float32` variable), implicit narrowing is rejected with `E0203` (`TypeMismatch`) and requires `cast(expr, float32)`. On the other hand, `float32` widens implicitly and losslessly to `float64` via `Type::is_widening_convertible_to`. Binary expressions evaluate left to right and promote `float32` + narrower integer to `float32`, or `float32` + `float64` to `float64`; `float32` supports unary `+`, `-`, `++`, `--` and arithmetic `+`, `-`, `*`, `/` as well as relational comparisons (`==`, `!=`, `<`, `<=`, `>`, `>=`), while rejecting logical `!` (`E0203`) and boolean conditions (`E0249`). Note that `BytecodeEmitter::select_binary_opcode` has no floating-point modulo opcode for `float32`/`float64`—remainder `%` is strictly an integer operation (`ModI32`/`ModU32`/`ModI64`/`ModU64`).

## Ownership, Lowering, and Runtime Behavior

Because `Type::is_reference_type()` returns `false` for `PrimitiveKind::Float32`, `float32` values never enter Automatic Reference Counting (`ARC`). The emitter emits no `IncRef` or `DecRef` instructions, `ClassLayout` excludes `float32` field offsets from `reference_field_offsets` and `weak_field_offsets`, and the cycle collector never traces `float32` fields or arrays.

Storage layout for `float32` pairs 4-byte heap packing with 64-bit register execution. In [Object Layout](../../runtime/memory/object_layout.md), a `float32` field has `byte_size() == 4` and `field_type_tag == 9`, advancing field offset by 4 bytes. Both `GetField` (`raw_flags == 18`) and `SetField` (`field_tag == 9`) route through the VM's cold handlers `execute_get_field_slow` and `execute_set_field_slow`, which convert between 32-bit IEEE 754 bits on the heap (`f32::from_bits(read_u32)` / `(val as f32).to_bits()` via `write_u32`) and 64-bit `Value::F64` in VM registers. Similarly, `float32[]` arrays pack **4 bytes per element** (`elem_size = 4`, `elem_type_tag = 9`) and decode via `decode_array_element_slow` (`f32::from_bits(raw_word as u32) as f64`) into `Value::F64`.

> [!WARNING]
> Because `float32` arithmetic executes in `Value::F64` VM registers and rounds to 32-bit precision when written to `float32` fields or `float32[]` array slots, intermediate register chains (`a * b + c`) carry `f64` significand precision until stored into a 4-byte `float32` field or array element.

In [Bytecode Emitter](../../compilation/pipeline/emitter/bytecode_emitter.md), `float32` literals (including integer literals and unsuffixed float literals coerced to `float32` in `float32` arithmetic/assignment contexts) emit `LoadF64` from the constant pool, `sizeof(float32)` emits `LoadI32` with `4`, and `default(float32)` emits `LoadConst` (`0.0`). Mixed-mode binary operations where one operand is integer or a float-compatible literal and the other is `float32` automatically coerce/emit `ConvIToF` as needed before issuing `AddF64`, `SubF64`, `MulF64`, `DivF64`, `ModF64`, `EqF64`, `NeqF64`, `LtF64`, `LteF64`, `GtF64`, or `GteF64`. Explicit `cast(expr, float32)` emits `CastCheck` (`tag = 9`, validating `Value::F64`) when narrowing from `float64`, or `ConvIToF` from integers, while `cast(f32_val, int_type)` emits `ConvFToI` (truncating toward zero in `Value::I64(val_f as i64)`). In [Interpreter Dispatch](../../runtime/execution/interpreter.md) and Cranelift JIT execution (`RegType::F64`), IEEE 754 `DivF64` never traps with `R0003` (`DivideByZero`) on `0.0`—it yields `+Infinity`, `-Infinity`, or `NaN` according to IEEE 754 rules, and `Value::is_truthy` evaluates `NaN` and `0.0` as `false`.

## Verified Examples and Anti-Patterns

The valid example below illustrates contextual `float32` literal coercion (with and without `f` suffix), lossless widening from `uint16` to `float32` and `float32` to `float64`, compact 4-byte `float32[]` array elements, `sizeof(float32)` / `default(float32)`, and explicit `cast(..., int32)`.

```solix
package app.prim_float32;

public class Main {
    public static float32 scale_velocity(float32 base_speed, uint16 factor_step) {
        float32 widened_factor = factor_step;
        return base_speed * widened_factor + 0.5f;
    }

    public static int32 main() {
        const float32 gravity_coeff = 9.81;
        float32 speed = 12.5;
        float32 zero_vel = default(float32);

        float32[] samples = new float32[3];
        samples[0] = gravity_coeff;
        samples[1] = Main::scale_velocity(speed, 2);
        samples[2] = zero_vel;

        float64 double_sample = samples[1];
        int32 width_bytes = sizeof(float32);

        if ((double_sample > 25.0) && (width_bytes == 4)) {
            return cast(samples[1], int32) - 25;
        }
        return 1;
    }
}
```

Here, `9.81`, `12.5`, and `0.5f` all coerce contextually to `float32`, `factor_step` (`uint16`) widens implicitly into `float32`, `samples` packs three 4-byte IEEE 754 elements on `VirtualHeap`, and `samples[1]` widens losslessly to `float64` in `double_sample`.

```solix,compile_fail
// Anti-Pattern: implicit float64/int32 narrowing, bitwise operator, float array index, and weak field
package app.prim_float32_invalid;

public class BadVector {
    // Triggers E0229 (InvalidWeakModifier): value primitives cannot be 'weak'.
    private weak float32 weak_axis = 1.0;

    public static int32 main() {
        // Triggers E0203 (TypeMismatch): float64 variables cannot implicitly narrow to float32.
        float64 double_val = 3.14159;
        float32 narrowed_val = double_val;

        // Triggers E0203 (TypeMismatch): int32 cannot implicitly widen to float32.
        int32 whole_count = 42;
        float32 lossy_float = whole_count;

        // Triggers E0288 (BitwiseOperatorOnNonInteger): bitwise operators require integers.
        float32 masked = narrowed_val & 1.0;

        // Triggers E0251 (IndexExpressionNotInteger): array index must be an integer type.
        int32[] items = [10, 20, 30];
        int32 bad_elem = items[1.5];

        return 0;
    }
}
```

Each invalid usage triggers its exact compiler diagnostic: `weak float32` emits `E0229`, implicit conversions from `float64` or `int32` to `float32` emit `E0203`, `&` on floats emits `E0288`, and indexing with `1.5` emits `E0251`.

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Summarizes `float32` alongside `float64` and the integer primitive families.
- [Static Type System](../types.md) — Defines `float32` widening inputs (`int8`/`uint8`/`int16`/`uint16`) and widening output (`float64`).
- [Lexical Grammar](../lexical.md) — Details floating-point literal syntax, scientific exponents, `f`/`F` suffixes, and `E0016`–`E0017` errors.
- [Explicit Cast Expression](../expressions/cast.md) — Documents `cast(expr, float32)` narrowing and `ConvFToI` integer truncation.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Explains contextual float coercion, `E0288` bitwise checks, and `E0250`–`E0251` index checks.
- [Runtime Value Model](../../runtime/execution/value_model.md) — Explains `Value::F64` register slots and IEEE 754 NaN handling.
- [Object Layout](../../runtime/memory/object_layout.md) — Details 4-byte `binary32` heap packing (`field_type_tag == 9`) in classes and arrays.

### Used By / Referenced From
- [Primitives Index](README.md) — Indexes `float32` as the 4-byte single-precision IEEE 754 primitive.
- [Static Type System](../types.md) — References `float32` in mixed integer-to-float widening rules.
- [Literal Expression](../expressions/literal.md) — Contextualizes `LiteralValue::Float` narrowing from default `float64` to `float32`.
- [Binary Expressions](../expressions/binary.md) — Routes `float32` arithmetic and comparisons to `AddF64`–`DivF64` and `EqF64`–`GteF64`.
