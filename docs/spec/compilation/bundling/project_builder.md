# Project Builder (`solix build` Phase 0–6 Orchestrator)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/commands/build.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Executes isolated profile builds across Phases 0–6: pre-flight environment/Docker checks, `pre_compile` hooks, native Rust/C library compilation, Solix bytecode compilation, `post_compile` hooks, checksum hashing, and `.slxp` packaging.

## Packaging Contract
* Executes isolated profile builds across Phases 0–6: pre-flight environment/Docker checks, `pre_compile` hooks, native Rust/C library compilation, Solix bytecode compilation, `post_compile` hooks, checksum hashing, and `.slxp` packaging.

---

## References

### Uses / Redirects To
- [Bundling Index](README.md) — Parent bundling group.
- [Manifest Schema](../project_config/manifest_schema.md) — Project build directives.

### Used By / Referenced From
- [Bundling Index](README.md) — Parent bundling group.
