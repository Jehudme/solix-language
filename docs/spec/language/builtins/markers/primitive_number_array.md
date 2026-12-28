# `PrimitiveNumberArray` (`solix.core.PrimitiveNumberArray`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx), [`crates/solix-compilation/src/phases/binder/monomorphizer.rs`](../../../../../crates/solix-compilation/src/phases/binder/monomorphizer.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

Abstract compiler-enforced marker bound restricting a generic type parameter `<T : PrimitiveNumberArray>` to arrays of built-in numeric scalar primitives (e.g., `int32[]`, `int64[]`, `float32[]`, `float64[]`, `uint8[]`).

---

## References

### Uses / Redirects To
- [Generic Marker Bounds](README.md): Parent category index.
- [Generics Guide](../../../../guide/09_generics.md): Example usage of `<T : PrimitiveNumberArray>`.

### Used By / Referenced From
- [Generic Marker Bounds](README.md): Lists `PrimitiveNumberArray` in the catalog.
