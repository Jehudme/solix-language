# Visibility & Package Leak Audit

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Enforces `public`/`protected`/`private`/`internal` member access rules (`E0208`, `E0209`) and rejects exported public APIs referencing `private` dependency types (`E0327`, `E0328`).

## Semantic Contract
* Enforces `public`/`protected`/`private`/`internal` member access rules (`E0208`, `E0209`) and rejects exported public APIs referencing `private` dependency types (`E0327`, `E0328`).

---

## References

### Uses / Redirects To
- [Binder Index](README.md) — Parent semantic binder.
- [Binder Errors](../../diagnostics/binder_errors.md) — Semantic failure codes.

### Used By / Referenced From
- [Binder Index](README.md) — Parent semantic binder.
