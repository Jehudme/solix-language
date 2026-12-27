# `@Inline`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx), [`crates/solix-compilation/src/phases/optimizer/ast_inliner.rs`](../../../../../crates/solix-compilation/src/phases/optimizer/ast_inliner.rs), [`crates/solix-compilation/src/phases/optimizer/bytecode_inliner.rs`](../../../../../crates/solix-compilation/src/phases/optimizer/bytecode_inliner.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

Controls function inlining across `ast_inliner.rs`, `bytecode_optimizer.rs`, and `bytecode_inliner.rs`. Method-level `@Inline` overrides class-level `@Inline`. Not valid on `{ ... }` blocks (`E0342`).

- **Targets:** `CLASS`, `METHOD`
- **Retention:** `RetentionPolicy::CLASS`
- **Repeatable:** `0..=1`
- **Fields:** `mode: InlineMode = InlineMode::ON`

## `InlineMode` Variants

- `InlineMode::ON` (`1`, default) — forces inlining consideration where structurally legal.
- `InlineMode::OFF` (`2`) — forbids inlining the annotated method or class methods.

---

## References

### Uses / Redirects To
- [Built-in Attributes Index](../builtins.md) · [Attributes Overview](../README.md)

### Used By / Referenced From
- [Built-in Attributes Index](../builtins.md) — Indexes this built-in attribute.
