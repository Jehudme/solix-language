# `.slxp` Package Container Format

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-common/src/project.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Standard ZIP archive bundling root `binaries.slxb`, pruned active-profile `manifest.yaml`, platform-indexed native shared libraries under `bin/<target_triple>/`, and `resources/`.

## Packaging Contract
* Standard ZIP archive bundling root `binaries.slxb`, pruned active-profile `manifest.yaml`, platform-indexed native shared libraries under `bin/<target_triple>/`, and `resources/`.

---

## References

### Uses / Redirects To
- [Bundling Index](README.md) — Parent bundling group.
- [Manifest Schema](../project_config/manifest_schema.md) — Project build directives.
- [Runtime FFI Native Loader](../../runtime/ffi/native_loader.md) — Runtime library loading.

### Used By / Referenced From
- [Bundling Index](README.md) — Parent bundling group.
