# Native Symbol Registry (`NativeRegistry`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/native/registry.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Resolves package-qualified, hash-prefixed (`<pkg>#<sha256_16>`), underscore-mangled, class-tail, and (when permitted) unqualified native callbacks via `resolve_symbol`.

## Runtime Semantics
* Resolves package-qualified, hash-prefixed (`<pkg>#<sha256_16>`), underscore-mangled, class-tail, and (when permitted) unqualified native callbacks via `resolve_symbol`.

---

## References

### Uses / Redirects To
- [Execution Index](README.md) — Parent execution subsystem.
- [Runtime Traps](../errors/runtime_traps.md) — Traps raised on invalid execution state.

### Used By / Referenced From
- [Execution Index](README.md) — Parent execution group.
