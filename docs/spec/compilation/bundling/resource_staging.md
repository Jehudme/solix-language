# Packaged Resources & `res://` URI Model

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-common/src/project.rs, libraries/solixlib/src/io/Resource.slx` |
| **Last Verified** | `2026-12-03` |

## Summary
Copies project `resources/` into `.slxp`, enforcing Zip-Slip traversal protection and serving runtime `res://` lookups inside extracted bundles with local filesystem fallback.

## Packaging Contract
* Copies project `resources/` into `.slxp`, enforcing Zip-Slip traversal protection and serving runtime `res://` lookups inside extracted bundles with local filesystem fallback.

---

## References

### Uses / Redirects To
- [Bundling Index](README.md) — Parent bundling group.
- [Manifest Schema](../project_config/manifest_schema.md) — Project build directives.
- [Solixlib Resource API](../../solixlib/io/resource.md) — Runtime `res://` reader.

### Used By / Referenced From
- [Bundling Index](README.md) — Parent bundling group.
