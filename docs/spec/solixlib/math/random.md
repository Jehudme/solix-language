# `solix.math` — Random

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/math/Random.slx`](../../../../libraries/solixlib/src/math/Random.slx), [`libraries/solixlib/natives/solixlib_native/src/math_time.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/math_time.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`Random` is a stateful, deterministic pseudo-random number generator (PRNG) in `package solix.math;` backed by a 64-bit SplitMix64 state machine. Each `Random` instance encapsulates a single `private int64 prng_state` field on the ARC-managed heap, allowing multiple independent or identically seeded generators to run concurrently without sharing mutable global state.

All state progression and output transformations—`next_int64`, `next_int32`, `next_float64`, `next_bool`, and `next_bytes`—execute in pure Solix bytecode. Only the parameterless constructor `Random()` crosses into [`__native_solixlib`](../packaging/native_companion.md) via `Random::native_seed()`, which reads the current `SystemTime::now()` nanosecond timestamp from `math_time.rs` (falling back to `0x1234_5678_9ABC_DEF0` if the system clock precedes the Unix epoch).

> [!WARNING]
> `Random` uses SplitMix64 and is **not** a cryptographically secure PRNG (CSPRNG). Do not use `Random` to generate cryptographic keys, tokens, salts, or nonces.

## Constructors and Seeding

`Random` provides a clock-seeded default constructor and an explicit deterministic seed constructor:

```solix
public Random()
public Random(int64 seed_value)
```

`Random()` obtains an `int64` seed from `Random::native_seed()`. Both constructors guard against a zero seed: if the resulting or supplied seed equals `0L`, `this.prng_state` is initialized to `0x853c49e6748fea9bL` instead. Supplying the same non-zero `seed_value` to `Random(int64 seed_value)` guarantees an identical output sequence across runs.

## Integer and Boolean Generation

`Random` advances `this.prng_state` on every draw using SplitMix64 constants (`+ 0x9e3779b97f4a7c15L`, followed by right-shift/XOR/multiply mixing with `0xbf58476d1ce4e5b9L` and `0x94d049bb133111ebL`):

```solix
public int64 next_int64()
public int32 next_int32()
public int32 next_int32(int32 upper_bound)
public int32 next_int32(int32 lower_bound, int32 upper_bound)
public int32 next_int()
public int32 next_int(int32 upper_bound)
public int32 next_int(int32 lower_bound, int32 upper_bound)
public bool next_bool()
```

`next_int64()` returns the full signed 64-bit mixed word. `next_int32()` masks `next_int64()` with `0x7FFFFFFFL`, yielding a non-negative `int32` in `[0, 2147483647]`. `next_int32(int32 upper_bound)` throws [`IllegalArgumentException`](../core/exceptions.md) (`"upper_bound"`, `"Bound must be strictly positive"`) if `upper_bound <= 0`, and otherwise returns `this.next_int32() % upper_bound` in `[0, upper_bound)`.

`next_int32(int32 lower_bound, int32 upper_bound)` throws `IllegalArgumentException` (`"lower_bound"`, `"Minimum bound must be strictly less than maximum bound"`) if `lower_bound >= upper_bound`. When `upper_bound - lower_bound <= 2147483647L`, it delegates to `lower_bound + this.next_int32((int32)range_span)`; for wider `int32` spans, it masks `next_int64()` with `0x7FFFFFFFFFFFFFFFL` and computes `lower_bound + (positive_bits % range_span)`. `next_int()` and its two bounded overloads are compatibility aliases forwarding directly to `next_int32`. `next_bool()` tests the least significant bit of `next_int64()` (`(this.next_int64() & 1L) == 1L`).

## Floating-Point and Byte-Buffer Generation

`Random` provides uniform `[0.0, 1.0)` double-precision draws and byte-array filling:

```solix
public float64 next_float64()
public float64 next_double()
public void next_bytes(int8[] target_buffer)
```

`next_float64()` (and its alias `next_double()`) extracts the upper 53 bits of a 64-bit draw via `(this.next_int64() >> 11) & 0x1FFFFFFFFFFFFFL` and divides by `9007199254740992.0` ($2^{53}$), producing a uniform `float64` in `[0.0, 1.0)`. `next_bytes(int8[] target_buffer)` safely no-ops if `target_buffer` is `null`; otherwise, it fills `target_buffer` 8 bytes at a time from successive `next_int64()` calls in little-endian byte order.

## Usage Example

```solix
package examples.math.random;

import solix.core.String;
import solix.io.Console;
import solix.math.Random;

public class Main {
    public static int32 main() {
        Random generator = new Random(42L);
        int32 roll_value = generator.next_int32(1, 7);
        float64 unit_sample = generator.next_float64();
        bool coin_flip = generator.next_bool();

        int8[] scratch_bytes = new int8[4];
        generator.next_bytes(scratch_bytes);

        Console::write_line("Roll [1, 7): " + String::from_int32(roll_value));
        Console::write_line("Unit float64: " + String::from_float64(unit_sample));
        Console::write_line("Coin flip: " + String::from_bool(coin_flip));
        Console::write_line("Filled bytes: " + String::from_int32(scratch_bytes.length));
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Math Index](README.md) — Parent `solix.math` category overview indexing `Math` and `Random`.
- [Native Companion Library (`__native_solixlib`)](../packaging/native_companion.md) — Documents the `math_time.rs` C-ABI native bridge providing `Random::native_seed()`.
- [`IllegalArgumentException`](../core/exceptions.md) — Documents the exception thrown when `next_int32` bounds are invalid.

### Used By / Referenced From
- [Math Index](README.md) — Parent category index linking to this specification.
