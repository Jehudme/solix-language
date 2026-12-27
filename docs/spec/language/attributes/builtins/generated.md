# `@Generated`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx), [`crates/solix-compilation/src/phases/binder/attr_diagnostics.rs`](../../../../../crates/solix-compilation/src/phases/binder/attr_diagnostics.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

Marks code produced by a generator tool (`generator` label) and unconditionally suppresses warnings inside the annotated declaration or `{ ... }` block scope while retaining `CLASS`-level attribution metadata. For blocks, stored as `AttributeTargetKind::Block` with exact post-optimization `start_pc..end_pc` bounds.

- **Targets:** `AttributeTarget::ANY`
- **Retention:** `RetentionPolicy::CLASS`
- **Repeatable:** `0..=1`
- **Fields:** `generator: string = ""`

---

## References

### Uses / Redirects To
- [Built-in Attributes Index](../builtins.md) · [Warning Codes](../../../compilation/diagnostics/warning_codes.md)

### Used By / Referenced From
- [Built-in Attributes Index](../builtins.md) — Indexes this built-in attribute.
