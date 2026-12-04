# Mathematics & PRNG Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/math/`](../../../../libraries/solixlib/src/math/), [`libraries/solixlib/natives/solixlib_native/src/math_time.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/math_time.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix.math` package supplies IEEE-754 floating-point transcendental functions, integer arithmetic and number-theory utilities, mathematical constants, and a deterministic pseudo-random number generator (PRNG) for Solix programs. It is organized into two classes: [`Math`](math.md), a stateless static utility class covering arithmetic, bounds, roots, logarithms, trigonometry, rounding, and integer combinatorics, and [`Random`](random.md), an instantiable SplitMix64 generator supporting both clock-seeded and explicitly seeded reproducible sequences.

Integer bounds, variadic `min_all`/`max_all`, `gcd`, `lcm`, `factorial`, `is_prime`, angle unit conversions, and the entire SplitMix64 mixing pipeline execute in pure Solix bytecode. Transcendental, root, hyperbolic, and IEEE-754 rounding functions in `Math`, along with default nanosecond wall-clock seeding in `Random`, delegate via `private static native` into `math_time.rs` inside [`__native_solixlib`](../packaging/native_companion.md).

> [!TIP]
> Under Tiered or Eager Cranelift JIT compilation, `CallSymbol` invocations targeting `Math::sqrt` lower directly to the hardware `fsqrt` instruction, bypassing native FFI marshaling overhead as documented in [JIT Codegen](../../runtime/execution/jit/codegen.md).

## Module Types

| Spec | Focus | Reference |
| :--- | :--- | :--- |
| **Mathematical Utilities** | Constants, integer/float bounds, roots, trig, hyperbolic, rounding, and combinatorics. | [`Math`](math.md) |
| **Pseudo-Random Generator** | Seeded SplitMix64 PRNG for integers, floats, booleans, and byte buffers. | [`Random`](random.md) |

---

## References

### Uses / Redirects To
- [`Math`](math.md) — Specifies all constants, arithmetic/bounds overloads, transcendental functions, rounding, and integer utilities.
- [`Random`](random.md) — Specifies constructors, SplitMix64 state progression, range-bounded draws, and seeding rules.
- [Native Companion Library (`__native_solixlib`)](../packaging/native_companion.md) — Documents the `math_time.rs` C-ABI native bridge.
- [JIT Codegen](../../runtime/execution/jit/codegen.md) — Documents direct Cranelift `sqrt` lowering for `Math::sqrt`.

### Used By / Referenced From
- [Solixlib Index](../README.md) — Parent standard-library index routing `solix.math` readers to this category.
- [Solixlib Architecture](../../../architecture/solixlib.md) — Architectural monograph summarizing `solix.math` within the standard library.
