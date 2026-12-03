# Self-Contained Build Profiles

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/project.rs`](../../../../../crates/solix-common/src/project.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Specifies how named profiles (`release`, `debug`, `test`, or custom profiles) configure independent sources, dependencies, native targets, hooks, and optimization flags without inheritance.

> [!NOTE]
> Every profile under `profiles.<name>` resolves independently via `ResolvedProfile`; legacy `inherits:` keys are rejected (`E0402`). Default `release` baseline targets `Main::main` with `kind: executable` and `optimization_level: 3`.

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
