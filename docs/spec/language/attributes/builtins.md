# Built-in Attributes

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../crates/solix-compilation/src/prelude.slx), [`crates/solix-compilation/src/phases/binder/attributes.rs`](../../../../crates/solix-compilation/src/phases/binder/attributes.rs), [`crates/solix-compilation/src/phases/binder/conditional.rs`](../../../../crates/solix-compilation/src/phases/binder/conditional.rs), [`crates/solix-compilation/src/phases/binder/attr_diagnostics.rs`](../../../../crates/solix-compilation/src/phases/binder/attr_diagnostics.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

All 15 built-in attributes live in `solix.core` (automatically available from `prelude.slx`). Each attribute has its own leaf specification below.

## Quick Reference Matrix

| Attribute | Category | Retention | Repeatable | Fields / Type Param |
| :--- | :--- | :--- | :--- | :--- |
| [`@Retention`](builtins/retention.md) | Meta | `RUNTIME` | `0..=1` | `policy: RetentionPolicy = RUNTIME` |
| [`@Target`](builtins/target.md) | Meta | `RUNTIME` | `0..=-1` | `target: AttributeTarget = ANY` |
| [`@Repeatable`](builtins/repeatable.md) | Meta | `RUNTIME` | `0..=1` | `min: int32 = 0`, `max: int32 = 1` |
| [`@Requires`](builtins/requires.md) | Meta | `RUNTIME` | `0..=-1` | `<T : Attribute>` |
| [`@ConflictsWith`](builtins/conflicts_with.md) | Meta | `RUNTIME` | `0..=-1` | `<T : Attribute>` |
| [`@Conditional`](builtins/conditional.md) | Compile | `SOURCE` | `0..=-1` | `flag: string`, `enabled: bool = true` |
| [`@Keep`](builtins/keep.md) | Compile | `CLASS` | `0..=1` | `reason: string = ""` |
| [`@Inline`](builtins/inline.md) | Hint | `CLASS` | `0..=1` | `mode: InlineMode = ON` |
| [`@Jit`](builtins/jit.md) | Hint | `CLASS` | `0..=1` | `mode: JitMode = TIERED` |
| [`@EntryPoint`](builtins/entry_point.md) | Runtime | `RUNTIME` | `0..=1` | `priority: int32 = 0` |
| [`@Deprecated`](builtins/deprecated.md) | Diagnostic | `CLASS` | `0..=1` | `message: string = ""`, `since: string = ""` |
| [`@Suppress`](builtins/suppress.md) | Diagnostic | `SOURCE` | `0..=-1` | `codes: string[]` |
| [`@MustUse`](builtins/must_use.md) | Diagnostic | `CLASS` | `0..=1` | `reason: string = ""` |
| [`@Experimental`](builtins/experimental.md) | Diagnostic | `CLASS` | `0..=1` | `message: string = ""`, `since: string = ""` |
| [`@Generated`](builtins/generated.md) | Diagnostic | `CLASS` | `0..=1` | `generator: string = ""` |

---

## References

### Uses / Redirects To
- [Attribute Annotations Overview](README.md) — Defines attribute syntax, generics, marker bounds, retention, reflection builtins, and `E0340`–`E0353`.
- [Compiler Warning Diagnostics](../../compilation/diagnostics/warning_codes.md) — Full `W01xx`–`W05xx` warning code catalog.

### Used By / Referenced From
- [Attribute Annotations Overview](README.md) — Links here as the built-in attribute index.
- [Attributes Guide](../../../guide/12_attributes.md) — Walks through practical usage of these built-ins.
