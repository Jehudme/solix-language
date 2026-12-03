# Type Annotation Resolver (`type_resolver.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/binder/type_resolver.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Converts syntactic `TypeAnnotation` ASTs into canonical `solix_common::Type` descriptors, resolving qualified `::` paths, aliases, and generic type parameters.

## Semantic Contract
* Converts syntactic `TypeAnnotation` ASTs into canonical `solix_common::Type` descriptors, resolving qualified `::` paths, aliases, and generic type parameters.

---

## References

### Uses / Redirects To
- [Binder Index](README.md) — Parent semantic binder.
- [Binder Errors](../../diagnostics/binder_errors.md) — Semantic failure codes.

### Used By / Referenced From
- [Binder Index](README.md) — Parent semantic binder.
