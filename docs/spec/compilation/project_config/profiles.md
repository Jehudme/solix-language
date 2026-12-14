# Self-Contained Build Profiles

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/project.rs`](../../../../crates/solix-common/src/project.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Build profiles in Solix allow a single `manifest.yaml` to define independent compilation, optimization, dependency, source-root, native-build, and hook configurations under `profiles.<name>`. Rather than layering profiles through implicit inheritance chains, every profile resolves into a standalone `ResolvedProfile` record so build behavior for `release`, `debug`, `test`, or any custom profile is completely deterministic and locally inspectable.

Because cross-profile inheritance creates hidden coupling when dependencies, target kinds, or native bridges diverge between profiles, Solix forbids the `inherits:` key and rejects it during manifest parsing with `E0402` (`ManifestError::DeprecatedInherits`). Authors who want to share repeated configuration blocks or scalar values across profiles use standard YAML anchors (`&`), aliases (`*`), merge keys (`<<:`), and the top-level `vars:` section documented in [Manifest Schema](manifest_schema.md).

> [!NOTE]
> Every standard project manifest must define `profiles.release`; omitting it raises `E0403` (`ManifestError::MissingReleaseProfile`). Built-in profiles (`release`, `debug`, `test`) also have deterministic baseline defaults when queried by `ProjectManifest::resolve_profile`.

During resolution, `ProjectManifest::resolve_profile` selects an initial baseline (`default_release_baseline`, `default_debug_baseline`, or `default_test_baseline`), applies derived defaults from [Optimization Presets](optimization_presets.md) and [Target Kinds](target_kinds.md), overlays explicit `ProfileConfig` overrides, and merges project-wide `dynamic_libraries` and profile `natives` keys into the final `ResolvedProfile`.

## Self-Contained Profile Design and Mandatory Release

Every profile in `manifest.yaml` is validated by `ProjectManifest::from_yaml_str_internal`. If any profile table contains an `inherits` field, `ProjectManifest` locates the keyword via `find_keyword_in_profile` and immediately aborts with `ManifestError::DeprecatedInherits` (`E0402`), rendering a source snippet that directs the author to configure the profile explicitly or use YAML anchors.

Standard project manifests are also required to declare `profiles.release`. If `profiles.release` is absent when `require_release_profile` is enabled, `from_yaml_str_internal` emits `ManifestError::MissingReleaseProfile` (`E0403`). Packaged `.slxp` archives loaded via `ProjectManifest::from_packaged_yaml_str` relax this rule to allow single-profile distributions (such as a packaged `debug` or `test` build) as long as `profiles` contains at least one entry.

## Built-in Baselines and Profile Resolution

When `ProjectManifest::resolve_profile(target_profile)` runs, it first verifies that `profiles.release` or `target_profile` exists. If `target_profile` is not one of `"release"`, `"debug"`, or `"test"` and is not present in `manifest.profiles`, `resolve_profile` returns an error indicating an unknown build profile.

For recognized or declared profile names, `resolve_profile` initializes a `ResolvedProfile` baseline via `default_release_baseline`, `default_debug_baseline`, or `default_test_baseline` (custom profile names initialize from `default_debug_baseline(name)`):

| Field | `release` (`default_release_baseline`) | `debug` (`default_debug_baseline`) | `test` (`default_test_baseline`) |
| :--- | :--- | :--- | :--- |
| `entrypoint` | `Some("Main::main")` | `Some("Main::main")` | `Some("TestRunner::test")` |
| `kind` | `TargetKind::Executable` | `TargetKind::Executable` | `TargetKind::Executable` |
| `sources` | `["src"]` | `["src"]` | `["src", "tests"]` |
| `platforms` | `["universal"]` (or `["host"]` when `natives` is set) | `["host"]` | `["host"]` |
| `opt_level` | `3` | `0` | `0` |
| `inline_threshold` | `16` | `0` | `0` |
| `debug_symbols` | `false` | `true` | `true` |
| `is_static` (`static`) | `true` | `false` | `false` |
| `emit_disassembly` | `false` | `true` | `true` |
| `jit_mode` | `JitMode::Tiered` | `JitMode::Off` | `JitMode::Off` |
| `bytecode_optimization` | `true` | `false` | `false` |
| `strip_dead_code` | `true` | `false` | `false` |
| `embed_ast` | `false` | `false` | `false` |
| `verify_checksum` | `false` | `false` | `false` |

### Canonical `manifest.yaml` Profile Example

Because `inherits:` is forbidden (`E0402`), share common dependency or source blocks with YAML anchors (`&` / `*` / `<<:`):

```yaml
configuration:
  name: my-service
  version: 1.0.0

vars:
  shared_deps: &shared_deps
    solix-std: ">=1.0.0"

profiles:
  release:
    entrypoint: Main::main
    kind: executable
    optimization_level: 3
    sources: ["src"]
    platforms: ["universal"]
    dependencies:
      <<: *shared_deps

  debug:
    entrypoint: Main::main
    kind: executable
    optimization_level: 0
    sources: ["src"]
    platforms: ["host"]
    dependencies:
      <<: *shared_deps

  test:
    entrypoint: TestRunner::test
    kind: executable
    optimization_level: 0
    sources: ["src", "tests"]
    platforms: ["host"]
    dependencies:
      <<: *shared_deps
```

## Field Override Precedence and Native Library Merging

If `self.profiles` contains a `ProfileConfig` entry for `target_profile`, `resolve_profile` applies derived defaults before applying explicit overrides. First, it calls `apply_optimization_defaults(user_config.optimization_level.unwrap_or(0))`, followed by `apply_target_kind_defaults(user_config.kind.unwrap_or(TargetKind::Executable))`. Notice that when a profile is explicitly declared in `manifest.yaml` without `optimization_level`, `optimization_level` defaults to `0`, even for `release`.

Next, explicit fields in `ProfileConfig` override the derived values:
- If `user_config.entrypoint` is `Some`, it sets `resolved.entrypoint`; otherwise, if `target_kind == TargetKind::Library`, `resolved.entrypoint` is cleared to `None`.
- Explicit `embed_ast`, `strip_dead_code`, `inline_threshold`, `debug_symbols`, `static` (`is_static`), `emit_disassembly`, and `jit_mode` values replace the preset defaults when `Some`.
- `verify_checksum` uses `user_config.verify_checksum` when specified, or falls back to `resolved.opt_level >= 2 && !resolved.is_static`.
- Optional `sources` and `platforms` replace the baseline lists when `Some`, while `pre_compile`, `post_compile`, `dependencies`, and `natives` are copied directly from `user_config`.

Finally, `resolve_profile` normalizes shared library lists. If either `user_config.libraries` or `user_config.dynamic_libraries` is non-empty, both `resolved.libraries` and `resolved.dynamic_libraries` are populated (with `libraries` taking precedence for `resolved.libraries` and `dynamic_libraries` taking precedence for `resolved.dynamic_libraries`). If they remain empty and root-level `manifest.dynamic_libraries` is non-empty, both are populated from `manifest.dynamic_libraries`. Every key in `resolved.natives` is then appended to `resolved.dynamic_libraries` if not already present, and `resolved.name` is set to `target_profile`.

---

## References

### Uses / Redirects To
- [Project Config Index](README.md) — Parent configuration category indexing profiles alongside schema, target kinds, presets, visibility, and errors.
- [Project Manifest Schema (`manifest.yaml`)](manifest_schema.md) — Defines the `ProfileConfig` YAML keys, anchors, and `vars:` section consumed by profile resolution.
- [Compilation Target Kinds (`executable` vs `library`)](target_kinds.md) — Specifies `apply_target_kind_defaults` behavior for `executable` and `library` profiles.
- [Optimization Level Presets (`0..=3`)](optimization_presets.md) — Specifies `apply_optimization_defaults` and how explicit `ProfileConfig` fields override presets.
- [Manifest Validation Errors (`E0401`–`E0405`)](manifest_errors.md) — Documents `E0402` (`DeprecatedInherits`) and `E0403` (`MissingReleaseProfile`).
- [Compilation Options](../inputs/compilation_options.md) — Consumes `ResolvedProfile` fields to configure compiler phases.
- [Project Builder](../bundling/project_builder.md) — Drives profile-scoped native builds, hooks, and packaging during `solix build`.

### Used By / Referenced From
- [Project Config Index](README.md) — Parent configuration group.
- [Toolchain Add Command](../../toolchain/commands/add.md) — Edits `profiles.<name>.dependencies` in `manifest.yaml`.
- [Toolchain Check Command](../../toolchain/commands/check.md) — Validates manifest profiles before running semantic checks.
- [Toolchain Compile Command](../../toolchain/commands/compile.md) — Resolves compile profiles from `manifest.yaml`.
- [Toolchain Build Command](../../toolchain/commands/build.md) — Resolves target profiles to drive packaged builds.
