# Compile-Time Embedded Assets (`assets.rs`, `build.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/assets.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Embeds pre-built universal `solixlib` archives and staged offline HTML wiki portal bundles (`staged-offline-docs`) inside the `solix` executable via `build.rs`, materializing `$SOLIX_HOME/cache/wiki/v<version>/` on demand.

## CLI Component Contract
* Embeds pre-built universal `solixlib` archives and staged offline HTML wiki portal bundles (`staged-offline-docs`) inside the `solix` executable via `build.rs`, materializing `$SOLIX_HOME/cache/wiki/v<version>/` on demand.

---

## References

### Uses / Redirects To
- [CLI Core Index](README.md) — Parent CLI core group.

### Used By / Referenced From
- [CLI Core Index](README.md) — Parent CLI core group.
