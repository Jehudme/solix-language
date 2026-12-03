# AST & Bytecode Dead Code Elimination (`ast_dce.rs`, `reachability.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/emitter/ast_dce.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Prunes unreferenced classes, static globals, methods, and unreachable functions when compiling `executable` targets (`strip_dead_code = true`) while preserving import aliases and entrypoint roots.

## Pass Contract
* Prunes unreferenced classes, static globals, methods, and unreachable functions when compiling `executable` targets (`strip_dead_code = true`) while preserving import aliases and entrypoint roots.

---

## References

### Uses / Redirects To
- [Optimizer Index](README.md) — Parent optimizer group.
- [Optimization Presets](../../project_config/optimization_presets.md) — Preset thresholds.

### Used By / Referenced From
- [Optimizer Index](README.md) — Parent optimizer group.
