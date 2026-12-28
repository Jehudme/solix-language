# Generic Marker Bounds (`solix.core`)

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx), [`crates/solix-compilation/src/phases/binder/monomorphizer.rs`](../../../../../crates/solix-compilation/src/phases/binder/monomorphizer.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

Solix defines three abstract marker classes in `package solix.core;` used as generic type parameter bounds (`<T : Marker>`). They are enforced statically by `satisfies_builtin_marker_bound` in the compiler binder and monomorphizer - user classes cannot meaningfully extend them to become primitives.

Using these marker bounds lets generic functions and collections constrain type parameters to numeric scalars, arbitrary arrays, or numeric arrays while keeping full monomorphized performance and static type safety.

## Catalog

| Marker Class | Accepted Type Arguments | Specification |
| :--- | :--- | :--- |
| `PrimitiveNumber` | All numeric scalar primitives (`int8`..`int64`, `uint8`..`uint64`, `float32`, `float64`) | [primitive_number.md](primitive_number.md) |
| `PrimitiveArray` | Any array type `E[]` | [primitive_array.md](primitive_array.md) |
| `PrimitiveNumberArray` | Arrays of numeric scalar primitives (`int32[]`, `float64[]`, etc.) | [primitive_number_array.md](primitive_number_array.md) |

---

## References

### Uses / Redirects To
- [Built-in Prelude Types](../README.md): Parent index of `solix.core` built-ins.
- [PrimitiveNumber](primitive_number.md): Numeric scalar bound.
- [PrimitiveArray](primitive_array.md): Array bound.
- [PrimitiveNumberArray](primitive_number_array.md): Numeric primitive array bound.

### Used By / Referenced From
- [Built-in Prelude Types](../README.md): Links marker bounds alongside concurrency and exception built-ins.
- [Generics Guide](../../../../guide/09_generics.md): Usage examples for generic constraints and marker bounds.
