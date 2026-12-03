# Pass 3: Expression & Statement Type Checking

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Type-checks all method bodies, populates `node_types` and `resolved_symbols` for LSP hover/navigation, verifies return-path exhaustiveness (`E0212`), `const` immutability (`E0210`), `::` vs `.` separation, and standalone expression validity (`E0324`).

## Semantic Contract
* Type-checks all method bodies, populates `node_types` and `resolved_symbols` for LSP hover/navigation, verifies return-path exhaustiveness (`E0212`), `const` immutability (`E0210`), `::` vs `.` separation, and standalone expression validity (`E0324`).

---

## References

### Uses / Redirects To
- [Binder Index](README.md) — Parent semantic binder.
- [Binder Errors](../../diagnostics/binder_errors.md) — Semantic failure codes.

### Used By / Referenced From
- [Binder Index](README.md) — Parent semantic binder.
