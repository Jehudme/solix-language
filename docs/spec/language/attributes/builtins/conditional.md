# `@Conditional`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx), [`crates/solix-compilation/src/phases/binder/conditional.rs`](../../../../../crates/solix-compilation/src/phases/binder/conditional.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

Conditionally strips a declaration or `{ ... }` block statement before semantic binding based on active compilation flags.

- **Targets:** `CLASS`, `INTERFACE`, `ENUM`, `FIELD`, `METHOD`, `CONSTRUCTOR`, `BLOCK` *(also stripped on destructors/operators prior to attribute validation)*
- **Retention:** `RetentionPolicy::SOURCE`
- **Repeatable:** `0..=-1` *(multiple annotations combine with logical AND)*
- **Fields:** `flag: string`, `enabled: bool = true`

## Semantics

- Flag sources: `profiles.<name>.flags` in `manifest.yaml`, repeatable `-D` / `--flag <NAME>` CLI options, and automatic `__<PROFILE>_PROFILE` (e.g. `__DEBUG_PROFILE`, `__RELEASE_PROFILE`).
- Stripped declarations vanish completely with zero bytecode and no silent `0`/`null` call-site rewriting. Provide a paired `@Conditional("FLAG", enabled = false)` fallback stub or wrap call sites in `@Conditional("FLAG") { ... }`.

---

## References

### Uses / Redirects To
- [Built-in Attributes Index](../builtins.md) · [Attributes Overview](../README.md)

### Used By / Referenced From
- [Built-in Attributes Index](../builtins.md) — Indexes this built-in attribute.
