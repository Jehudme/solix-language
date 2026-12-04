# `solix.math` — Math

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/math/Math.slx`](../../../../libraries/solixlib/src/math/Math.slx), [`libraries/solixlib/natives/solixlib_native/src/math_time.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/math_time.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`Math` is a stateless static utility class in `package solix.math;` providing double-precision mathematical constants, overloaded integer and floating-point bounds operations, transcendental and hyperbolic functions, IEEE-754 rounding helpers, and integer number-theory utilities. Because every member is `public static`, `Math` requires no heap allocation or ARC lifecycle management.

The implementation splits cleanly between pure Solix bytecode and [`__native_solixlib`](../packaging/native_companion.md). All `int32`, `int64`, and `float64` basic bounds (`abs`, `min`, `max`, `clamp`, `sign`, `copy_sign`), variadic `min_all`/`max_all`, angle conversions (`to_radians`, `to_degrees`), and integer algorithms (`gcd`, `lcm`, `factorial`, `is_prime`) execute directly in Solix bytecode. Root, exponential, logarithmic, trigonometric, hyperbolic, and rounding methods delegate via `private static native` into `math_time.rs`, which forwards directly to Rust's `f64` standard-library methods.

> [!NOTE]
> When Cranelift JIT compilation is active, `CallSymbol` targets for `Math::sqrt` with signature `(F64) -> F64` lower directly to Cranelift's native `sqrt` instruction rather than crossing the C-ABI native bridge; see [JIT Codegen](../../runtime/execution/jit/codegen.md).

## Mathematical Constants

`Math` defines five `public static float64` constants:

```solix
public static float64 PI = 3.141592653589793;
public static float64 EULER = 2.718281828459045;
public static float64 E_CONST = 2.718281828459045;
public static float64 TAU = 6.283185307179586;
public static float64 EPSILON = 0.000000000000001;
```

`EULER` and `E_CONST` both hold Euler's number $e$, `TAU` holds $2\pi$, and `EPSILON` holds $10^{-15}$ as a general-purpose floating-point comparison tolerance.

## Basic Arithmetic, Clamping, and Sign Operations

`Math` provides overloaded `abs`, `min`, `max`, `clamp`, `sign`, and `copy_sign` for `int32`, `int64`, and `float64`, plus variadic `min_all` and `max_all` for `int32`:

```solix
public static int32 abs(int32 target_val)
public static int32 min(int32 first_val, int32 second_val)
public static int32 max(int32 first_val, int32 second_val)
public static int32 clamp(int32 target_val, int32 min_val, int32 max_val)
public static int32 sign(int32 target_val)
public static int32 copy_sign(int32 magnitude, int32 sign_source)

public static int64 abs(int64 target_val)
public static int64 min(int64 first_val, int64 second_val)
public static int64 max(int64 first_val, int64 second_val)
public static int64 clamp(int64 target_val, int64 min_val, int64 max_val)
public static int32 sign(int64 target_val)
public static int64 copy_sign(int64 magnitude, int64 sign_source)

public static float64 abs(float64 target_val)
public static float64 min(float64 first_val, float64 second_val)
public static float64 max(float64 first_val, float64 second_val)
public static float64 clamp(float64 target_val, float64 min_val, float64 max_val)
public static int32 sign(float64 target_val)
public static float64 copy_sign(float64 magnitude, float64 sign_source)

public static int32 min_all<args...>(int32 first_val, args...)
public static int32 max_all<args...>(int32 first_val, args...)
```

Every `clamp` overload validates `min_val <= max_val` and throws [`ArgumentOutOfRangeException`](../core/exceptions.md) (`"min_val"`, `"Minimum bound cannot be greater than maximum bound."`) if `min_val > max_val`. All three `sign` overloads return `-1` for negative values, `1` for positive values, and `0` for zero, returning `int32` even for `int64` and `float64` inputs. `copy_sign(magnitude, sign_source)` computes `Math::abs(magnitude)` and negates it when `sign_source < 0`. `min_all` and `max_all` fold over `first_val` and each variadic argument cast to `int32`.

## Exponential, Root, and Logarithmic Functions

Eight `float64` root, power, exponential, and logarithmic functions delegate to `math_time.rs`:

```solix
public static float64 sqrt(float64 input_val)
public static float64 cbrt(float64 input_val)
public static float64 hypot(float64 first_coord, float64 second_coord)
public static float64 pow(float64 base_val, float64 exponent_val)
public static float64 exp(float64 input_val)
public static float64 log(float64 input_val)
public static float64 log10(float64 input_val)
public static float64 log2(float64 input_val)
```

In `math_time.rs`, these map directly to Rust `f64::sqrt`, `f64::cbrt`, `f64::hypot`, `f64::powf`, `f64::exp`, `f64::ln`, `f64::log10`, and `f64::log2`, preserving IEEE-754 `NaN` and infinity semantics.

## Trigonometric, Hyperbolic, and Angle Conversion Functions

Trigonometric and hyperbolic functions operate in radians via `math_time.rs`, paired with two pure-Solix degree/radian conversion helpers:

```solix
public static float64 sin(float64 angle_radians)
public static float64 cos(float64 angle_radians)
public static float64 tan(float64 angle_radians)
public static float64 asin(float64 input_val)
public static float64 acos(float64 input_val)
public static float64 atan(float64 input_val)
public static float64 atan2(float64 y_coord, float64 x_coord)
public static float64 to_radians(float64 degrees_angle)
public static float64 to_degrees(float64 radians_angle)
public static float64 sinh(float64 input_val)
public static float64 cosh(float64 input_val)
public static float64 tanh(float64 input_val)
```

Note the parameter order of `atan2(y_coord, x_coord)`, which matches standard `y.atan2(x)` conventions. `to_radians` multiplies by `Math::PI / 180.0`, and `to_degrees` multiplies by `180.0 / Math::PI`.

## Rounding and Truncation Functions

Four IEEE-754 rounding functions delegate to Rust `f64::floor`, `f64::ceil`, `f64::round` (halfway away from zero), and `f64::trunc` (toward zero):

```solix
public static float64 floor(float64 input_val)
public static float64 ceil(float64 input_val)
public static float64 round(float64 input_val)
public static float64 trunc(float64 input_val)
```

## Integer Combinatorics and Number Theory

`Math` includes four pure-Solix `int64`/`int32` number-theory utilities:

```solix
public static int64 gcd(int64 first_val, int64 second_val)
public static int64 lcm(int64 first_val, int64 second_val)
public static int64 factorial(int32 target_number)
public static bool is_prime(int64 candidate)
```

`gcd` uses the Euclidean algorithm on absolute values, clamping `int64` minimum (`-9223372036854775808L`) to `9223372036854775807L` (`i64::MAX`) to avoid signed negation overflow. `lcm` returns `0L` if either operand is `0L`, throws `ArithmeticException` if either operand is `-9223372036854775808L` or if `(|first_val / gcd_val|) * |second_val|` would overflow `i64::MAX`, and otherwise returns the positive least common multiple.

`factorial(int32 target_number)` throws `ArgumentOutOfRangeException` if `target_number < 0` or `target_number > 20` (since $21!$ exceeds signed 64-bit integer capacity), returning `1L` for `0` and `1`. `is_prime(int64 candidate)` returns `false` for `candidate <= 1L`, `true` for `2L` and `3L`, rejects multiples of `2` and `3`, and tests `6k +/- 1` factors up to `sqrt(candidate)` using `test_factor <= candidate / test_factor` to avoid multiplication overflow.

## Usage Example

```solix
package examples.math.operations;

import solix.core.String;
import solix.io.Console;
import solix.math.Math;

public class Main {
    public static int32 main() {
        float64 hypotenuse = Math::hypot(3.0, 4.0);
        float64 clamped_angle = Math::clamp(Math::to_radians(45.0), 0.0, Math::PI);
        int64 divisor_val = Math::gcd(48L, 18L);
        int64 fact_ten = Math::factorial(10);
        bool prime_check = Math::is_prime(97L);

        Console::write_line("Hypot: " + String::from_float64(hypotenuse));
        Console::write_line("Angle rad: " + String::from_float64(clamped_angle));
        Console::write_line("GCD: " + String::from_int64(divisor_val));
        Console::write_line("10!: " + String::from_int64(fact_ten));
        Console::write_line("97 prime: " + String::from_bool(prime_check));
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Math Index](README.md) — Parent `solix.math` category overview indexing `Math` and `Random`.
- [Native Companion Library (`__native_solixlib`)](../packaging/native_companion.md) — Documents the `math_time.rs` C-ABI native bridge implementing `f64` transcendental and rounding operations.
- [JIT Codegen](../../runtime/execution/jit/codegen.md) — Documents direct Cranelift `sqrt` lowering for `Math::sqrt`.
- [`ArgumentOutOfRangeException`](../core/exceptions.md) — Documents the exception thrown by `Math::clamp` and `Math::factorial` on out-of-range inputs.

### Used By / Referenced From
- [Math Index](README.md) — Parent category index linking to this specification.
