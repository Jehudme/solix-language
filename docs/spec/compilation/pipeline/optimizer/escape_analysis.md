# ARC Escape Analysis (`escape_analysis.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/optimizer/escape_analysis.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Identifies non-escaping local temporaries and ownership transfers (`FLAG_MOVE`) to eliminate redundant `IncRef`/`DecRef` cycles.

## Pass Contract
* Identifies non-escaping local temporaries and ownership transfers (`FLAG_MOVE`) to eliminate redundant `IncRef`/`DecRef` cycles.

---

## References

### Uses / Redirects To
- [Optimizer Index](README.md) — Parent optimizer group.
- [Optimization Presets](../../project_config/optimization_presets.md) — Preset thresholds.

### Used By / Referenced From
- [Optimizer Index](README.md) — Parent optimizer group.
