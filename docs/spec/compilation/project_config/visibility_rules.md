# Dependency Transitive Visibility (`private` vs `public`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/project.rs`](../../../../../crates/solix-common/src/project.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Governs whether a package's dependencies become importable by downstream consumers and prevents private-type leakage in exported signatures (`E0327`, `E0328`).

* **`private` (default):** Available exclusively to modules compiled within the declaring package (`visible_packages` excludes downstream dependents); exporting a type from a `private` dependency triggers `E0327`/`E0328`.
* **`public`:** Re-exported transitively so downstream packages importing this library can import and type-check public types from the upstream dependency (`solix add pkg --visibility public`).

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
