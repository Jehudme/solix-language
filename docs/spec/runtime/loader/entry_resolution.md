# Entrypoint Discovery & Signature Validation

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/vm/engine.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Locates `public static` `Main::main` (or explicit `--entry` symbol), rejecting missing entrypoints (`R0008`) or invalid parameter/return signatures (`R0020`) and injecting CLI `string[] args` cleanly.

## Loader Contract
* Locates `public static` `Main::main` (or explicit `--entry` symbol), rejecting missing entrypoints (`R0008`) or invalid parameter/return signatures (`R0020`) and injecting CLI `string[] args` cleanly.

---

## References

### Uses / Redirects To
- [Loader Index](README.md) — Parent loader group.
- [Runtime Traps](../errors/runtime_traps.md) — `R0008`, `R0013`, `R0020`, `R0023`–`R0025`.
- [Target Kinds](../../compilation/project_config/target_kinds.md) — Executable vs library distinction.
- [Method Declaration](../../language/statements/declarations/method.md) — Static entrypoint declaration.

### Used By / Referenced From
- [Loader Index](README.md) — Parent loader group.
