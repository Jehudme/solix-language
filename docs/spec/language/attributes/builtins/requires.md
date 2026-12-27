# `@Requires`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx), [`crates/solix-compilation/src/phases/binder/attributes.rs`](../../../../../crates/solix-compilation/src/phases/binder/attributes.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

Generic meta-attribute (`@Requires<T : Attribute>`) requiring that any non-attribute declaration carrying this attribute also carry `T`. Missing required attributes fail with `E0350`. Checked at concrete use sites so composed attribute definitions can declare `@Requires<T>` safely.

- **Targets:** `AttributeTarget::ANY`
- **Retention:** `RetentionPolicy::RUNTIME`
- **Repeatable:** `0..=-1`
- **Type Parameter:** `T : Attribute`

---

## References

### Uses / Redirects To
- [Built-in Attributes Index](../builtins.md) · [`@ConflictsWith`](conflicts_with.md) · [Attributes Overview](../README.md)

### Used By / Referenced From
- [Built-in Attributes Index](../builtins.md) — Indexes this built-in attribute.
