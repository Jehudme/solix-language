# Composite Setup Action (`.github/actions/solix-setup`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | `.github/actions/solix-setup/action.yml` |
| **Last Verified** | `2026-12-03` |

## Summary
Reusable composite action configuring Rust toolchain, `Swatinem/rust-cache`, Python 3.12, Node.js, prebuilt CI binaries (`~/.cache/solix-ci-tools`), and bundled stdlib artifact caches cleanly across jobs.

> [!IMPORTANT]
> Third-party actions **MUST** pin full 40-character commit SHAs alongside exact version comments (`# vX.Y.Z`) enforced by `zizmor` and `GL-0014`.

## Trigger, Permissions & Execution Contract
* Reusable composite action configuring Rust toolchain, `Swatinem/rust-cache`, Python 3.12, Node.js, prebuilt CI binaries (`~/.cache/solix-ci-tools`), and bundled stdlib artifact caches cleanly across jobs.

---

## References

### Uses / Redirects To
- [Workflows Index](README.md) — Parent workflows group.
- [Verification Index](../verification/README.md) — CI gates executed.
- [Publishing Index](../publishing/README.md) — Release scripts executed.

### Used By / Referenced From
- [Workflows Index](README.md) — Parent workflows group.
