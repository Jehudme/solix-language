# `@Jit`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx), [`crates/solix-compilation/src/phases/binder/attributes.rs`](../../../../../crates/solix-compilation/src/phases/binder/attributes.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

Records a compile-time JIT compilation recommendation (`attr_flags` and `jit_mode` in `.slxb`) for a method or class. Method-level `@Jit` overrides class-level `@Jit`, which overrides `CompilationOptions::jit_mode`. At runtime, an explicit `--jit` / `RuntimeOptions::jit_override` always wins.

- **Targets:** `CLASS`, `METHOD`
- **Retention:** `RetentionPolicy::CLASS`
- **Repeatable:** `0..=1`
- **Fields:** `mode: JitMode = JitMode::TIERED`

## `JitMode` Variants

- `JitMode::OFF` (`0`) — recommend interpreter execution only.
- `JitMode::TIERED` (`1`, default) — recommend tiered compilation on hotness.
- `JitMode::EAGER` (`2`) — recommend eager JIT compilation before first call.

---

## References

### Uses / Redirects To
- [Built-in Attributes Index](../builtins.md) · [Attributes Overview](../README.md)

### Used By / Referenced From
- [Built-in Attributes Index](../builtins.md) — Indexes this built-in attribute.
