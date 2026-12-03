# Project Manifest Schema (`manifest.yaml`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/project.rs`](../../../../../crates/solix-common/src/project.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Defines the canonical YAML 1.2 structure parsed into `ProjectManifest` (`configuration:`, `profiles:`, `native_library_checksums:`, `natives:`, hooks, and package metadata).

> [!IMPORTANT]
> Unknown root or profile keys trigger `E0404` (`#[serde(deny_unknown_fields)]`), while deprecated `inherits:` keys trigger `E0402` (`manifest.yaml` profiles are strictly self-contained).

## Top-Level Manifest Structure

```yaml
configuration:
  name: my_app
  version: "0.1.0"
  description: "Sample Solix project"
  license: "Apache-2.0"
  authors: ["Author Name"]

vars:
  opt_default: 3

profiles:
  release:
    kind: executable
    entrypoint: "Main::main"
    optimization_level: *opt_default
    sources: ["src"]
    pre_compile: []
    post_compile: []
    dependencies:
      solixlib: { version: "^3.3.0", profile: "release", visibility: "private" }
    natives: {}

native_library_checksums: {}
```

* **Required Sections Enforced:** `configuration:`, `profiles:` (must include `release` -> `E0403`), `dependencies`, `natives`, `pre_compile:`, `post_compile:`, and `native_library_checksums:`.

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
