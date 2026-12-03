# Loop Invariant Motion & Scalar Loop Specialization

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/optimizer/bytecode_optimizer.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Hoists loop-invariant computations, flattens binary additive self-recursion into accumulator loops, and validates integer unit-stride loop bounds.

## Pass Contract
* Hoists loop-invariant computations, flattens binary additive self-recursion into accumulator loops, and validates integer unit-stride loop bounds.

---

## References

### Uses / Redirects To
- [Optimizer Index](README.md) — Parent optimizer group.
- [Optimization Presets](../../project_config/optimization_presets.md) — Preset thresholds.

### Used By / Referenced From
- [Optimizer Index](README.md) — Parent optimizer group.
