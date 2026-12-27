# `@Suppress`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx), [`crates/solix-compilation/src/phases/binder/attr_diagnostics.rs`](../../../../../crates/solix-compilation/src/phases/binder/attr_diagnostics.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

Suppresses matching compiler warning codes or aliases (case-insensitive exact match, e.g. `@Suppress(["W0500", "W0503"])` or `@Suppress(["deprecated_usage"])`) on the annotated declaration, `{ ... }` block, and enclosed members/statements. Wildcard `"all"` is not implemented.

- **Targets:** `AttributeTarget::ANY`
- **Retention:** `RetentionPolicy::SOURCE`
- **Repeatable:** `0..=-1`
- **Fields:** `codes: string[]`

---

## References

### Uses / Redirects To
- [Built-in Attributes Index](../builtins.md) · [Warning Codes](../../../compilation/diagnostics/warning_codes.md)

### Used By / Referenced From
- [Built-in Attributes Index](../builtins.md) — Indexes this built-in attribute.
