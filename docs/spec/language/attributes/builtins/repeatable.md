# `@Repeatable`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx), [`crates/solix-compilation/src/phases/binder/attributes.rs`](../../../../../crates/solix-compilation/src/phases/binder/attributes.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

Meta-attribute specifying the allowed multiplicity range `[min, max]` for an attribute on a single declaration (`max = -1` means unlimited). Duplicate occurrences when `max == 1` emit `E0343`; counts violating `min > 0` or `max > 1` emit `E0351`.

- **Targets:** `AttributeTarget::ANY`
- **Retention:** `RetentionPolicy::RUNTIME` *(default)*
- **Repeatable:** `0..=1`
- **Fields:** `min: int32 = 0`, `max: int32 = 1`

---

## References

### Uses / Redirects To
- [Built-in Attributes Index](../builtins.md) · [Attributes Overview](../README.md)

### Used By / Referenced From
- [Built-in Attributes Index](../builtins.md) — Indexes this built-in attribute.
