# Generic Blueprint Monomorphizer (`monomorphizer.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/binder/monomorphizer.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Instantiates specialized concrete classes and methods from generic templates (`<Type>`) on demand (`E0318` on arity mismatch).

## Pass Contract
* Instantiates specialized concrete classes and methods from generic templates (`<Type>`) on demand (`E0318` on arity mismatch).

---

## References

### Uses / Redirects To
- [Optimizer Index](README.md) — Parent optimizer group.
- [Optimization Presets](../../project_config/optimization_presets.md) — Preset thresholds.

### Used By / Referenced From
- [Optimizer Index](README.md) — Parent optimizer group.
- [Generic Declaration](../../../language/statements/declarations/generic.md) — Monomorphized AST targets.
