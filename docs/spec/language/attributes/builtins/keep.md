# `@Keep`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx), [`crates/solix-compilation/src/phases/emitter/ast_dce.rs`](../../../../../crates/solix-compilation/src/phases/emitter/ast_dce.rs), [`crates/solix-compilation/src/phases/binder/attr_diagnostics.rs`](../../../../../crates/solix-compilation/src/phases/binder/attr_diagnostics.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

Protects a declaration from dead-code elimination in both `ast_dce.rs` and `bytecode_optimizer.rs` (`prune_dead_functions_post_opt`), and suppresses unused warnings `W0100`, `W0101`, `W0103`, `W0104`, and `W0105` within its declaration span.

- **Targets:** `CLASS`, `INTERFACE`, `ENUM`, `FIELD`, `METHOD`, `CONSTRUCTOR`
- **Retention:** `RetentionPolicy::CLASS`
- **Repeatable:** `0..=1`
- **Fields:** `reason: string = ""`

---

## References

### Uses / Redirects To
- [Built-in Attributes Index](../builtins.md) · [Warning Codes](../../../compilation/diagnostics/warning_codes.md)

### Used By / Referenced From
- [Built-in Attributes Index](../builtins.md) — Indexes this built-in attribute.
