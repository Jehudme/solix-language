# Dependency Requirement Syntax

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/solver.rs`](../../../../../crates/solix-common/src/solver.rs), [`crates/solix-common/src/project.rs`](../../../../../crates/solix-common/src/project.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Defines structured YAML dependency entries and CLI `--deps` requirement strings supporting version constraints, profile selection, SHA-256 pins, and visibility.

## CLI & YAML Requirement Forms

* **YAML Table Form (`manifest.yaml`):**
  ```yaml
  dependencies:
    helper_pkg:
      version: "^1.2.0"
      profile: "release"
      visibility: "public"
  ```
* **CLI Specifier Syntax (`DependencyRequirement`):** `<name>@<version>[#<profile>][#sha256:<hex>][:<public|private>]`
  * Defaults to `"release"` profile and `private` visibility when omitted.

---

## References

### Uses / Redirects To
- [Dependency System Index](README.md) — Parent dependency group.
- [Package Solver](solver.md) — Resolves parsed requirement structs.
- [Visibility Rules](../project_config/visibility_rules.md) — Transitive export behavior.

### Used By / Referenced From
- [Dependency System Index](README.md) — Parent group.
- [Toolchain Add Command](../../toolchain/commands/add.md) — Parses dependency specifiers.
- [Toolchain Compile Command](../../toolchain/commands/compile.md) — Parses `--deps` inputs.
