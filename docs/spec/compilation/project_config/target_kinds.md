# Compilation Target Kinds (`executable` vs `library`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/project.rs`](../../../../../crates/solix-common/src/project.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Controls whether compilation preserves full exported API metadata (`library`) or prunes unreachable declarations (`executable`) via `TargetKind`.

| Target Kind | `embed_ast` Default | `strip_dead_code` Default | Primary Contract |
| :--- | :--- | :--- | :--- |
| **`executable`** | `false` | `opt_level >= 2` | Requires resolvable entrypoint (`Main::main` / `--entry`) |
| **`library`** | `true` | `false` | Preserves public/internal AST APIs (`E0325` if library lacks AST) |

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
