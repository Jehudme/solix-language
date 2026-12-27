# `@ConflictsWith`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx), [`crates/solix-compilation/src/phases/binder/attributes.rs`](../../../../../crates/solix-compilation/src/phases/binder/attributes.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

Generic meta-attribute (`@ConflictsWith<T : Attribute>`) declaring symmetric mutual exclusion between this attribute and `T`. Applying both on the same declaration emits `E0349`.

- **Targets:** `AttributeTarget::ANY`
- **Retention:** `RetentionPolicy::RUNTIME`
- **Repeatable:** `0..=-1`
- **Type Parameter:** `T : Attribute`

---

## References

### Uses / Redirects To
- [Built-in Attributes Index](../builtins.md) · [`@Requires`](requires.md) · [Attributes Overview](../README.md)

### Used By / Referenced From
- [Built-in Attributes Index](../builtins.md) — Indexes this built-in attribute.
