# `@EntryPoint`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx), [`crates/solix-compilation/src/phases/binder/attributes.rs`](../../../../../crates/solix-compilation/src/phases/binder/attributes.rs), [`crates/solix-compilation/src/phases/emitter/pipeline.rs`](../../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

Marks a method as a program entry point root for dead-code elimination and executable entry selection.

- **Targets:** `METHOD`
- **Retention:** `RetentionPolicy::RUNTIME`
- **Repeatable:** `0..=1`
- **Fields:** `priority: int32 = 0`

## Validation & Priority Selection

- **Signature validation (`E0353`):** Must be `public`, `static` when inside a class, return `int32` or `void`, and take `()` or one `string[]`, `char[]`, or `char[][]` parameter.
- **Priority resolution:** Compares local and dependency `@EntryPoint` candidates plus any explicit manifest/CLI `entrypoint` (virtual priority `0`). A unique strictly highest priority is stamped into `.slxb`; ties leave `entry_point` blank so the host/CLI chooses explicitly at runtime.

---

## References

### Uses / Redirects To
- [Built-in Attributes Index](../builtins.md) · [Entry Resolution](../../../runtime/loader/entry_resolution.md)

### Used By / Referenced From
- [Built-in Attributes Index](../builtins.md) — Indexes this built-in attribute.
