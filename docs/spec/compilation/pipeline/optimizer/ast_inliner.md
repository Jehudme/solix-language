# AST Function & Method Inliner (`ast_inliner.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/optimizer/ast_inliner.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Inlines small/eligible functions marked `inline` or below `CompilationOptions::inline_threshold` statements prior to bytecode emission.

## Pass Contract
* Inlines small/eligible functions marked `inline` or below `CompilationOptions::inline_threshold` statements prior to bytecode emission.

---

## References

### Uses / Redirects To
- [Optimizer Index](README.md) — Parent optimizer group.
- [Optimization Presets](../../project_config/optimization_presets.md) — Preset thresholds.

### Used By / Referenced From
- [Optimizer Index](README.md) — Parent optimizer group.
