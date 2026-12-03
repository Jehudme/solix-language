# Runtime `Value` Representation

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/value/model.rs`](../../../../crates/solix-runtime/src/value/model.rs), [`crates/solix-runtime/src/value/conversions.rs`](../../../../crates/solix-runtime/src/value/conversions.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The Solix virtual machine represents every register slot, static variable, and constant-pool cache entry as a `Value` enum (`Null`, `Bool(bool)`, `I32(i32)`, `I64(i64)`, `F64(f64)`, `Ref(u32)`, or `FnPtr(u32)`). Keeping `Value` as a strongly typed Rust discriminant in `register_stack` and `static_slots` allows [Interpreter Dispatch](interpreter.md) to match primitive operands directly without bit-masking on every arithmetic instruction, while cold slow-path helpers isolate type coercions and `RuntimeError::TypeMismatch` (`R0017`) reporting from hot loops.

When values cross into byte-addressed `VirtualHeap` fields, array elements, or C-ABI native callbacks, `Value` converts deterministically into two compact wire encodings: a 64-bit NaN-boxed word (`to_raw_u64` / `from_raw_u64`) for heap storage, and a 2-word 16-byte `(tag, payload)` pair (`to_tagged_parts` / `from_tagged_parts`) for FFI marshaling. Heap references (`Value::Ref(addr)`) carry a 32-bit byte offset into `VirtualHeap`, where address `0` is treated identically to `Value::Null` so null-reference checks and ARC reference-counting hooks remain uniform.

> [!NOTE]
> Both `value/model.rs` and `value/conversions.rs` enforce `#![forbid(unsafe_code)]`. All NaN-boxing bit manipulations, range checks, and display formatting execute in pure safe Rust.

## 1. Memory-Safety Boundary & Type Extraction

`Value` is `Copy`, `Clone`, `PartialEq`, and `Default` (defaulting to `Value::Null`), and its module enforces `#![forbid(unsafe_code)]`. Fast-path extractors (`as_bool`, `as_i32`, `as_i64`, `as_f64`, `as_ref`, `as_fn_ptr`) are marked `#[inline(always)]` and match the exact expected variant on the hot path. Any non-matching variant branches to a `#[cold] #[inline(never)]` slow helper (`as_i32_slow`, `as_i64_slow`, `as_f64_slow`, `as_ref_slow`, `as_bool_slow`, `as_fn_ptr_slow`).

Inside `Value` itself, `as_i32_slow` truncates `Value::I64` via `*primitive_number as i32`, `as_i64_slow` sign-extends `Value::I32`, `as_f64_slow` widens `I32` and `I64` to `f64`, and `as_ref_slow` maps `Value::Null` to `Ok(0)`. By contrast, the fast interpreter's `read_i32_slow` enforces strict `i32::try_from` range checking on `I64` operands before trapping with `TypeMismatch` (`R0017`). All other incompatible combinations invoke `type_mismatch_error`, which builds `RuntimeError::TypeMismatch` using `Value::type_name()` (`"null"`, `"bool"`, `"int32"`, `"int64"`, `"float64"`, `"ref"`, or `"fn_ptr"`).

## 2. NaN-Boxing & Tagged Serialization Layouts

Heap slots for reference fields and boxed arrays store values as single 64-bit NaN-boxed words using quiet-NaN tag prefixes in the upper 16 bits (`TAG_MASK = 0xFFFF_0000_0000_0000`):

```text
 63                 48 47                                           0
+---------------------+-----------------------------------------------+
|   Quiet NaN Tag     |              32-bit / 1-bit Payload           |
+---------------------+-----------------------------------------------+
  0x7FF8_0000_0000_0000  CANONICAL_NAN  (IEEE-754 canonical NaN)
  0x7FFB_0000_0000_0000  TAG_FNPTR      (low 32 bits = function ID)
  0x7FFC_0000_0000_0000  TAG_NULL       (payload 0)
  0x7FFD_0000_0000_0000  TAG_BOOL       (bit 0 = boolean flag)
  0x7FFE_0000_0000_0000  TAG_I32        (low 32 bits = signed i32)
  0x7FFF_0000_0000_0000  TAG_REF        (low 32 bits = non-zero heap addr)
```

During `to_raw_u64()`, `Value::Ref(0)` normalizes to `TAG_NULL`, `F64` NaNs normalize to `CANONICAL_NAN`, and `I64` values within `i32::MIN..=i32::MAX` encode with `TAG_I32` while full-width 64-bit integers store their raw two's-complement bit pattern. On decode (`from_raw_u64()`), `0` and `TAG_NULL` map to `Value::Null`, recognized upper 16-bit tags decode to `Bool`, `I32`, `Ref` (with `addr == 0` returning `Null`), or `FnPtr`, `CANONICAL_NAN` restores `F64(f64::NAN)`, any word without `(raw & 0x7FF8_0000_0000_0000) == 0x7FF8_0000_0000_0000` decodes as an IEEE-754 `F64`, and remaining patterns decode as `I64`.

> [!IMPORTANT]
> For C-ABI and FFI host boundaries where 64-bit `I64` integers must never collide with quiet-NaN bit patterns, `to_tagged_parts()` and `from_tagged_parts()` encode a 16-byte `(tag_id, payload_word)` pair using explicit tag IDs: `0` (`Null`), `1` (`Bool`), `2` (`I32`), `3` (`I64`), `4` (`F64`), `5` (`Ref`, mapping `0` to `Null`), and `6` (`FnPtr`).

For untagged primitive static memory, `to_primitive_u64()` strips all tags and returns the raw 64-bit bit pattern (`0` for `Null`, `0`/`1` for `Bool`, zero-extended `u32` for `I32`, `Ref`, and `FnPtr`, raw `u64` for `I64`, and `to_bits()` for `F64`).

## 3. Truthiness, Equality & Display Semantics

Branching instructions (`JumpIfTrue`, `JumpIfFalse`, `Not`) evaluate `Value::is_truthy()`: `Null` is `false`, `Bool(flag)` returns `flag`, `I32` and `I64` are truthy when non-zero, `F64` is truthy when `!float_val.is_nan() && float_val != 0.0`, `Ref(addr)` is truthy when `addr != 0`, and `FnPtr` is always `true`. Equality (`is_equal_to`) treats `Null` and `Ref(0)` as equal, compares `I32` and `I64` across widths (checking both sign-extended and zero-extended representations), and compares `Bool`, `F64`, and `FnPtr` values directly.

String formatting in `conversions.rs` implements `fmt::Display` for `Value`: `Null` formats as `"null"`, `Bool` as `"true"`/`"false"`, `I32` and `I64` as base-10 integers, finite integral `F64` values (where `fract() == 0.0`) with one decimal place (`{float_val:.1}`), `Ref(addr)` as `<ref 0x{:08X}>`, and `FnPtr(id)` as `<fn_ptr #{id}>`.

---

## References

### Uses / Redirects To
- [Execution Index](README.md) — Parent execution subsystem overview.
- [VM ISA](isa.md) — Instructions that read, coerce, and write `Value` registers.
- [Objects & VTables](objects_and_vtables.md) — Heap targets referenced by `Value::Ref(addr)`.
- [Runtime Traps](../errors/runtime_traps.md) — `R0017` (`TypeMismatch`) and `R0005` (`NullReferenceAccess`) traps.

### Used By / Referenced From
- [Execution Index](README.md) — Parent execution group.
- [Call Frames](call_frames.md) — Stores `Value` slots in `VirtualMachine::register_stack`.
- [Interpreter Dispatch](interpreter.md) — Evaluates `Value` fast/slow extractors during execution.
