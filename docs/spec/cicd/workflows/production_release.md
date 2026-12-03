# Production Release Workflow (`release.yml`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | `.github/workflows/release.yml` |
| **Last Verified** | `2026-12-03` |

## Summary
Maintainer-dispatched release pipeline promoting `dev -> master`: validates SemVer, runs cargo/project version bumps (`prepare_release_train.py`), builds multi-target `.slxp` stdlib, cross-platform installers, creates immutable `vX.Y.Z` tag/release, publishes crates, mirrors GitHub Wiki, and syncs release commit back to `dev`.

> [!IMPORTANT]
> Third-party actions **MUST** pin full 40-character commit SHAs alongside exact version comments (`# vX.Y.Z`) enforced by `zizmor` and `GL-0014`.

## Trigger, Permissions & Execution Contract
* Maintainer-dispatched release pipeline promoting `dev -> master`: validates SemVer, runs cargo/project version bumps (`prepare_release_train.py`), builds multi-target `.slxp` stdlib, cross-platform installers, creates immutable `vX.Y.Z` tag/release, publishes crates, mirrors GitHub Wiki, and syncs release commit back to `dev`.

---

## References

### Uses / Redirects To
- [Workflows Index](README.md) — Parent workflows group.
- [Verification Index](../verification/README.md) — CI gates executed.
- [Publishing Index](../publishing/README.md) — Release scripts executed.

### Used By / Referenced From
- [Workflows Index](README.md) — Parent workflows group.
