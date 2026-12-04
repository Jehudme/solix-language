# Optimization Level Presets (`0..=3`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/project.rs`](../../../../crates/solix-common/src/project.rs), [`crates/solix-common/src/bytecode/function.rs`](../../../../crates/solix-common/src/bytecode/function.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Solix maps a single integer `optimization_level` (`0..=3`, aliased as `opt_level` in `ProfileConfig`) onto a deterministic set of compiler and runtime defaults via `ResolvedProfile::apply_optimization_defaults`. This mechanism ensures that debug builds prioritize fast iteration, full debug symbols, and readable disassembly, while higher optimization levels progressively enable AST inlining, bytecode peephole passes, static linking, and Cranelift tiered JIT execution.

Deriving these flags from one canonical preset function prevents inconsistent combinations across CLI invocations, `manifest.yaml` profiles, and default baselines. At the same time, every derived field remains independently overridable inside `profiles.<name>` so engineers can inspect disassembly in a release build or enable tiered JIT in a debug profile without altering the overall optimization level.

> [!TIP]
> Individual fields inside a `manifest.yaml` profile (`debug_symbols`, `jit_mode`, `verify_checksum`, `emit_disassembly`, `static`, `inline_threshold`, `strip_dead_code`) explicitly override the defaults derived by `apply_optimization_defaults`.

When `ProjectManifest::resolve_profile` runs on a declared profile, it clamps `optimization_level.unwrap_or(0)` to `0..=3` via `opt_level.min(3)`, applies the preset defaults first, applies [Target Kinds](target_kinds.md) defaults second, and finally overlays any explicit per-field overrides from `ProfileConfig`.

## Preset Derivation Mechanics

In `crates/solix-common/src/project.rs`, `ResolvedProfile::apply_optimization_defaults(opt_level: u8)` clamps any input above `3` to `3` (`let clamped_level = opt_level.min(3)`) and derives seven compiler and runtime defaults—`inline_threshold` (AST inlining statement-count ceiling), `debug_symbols`, `is_static` (`static:` in YAML), `emit_disassembly` (`.slxasm` output), `jit_mode` (`JitMode` in `crates/solix-common/src/bytecode/function.rs`, with `eager` also available via explicit override), `bytecode_optimization`, and `verify_checksum` (`clamped_level >= 2 && !self.is_static`)—according to the matrix below.

## Optimization Level Matrix (0..=3)

The table below records the exact field values produced by `ResolvedProfile::apply_optimization_defaults` for each optimization level.

| Level | `inline_threshold` | `debug_symbols` | `static` Linking | `emit_disassembly` | `jit_mode` | `bytecode_optimization` | `verify_checksum` |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **`0`** | `0` | `true` | `false` | `true` | `off` | `false` | `false` |
| **`1`** | `4` | `true` | `false` | `false` | `tiered` | `true` | `false` |
| **`2`** | `8` | `false` | `true` | `false` | `tiered` | `true` | `false` (`!is_static`) |
| **`3`** | `16` | `false` | `true` | `false` | `tiered` | `true` | `false` (`!is_static`) |

## Explicit Overrides and Interaction with Target Kind

Because `apply_optimization_defaults` sets `is_static = true` at levels `2` and `3`, the expression `clamped_level >= 2 && !self.is_static` evaluates to `false` under pure preset defaults. However, when `ProjectManifest::resolve_profile` applies explicit `ProfileConfig` overrides, it evaluates `user_config.verify_checksum.unwrap_or(resolved.opt_level >= 2 && !resolved.is_static)` after `user_config.is_static` has been applied. As a result, setting `static: false` in an `optimization_level: 2` or `3` profile automatically enables `verify_checksum = true` unless `verify_checksum: false` is explicitly specified.

In addition, `apply_target_kind_defaults` runs immediately after `apply_optimization_defaults` and uses `self.opt_level >= 2` to set `strip_dead_code` when `kind` is `TargetKind::Executable`. For `TargetKind::Library`, `strip_dead_code` remains `false` regardless of `opt_level` unless explicitly overridden in the profile.

### Concrete `manifest.yaml` Preset & Override Examples

```yaml
profiles:
  # Optimized release profile with disassembly & eager JIT overrides
  release:
    entrypoint: Main::main
    optimization_level: 3
    emit_disassembly: true      # overrides level-3 default (false)
    jit_mode: eager             # overrides level-3 default (tiered)

  # Dynamic high-optimization build: static: false auto-enables verify_checksum: true
  release_dynamic:
    entrypoint: Main::main
    optimization_level: 2
    static: false               # verify_checksum resolves to true automatically
    debug_symbols: true         # keep DWARF/source-map info for profiling
```

---

## References

### Uses / Redirects To
- [Project Config Index](README.md) — Parent configuration category indexing optimization presets alongside schema, profiles, target kinds, visibility, and errors.
- [Self-Contained Build Profiles](profiles.md) — Details the exact resolution order in `ProjectManifest::resolve_profile` where presets and overrides are applied.
- [Compilation Target Kinds (`executable` vs `library`)](target_kinds.md) — Documents how `opt_level >= 2` controls `strip_dead_code` for executable targets.
- [Manifest Validation Errors (`E0401`–`E0405`)](manifest_errors.md) — Documents `E0401` parse failures if invalid types or values are supplied for preset fields.
- [Compilation Options](../inputs/compilation_options.md) — Maps resolved optimization flags into `CompilationOptions` for the optimizer and emitter.
- [Project Builder](../bundling/project_builder.md) — Consumes `is_static`, `verify_checksum`, and `emit_disassembly` during `solix build`.

### Used By / Referenced From
- [Project Config Index](README.md) — Parent configuration group.
- [Toolchain Add Command](../../toolchain/commands/add.md) — Edits profile dependencies without altering optimization presets.
- [Toolchain Check Command](../../toolchain/commands/check.md) — Validates manifest profiles and their optimization settings.
- [Toolchain Compile Command](../../toolchain/commands/compile.md) — Resolves `optimization_level` presets and CLI `--opt-level` overrides.
- [Toolchain Build Command](../../toolchain/commands/build.md) — Drives packaged builds using resolved preset and override flags.
