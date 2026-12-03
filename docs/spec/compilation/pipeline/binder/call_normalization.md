# Overload & Operator Call Normalization (`call_normalizer.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/binder/call_normalizer.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Resolves overloaded methods/constructors and lowers overloaded class operators to concrete canonical callee symbols (`E0214`, `E0215`).

## Semantic Contract
* Resolves overloaded methods/constructors and lowers overloaded class operators to concrete canonical callee symbols (`E0214`, `E0215`).

---

## References

### Uses / Redirects To
- [Binder Index](README.md) — Parent semantic binder.
- [Binder Errors](../../diagnostics/binder_errors.md) — Semantic failure codes.

### Used By / Referenced From
- [Binder Index](README.md) — Parent semantic binder.
