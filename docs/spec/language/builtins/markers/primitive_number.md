# `PrimitiveNumber` (`solix.core.PrimitiveNumber`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx), [`crates/solix-compilation/src/phases/binder/monomorphizer.rs`](../../../../../crates/solix-compilation/src/phases/binder/monomorphizer.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

Abstract compiler-enforced marker bound restricting a generic type parameter `<T : PrimitiveNumber>` to built-in numeric scalar primitives: `int8`, `int16`, `int32`, `int64`, `uint8`, `uint16`, `uint32`, `uint64`, `float32`, and `float64`.

---

## References

### Uses / Redirects To
- [Generic Marker Bounds](README.md): Parent category index.
- [Generics Guide](../../../../guide/09_generics.md): Example usage of `<T : PrimitiveNumber>`.

### Used By / Referenced From
- [Generic Marker Bounds](README.md): Lists `PrimitiveNumber` in the catalog.
