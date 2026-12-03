# Compilation Options (`CompilationOptions`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | ``crates/solix-compilation/src/CompilationContext.rs`` |
| **Last Verified** | `2026-12-03` |

## Summary
Defines compiler input configuration (`profile`, `codes`, `package_name`, `entry_point`, `link_mode`, `target_kind`, `jit_mode`, `verify_checksums`, `debug_symbols`, `strip_dead_code`, `emit_export_metadata`, `implicit_link_dependency_binaries`).

> [!NOTE]
> Defined with `#![forbid(unsafe_code)]` and deterministic value semantics so repeated builds remain reproducible across host OSes.

## Contract Details
* Defines compiler input configuration (`profile`, `codes`, `package_name`, `entry_point`, `link_mode`, `target_kind`, `jit_mode`, `verify_checksums`, `debug_symbols`, `strip_dead_code`, `emit_export_metadata`, `implicit_link_dependency_binaries`).

---

## References

### Uses / Redirects To
- [Inputs Index](README.md) — Parent inputs group.
- [Pipeline Index](../pipeline/README.md) — Pipeline stages consuming inputs.

### Used By / Referenced From
- [Inputs Index](README.md) — Parent inputs group.
- [Toolchain Check Command](../../toolchain/commands/check.md) — Configures semantic-only inputs.
- [Toolchain Compile Command](../../toolchain/commands/compile.md) — Configures bytecode emission inputs.
