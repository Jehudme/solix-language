# Compilation Target Kinds (`executable` vs `library`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/project.rs`](../../../../crates/solix-common/src/project.rs), [`crates/solix-common/src/bytecode/manifest.rs`](../../../../crates/solix-common/src/bytecode/manifest.rs), [`crates/solix-compilation/src/manifest.rs`](../../../../crates/solix-compilation/src/manifest.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Compilation target kinds control whether a Solix build produces a standalone runnable application (`executable`) or an importable reusable module (`library`). Represented by `TargetKind` in `solix-common`, this setting directly governs two critical compilation behaviors in `ResolvedProfile::apply_target_kind_defaults`: whether the serialized export AST (`SLXAST01`) is embedded into the `.slxb` binary, and whether unreachable declarations are pruned by dead-code elimination prior to emission.

Separating `executable` and `library` contracts prevents libraries from accidentally stripping public APIs that have no local caller, while allowing release executables to shed unused classes, methods, and functions for smaller, faster binaries. At the same time, it enforces an explicit boundary on downstream imports: a package cannot be imported as a dependency unless its compiled binary carries exported AST metadata.

> [!IMPORTANT]
> Importing a dependency compiled without exported AST metadata (such as a default `executable` binary or a library built with `embed_ast: false`) fails during semantic binding with `E0325` (`BindingError::DependencyMissingExportedAst`).

Both `manifest.yaml` profiles (`profiles.<name>.kind`) and CLI overrides (`--kind`) resolve onto `TargetKind`, with `Executable` acting as the `#[default]` variant when `kind` is omitted.

## TargetKind Representation and Parsing

In `crates/solix-common/src/bytecode/manifest.rs`, `TargetKind` is defined as a two-variant enum: `Executable` (serialized as `"executable"`, the `#[default]` variant) and `Library` (serialized as `"library"`). `TargetKind::as_str` returns the canonical lowercase string `"executable"` or `"library"`, while `TargetKind::parse_str` accepts `"executable"`, `"exe"`, or `"bin"` for `TargetKind::Executable`, and `"library"` or `"lib"` for `TargetKind::Library` (case-insensitively after trimming whitespace).

During profile resolution in `ProjectManifest::resolve_profile`, `user_config.kind.unwrap_or(TargetKind::Executable)` is passed to `ResolvedProfile::apply_target_kind_defaults` immediately after `apply_optimization_defaults`. Explicit profile booleans `embed_ast` and `strip_dead_code` may still override the target-kind defaults if specified in `manifest.yaml`.

## Executable Contracts and Dead-Code Stripping

When `TargetKind::Executable` is active, `apply_target_kind_defaults` sets `embed_ast = false` and sets `strip_dead_code = self.opt_level >= 2`. Because executables are meant to be invoked directly rather than imported by other Solix packages, omitting `SLXAST01` keeps `.slxb` artifacts compact.

When `strip_dead_code` is enabled (`opt_level >= 2` unless overridden), the compiler prunes declarations that are unreachable from the resolved entrypoint (`Main::main` by default, `TestRunner::test` for `test` profiles, or a custom `entrypoint` / `--entry` symbol). Consequently, an `executable` target requires a resolvable entrypoint method to anchor reachability analysis and VM execution.

## Library Contracts and Exported AST Preservation

When `TargetKind::Library` is active, `apply_target_kind_defaults` sets `embed_ast = true` and `strip_dead_code = false`. Furthermore, in `ProjectManifest::resolve_profile`, if `user_config.entrypoint` is `None`, `resolved.entrypoint` is cleared to `None` so library builds do not require a `Main::main` entrypoint (though a library may still specify an explicit `entrypoint` if it is also intended to be runnable).

Setting `embed_ast = true` directs the emitter to serialize the package's `ExportManifest` into the `SLXAST01` section of the `.slxb` binary, preserving exported generic templates, static variables, enums, top-level functions, classes, interfaces, fields, and non-private methods (destructors and `private` methods are excluded). When a downstream project imports that library, `manifest_to_source` in `crates/solix-compilation/src/manifest.rs` reconstructs compilable `extern` Solix interface declarations (`<package_name>@<version>.slx`) from the embedded `ExportManifest`. If a downstream package attempts to import an artifact whose `SLXAST01` metadata is absent, the binder emits `E0325` (`DependencyMissingExportedAst`), instructing the developer to recompile the dependency with `kind: library` or `embed_ast: true`.

---

## References

### Uses / Redirects To
- [Project Config Index](README.md) — Parent configuration category indexing target kinds alongside schema, profiles, presets, visibility, and errors.
- [Self-Contained Build Profiles](profiles.md) — Explains how `resolve_profile` applies `apply_target_kind_defaults` and clears `entrypoint` for libraries.
- [Optimization Level Presets (`0..=3`)](optimization_presets.md) — Explains how `opt_level >= 2` interacts with `strip_dead_code` for `executable` targets.
- [Manifest Validation Errors (`E0401`–`E0405`)](manifest_errors.md) — Documents manifest-level schema errors when configuring `kind:` in `manifest.yaml`.
- [Compilation Options](../inputs/compilation_options.md) — Carries `target_kind`, `embed_ast`, and `strip_dead_code` into the compiler pipeline.
- [Project Builder](../bundling/project_builder.md) — Orchestrates packaging of `executable` and `library` targets into `.slxp` containers.

### Used By / Referenced From
- [Project Config Index](README.md) — Parent configuration group.
- [Toolchain Add Command](../../toolchain/commands/add.md) — Adds library dependencies whose `SLXAST01` exports are consumed during compilation.
- [Toolchain Check Command](../../toolchain/commands/check.md) — Validates profile target kinds during manifest checking.
- [Toolchain Compile Command](../../toolchain/commands/compile.md) — Accepts `--kind` overrides and resolves `TargetKind` defaults.
- [Toolchain Build Command](../../toolchain/commands/build.md) — Produces `.slxp` archives configured as `executable` or `library`.
