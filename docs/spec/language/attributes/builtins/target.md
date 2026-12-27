# `@Target`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx), [`crates/solix-compilation/src/phases/binder/attributes.rs`](../../../../../crates/solix-compilation/src/phases/binder/attributes.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

Meta-attribute restricting which declaration or statement kinds may carry a custom attribute. Marked `@Repeatable(max = -1)` so multiple `@Target(...)` annotations form a union of allowed targets. Violations fail with `E0342`.

- **Targets:** `AttributeTarget::ANY`
- **Retention:** `RetentionPolicy::RUNTIME` *(default)*
- **Repeatable:** `0..=-1`
- **Fields:** `target: AttributeTarget = AttributeTarget::ANY`

## `AttributeTarget` Variants

`ANY (0)`, `CLASS (1)`, `INTERFACE (2)`, `ENUM (3)`, `ENUM_VARIANT (4)`, `FIELD (5)`, `METHOD (6)`, `CONSTRUCTOR (7)`, `DESTRUCTOR (8)`, `OPERATOR (9)`, `PARAMETER (10)`, `BLOCK (11)`.

---

## References

### Uses / Redirects To
- [Built-in Attributes Index](../builtins.md) · [Attributes Overview](../README.md)

### Used By / Referenced From
- [Built-in Attributes Index](../builtins.md) — Indexes this built-in attribute.
