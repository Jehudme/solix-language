# `@Experimental`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx), [`crates/solix-compilation/src/phases/binder/attr_diagnostics.rs`](../../../../../crates/solix-compilation/src/phases/binder/attr_diagnostics.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

Emits warning **`W0502`** (`experimental_usage`) when active code references the annotated declaration, displaying `message` and `since` if provided.

- **Targets:** `CLASS`, `INTERFACE`, `ENUM`, `ENUM_VARIANT`, `FIELD`, `METHOD`, `CONSTRUCTOR`
- **Retention:** `RetentionPolicy::CLASS`
- **Repeatable:** `0..=1`
- **Fields:** `message: string = ""`, `since: string = ""`

---

## References

### Uses / Redirects To
- [Built-in Attributes Index](../builtins.md) · [Warning Codes](../../../compilation/diagnostics/warning_codes.md)

### Used By / Referenced From
- [Built-in Attributes Index](../builtins.md) — Indexes this built-in attribute.
