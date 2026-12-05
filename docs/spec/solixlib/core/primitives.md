# `solix.core` — Primitives

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/core/Primitives.slx`](../../../../libraries/solixlib/src/core/Primitives.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

The `Primitives` module in `solix.core` establishes the canonical C-style primitive type aliases (`int`, `long`, `short`, `byte`, `ubyte`, `ushort`, `uint`, `ulong`, `float`, `double`), numeric boundary constants, IEEE-754 floating-point inspection and bit-reinterpretation routines, 32-bit and 64-bit bitwise intrinsics, a generic 64-bit payload hash fallback, and ASCII character classification helpers. Rather than attaching methods directly to unboxed stack primitives, Solix centralizes these operations as `public static` members on the `Primitives` utility class so both user code and higher-level standard library modules can invoke them with zero object allocation overhead.

Because all members of `Primitives` are static constants or static functions operating on unboxed value types (`int32`, `int64`, `float64`, `bool`, `char`)—with the sole exception of `hash_any<T>(T value)`, which casts its generic argument payload to `int64`—calling into `Primitives` does not allocate heap blocks or increment ARC reference counts. The module splits cleanly between pure Solix bytecode and native Rust execution: pure Solix handles ASCII character predicates, case conversion, `highest_one_bit32`, `lowest_one_bit32`, and power-of-two checks, whereas hardware-accelerated bit counting, byte swapping, rotations, unsigned shifts, IEEE-754 special constants, and raw bit-casts delegate via `private static native` into `__native_solixlib` (`string_prim.rs`).

> [!NOTE]
> The native implementations backing `Primitives` are registered in [`string_prim.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/string_prim.rs) under both `Primitives::native_*` and legacy `Int_native_*` / `Double_native_*` symbol variants. See [Native Companion (`__native_solixlib`)](../packaging/native_companion.md) for the FFI registration contract.

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `MIN_INT8`..`MAX_INT64`, `MIN_UINT8`..`MAX_UINT16`, `NaN`, `POSITIVE_INFINITY`, `NEGATIVE_INFINITY`, `MIN_DOUBLE`, `MAX_DOUBLE` | scalar | — | Exact integer bounds and IEEE-754 floating-point sentinel constants. |
| `count_leading_zeros32` / `count_trailing_zeros32` / `bit_count32` / `reverse_bytes32` / `rotate_left32` / `rotate_right32` | `int32` | — | 32-bit unsigned bitwise intrinsics backed by `string_prim.rs`. |
| `highest_one_bit32` / `lowest_one_bit32` / `is_power_of_two32` / `next_power_of_two32` | `int32` / `bool` | — | 32-bit bit-isolation and power-of-two helpers. |
| `count_leading_zeros64` / `count_trailing_zeros64` / `bit_count64` / `reverse_bytes64` / `rotate_left64` / `rotate_right64` / `is_power_of_two64` | `int32` / `int64` / `bool` | — | 64-bit bitwise intrinsics and power-of-two predicate. |
| `is_nan` / `is_infinite` / `is_finite` | `bool` | — | IEEE-754 classification predicates for `float64`. |
| `nan()` / `pos_inf()` / `neg_inf()` / `min_double()` / `max_double()` | `float64` | — | Native IEEE-754 special constant queries. |
| `float_to_raw_bits` / `raw_bits_to_float` / `double_to_raw_bits` / `raw_bits_to_double` | `int32` / `int64` / `float64` | — | Raw IEEE-754 bit-pattern reinterpretation conversions. |
| `hash_any<T>(T value)` | `int32` | — | Generic 64-bit payload hash fallback for non-`IHashable` values. |
| `is_digit` / `is_letter` / `is_whitespace` / `is_upper_case` / `is_lower_case` / `to_upper_case` / `to_lower_case` | `bool` / `char` | — | ASCII character classification and case conversion helpers. |

## Package Aliases and Numeric Constants

At package scope in `solix.core`, `Primitives.slx` defines ten convenience type aliases mapping familiar C-family names onto Solix's fixed-width primitive types: `int` (`int32`), `long` (`int64`), `short` (`int16`), `byte` (`int8`), `ubyte` (`uint8`), `ushort` (`uint16`), `uint` (`uint32`), `ulong` (`uint64`), `float` (`float32`), and `double` (`float64`).

On the `Primitives` class itself, static fields expose exact signed and unsigned integer bounds alongside IEEE-754 `float64` limits. Signed 8-bit bounds are `MIN_INT8` (`-128`) and `MAX_INT8` (`127`), with unsigned counterparts `MIN_UINT8` (`0`) and `MAX_UINT8` (`255`). Signed 16-bit bounds are `MIN_INT16` (`-32768`) and `MAX_INT16` (`32767`), with unsigned counterparts `MIN_UINT16` (`0`) and `MAX_UINT16` (`65535`). For 32-bit signed integers, `MIN_INT32` and `MIN_INT` both hold `-2147483648` (computed as `-2147483647 - 1` to avoid literal negation overflow), while `MAX_INT32` and `MAX_INT` hold `2147483647`. For 64-bit signed integers, `MIN_INT64` holds `-9223372036854775808L` (`-9223372036854775807L - 1L`) and `MAX_INT64` holds `9223372036854775807L`.

Floating-point static constants are initialized at class load time via native queries: `NaN` (`Primitives::nan()`), `POSITIVE_INFINITY` (`Primitives::pos_inf()`), `NEGATIVE_INFINITY` (`Primitives::neg_inf()`), `MIN_DOUBLE` (`Primitives::min_double()`, returning Rust's `f64::MIN_POSITIVE`, the smallest positive normal `float64`), and `MAX_DOUBLE` (`Primitives::max_double()`, returning `f64::MAX`).

## Bitwise 32-Bit and 64-Bit Operations

`Primitives` provides deterministic bit-manipulation routines for both 32-bit (`int32`) and 64-bit (`int64`) integers. The 32-bit group casts the input to `u32` inside Rust so sign bits do not skew bit counts or shifts:

```solix
public static int32 count_leading_zeros32(int32 value)
public static int32 count_trailing_zeros32(int32 value)
public static int32 bit_count32(int32 value)
public static int32 reverse_bytes32(int32 value)
public static int32 rotate_left32(int32 value, int32 distance)
public static int32 rotate_right32(int32 value, int32 distance)
public static int32 highest_one_bit32(int32 value)
public static int32 lowest_one_bit32(int32 value)
public static bool is_power_of_two32(int32 value)
public static int32 next_power_of_two32(int32 value)
```

`count_leading_zeros32`, `count_trailing_zeros32`, `bit_count32`, `reverse_bytes32`, `rotate_left32`, and `rotate_right32` delegate directly to `native_clz`, `native_ctz`, `native_popcount`, `native_bswap`, `native_rotl32`, and `native_rotr32`. `highest_one_bit32` is implemented in pure Solix using a five-step bit-smear followed by `value - Primitives::native_ushr32(value, 1)`, returning `0` when `value` is `0` and isolating the most significant set bit otherwise (including `MIN_INT32` when the sign bit is set). `lowest_one_bit32` computes `value & (-value)`, isolating the least significant `1` bit. `is_power_of_two32` returns `true` strictly for positive values where `(value & (value - 1)) == 0`. `next_power_of_two32` clamps inputs `<= 1` to `1`, clamps inputs `>= 1073741824` (`2^30`) to `1073741824` to prevent signed 32-bit overflow, and rounds intermediate values up to the next power of two.

The 64-bit group mirrors the native intrinsics and power-of-two predicate over `int64` (`u64` in the Rust bridge):

```solix
public static int32 count_leading_zeros64(int64 value)
public static int32 count_trailing_zeros64(int64 value)
public static int32 bit_count64(int64 value)
public static int64 reverse_bytes64(int64 value)
public static int64 rotate_left64(int64 value, int32 distance)
public static int64 rotate_right64(int64 value, int32 distance)
public static bool is_power_of_two64(int64 value)
```

Notice that `count_leading_zeros64`, `count_trailing_zeros64`, and `bit_count64` return `int32` (in the range `0..=64`), and `rotate_left64` / `rotate_right64` take an `int32 distance` parameter.

> [!IMPORTANT]
> `Primitives::native_ushr32` masks its shift amount with `& 31` and `Primitives::native_ushr64` masks with `& 63` in `string_prim.rs`, preventing undefined shift behavior on out-of-range shift counts. Neither `highest_one_bit32` nor any other bitwise helper throws exceptions.

## IEEE-754 Floating-Point Checks and Raw Bit Conversions

`Primitives` exposes predicates, special-value factories, and raw IEEE-754 bit-reinterpretation methods over `float64`:

```solix
public static bool is_nan(float64 value)
public static bool is_infinite(float64 value)
public static bool is_finite(float64 value)
public static float64 nan()
public static float64 pos_inf()
public static float64 neg_inf()
public static float64 min_double()
public static float64 max_double()
public static int32 float_to_raw_bits(float64 value)
public static float64 raw_bits_to_float(int32 bits)
public static int64 double_to_raw_bits(float64 value)
public static float64 raw_bits_to_double(int64 bits)
```

`is_nan` and `is_infinite` delegate to `f64::is_nan` and `f64::is_infinite`, while `is_finite` is pure Solix returning `!native_is_nan(value) && !native_is_infinite(value)`. `nan()`, `pos_inf()`, `neg_inf()`, `min_double()`, and `max_double()` return the IEEE-754 `f64::NAN`, `f64::INFINITY`, `f64::NEG_INFINITY`, `f64::MIN_POSITIVE`, and `f64::MAX` values respectively.

For binary serialization and low-level numeric inspection, `float_to_raw_bits` narrows `float64` to `f32` and returns its 32-bit IEEE-754 representation via `f32::to_bits() as i32`; `raw_bits_to_float` reconstructs `f32::from_bits(bits as u32) as f64`. Similarly, `double_to_raw_bits` and `raw_bits_to_double` convert between `float64` and its exact 64-bit `int64` bit pattern using `f64::to_bits` and `f64::from_bits`.

## Generic Hash Fallback and ASCII Character Utilities

When generic collections or data structures need a hash code for an arbitrary value that does not implement [`IHashable`](interfaces.md), `Primitives::hash_any<T>(T value)` casts `value` to `int64` and passes it to `native_hash_any`. In `string_prim.rs`, `primitives_native_hash_any` extracts the raw 64-bit `SolixCValue` payload and applies a SplitMix64/Murmur finalizer (`>> 30`, `* 0xbf58476d1ce4e5b9`, `>> 27`, `* 0x94d049bb133111eb`, `>> 31`), masking the result with `0x7FFF_FFFF` to guarantee a non-negative `int32` and substituting `1` if the masked hash is `0`.

The character utility methods operate purely in Solix over ASCII ranges without allocation:

```solix
public static bool is_digit(char character)
public static bool is_letter(char character)
public static bool is_whitespace(char character)
public static bool is_upper_case(char character)
public static bool is_lower_case(char character)
public static char to_upper_case(char character)
public static char to_lower_case(char character)
```

`is_digit` checks `'0'..'9'`; `is_letter` checks `'a'..'z'` or `'A'..'Z'`; `is_whitespace` matches `' '`, `'\t'`, `'\n'`, and `'\r'`; `is_upper_case` and `is_lower_case` check `'A'..'Z'` and `'a'..'z'`; and `to_upper_case` / `to_lower_case` shift ASCII letters by `32` while returning all other characters unchanged. Note that [`String::is_blank()`](string.md) and [`String::trim()`](string.md) rely directly on `Primitives::is_whitespace`.

## Usage Example

```solix
package examples.core.primitives;

import solix.core.Primitives;
import solix.core.String;
import solix.io.Console;

public class Main {
    public static int32 main() {
        int32 capacity_request = 19;
        int32 aligned_capacity = Primitives::next_power_of_two32(capacity_request);
        int32 set_bits = Primitives::bit_count32(aligned_capacity);

        float64 sample_value = 42.5;
        int64 raw_bits = Primitives::double_to_raw_bits(sample_value);
        float64 restored_value = Primitives::raw_bits_to_double(raw_bits);

        char lower_letter = 'g';
        char upper_letter = Primitives::to_upper_case(lower_letter);

        Console::println(String::format("Aligned: {}, Set bits: {}, Restored: {}, Upper: {}",
            aligned_capacity, set_bits, restored_value, upper_letter));
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Core Index](README.md) — Parent `solix.core` package overview and type directory.
- [Native Companion (`__native_solixlib`)](../packaging/native_companion.md) — Documents the Rust `cdylib` FFI boundary implementing `Primitives::native_*` callbacks.
- [`interfaces`](interfaces.md) — Defines `IHashable`, which custom reference types implement instead of relying on `Primitives::hash_any<T>`.

### Used By / Referenced From
- [Core Index](README.md) — Indexes `primitives.md` as the foundational numeric and character utility spec.
- [`string`](string.md) — Uses `Primitives::is_whitespace` for `is_blank`, `trim`, `trim_start`, and `trim_end`.
