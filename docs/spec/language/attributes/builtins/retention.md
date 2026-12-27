# `@Retention`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx), [`crates/solix-compilation/src/phases/binder/attributes.rs`](../../../../../crates/solix-compilation/src/phases/binder/attributes.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

Meta-attribute controlling how long an attribute annotation is preserved after compilation.

- **Targets:** `AttributeTarget::ANY`
- **Retention:** `RetentionPolicy::RUNTIME` *(default)*
- **Repeatable:** `0..=1`
- **Fields:** `policy: RetentionPolicy = RetentionPolicy::RUNTIME`

## Values

| Enum Variant | Value | Behavior |
| :--- | :--- | :--- |
| `RetentionPolicy::SOURCE` | `0` | Discarded after compilation; omitted from `.slxb`. |
| `RetentionPolicy::CLASS` | `1` | Stored in `.slxb` Section 8 and `ExportManifest`; not exposed to runtime reflection. |
| `RetentionPolicy::RUNTIME` | `2` | Stored in `.slxb` Section 8 and queryable via `__solix_reflect_*` builtins. |

---

## References

### Uses / Redirects To
- [Built-in Attributes Index](../builtins.md) · [Attributes Overview](../README.md)

### Used By / Referenced From
- [Built-in Attributes Index](../builtins.md) — Indexes this built-in attribute.
