# Cross-Compilation & Container Matrix

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/commands/build.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Expands `--platform` specifiers (`linux`, `macos`, `windows`, `all`, `host`, explicit target triples) via Docker `cross`, `dockcross`, and `osxcross` (`APPLE_DARWIN_CROSS_IMAGE`) containers (`docker: true` default).

## Packaging Contract
* Expands `--platform` specifiers (`linux`, `macos`, `windows`, `all`, `host`, explicit target triples) via Docker `cross`, `dockcross`, and `osxcross` (`APPLE_DARWIN_CROSS_IMAGE`) containers (`docker: true` default).

---

## References

### Uses / Redirects To
- [Bundling Index](README.md) — Parent bundling group.
- [Manifest Schema](../project_config/manifest_schema.md) — Project build directives.

### Used By / Referenced From
- [Bundling Index](README.md) — Parent bundling group.
