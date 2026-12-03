# Optimization Level Presets (`0..=3`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/project.rs`](../../../../../crates/solix-common/src/project.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Maps `optimization_level` (`0..=3`) onto deterministic compiler & runtime defaults inside `ResolvedProfile::apply_optimization_defaults`.

| Level | `inline_threshold` | `debug_symbols` | `static` Linking | `emit_disassembly` | `jit_mode` | `bytecode_optimization` | `verify_checksum` |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **`0`** | `0` | `true` | `false` | `true` | `off` | `false` | `false` |
| **`1`** | `4` | `true` | `false` | `false` | `tiered` | `true` | `false` |
| **`2`** | `8` | `false` | `true` | `false` | `tiered` | `true` | `false` (`!is_static`) |
| **`3`** | `16` | `false` | `true` | `false` | `tiered` | `true` | `false` (`!is_static`) |

> [!TIP]
> Individual fields inside a profile (`debug_symbols`, `jit_mode`, `verify_checksum`, `emit_disassembly`, `strip_dead_code`) explicitly override derived `optimization_level` presets.

---

## References

### Uses / Redirects To
- [Project Config Index](README.md) — Parent configuration group.
- [Manifest Errors](manifest_errors.md) — `E0401`–`E0405` failure diagnostics.
- [Compilation Options](../inputs/compilation_options.md) — Programmatic compiler inputs mapped from profiles.
- [Project Builder](../bundling/project_builder.md) — Consumes resolved profiles during `solix build`.

### Used By / Referenced From
- [Project Config Index](README.md) — Parent configuration group.
- [Toolchain Add Command](../../toolchain/commands/add.md) — Edits `manifest.yaml` dependencies.
- [Toolchain Check Command](../../toolchain/commands/check.md) — Validates manifest profiles.
- [Toolchain Compile Command](../../toolchain/commands/compile.md) — Resolves compile profiles.
- [Toolchain Build Command](../../toolchain/commands/build.md) — Drives packaged profile builds.
