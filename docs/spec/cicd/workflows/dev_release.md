# Rolling Dev Pre-Release Workflow (`dev-release.yml`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | `.github/workflows/dev-release.yml` |
| **Last Verified** | `2026-12-03` |

## Summary
Executes on `push` to `dev` (and `workflow_dispatch`): builds toolchain binaries & bundled `solixlib`, runs telemetry/benchmarks/coverage, generates UTC timestamp & merge PR header via `assemble_dev_release_notes.py`, and force-updates rolling `dev` tag & pre-release.

> [!IMPORTANT]
> Third-party actions **MUST** pin full 40-character commit SHAs alongside exact version comments (`# vX.Y.Z`) enforced by `zizmor` and `GL-0014`.

## Trigger, Permissions & Execution Contract
* Executes on `push` to `dev` (and `workflow_dispatch`): builds toolchain binaries & bundled `solixlib`, runs telemetry/benchmarks/coverage, generates UTC timestamp & merge PR header via `assemble_dev_release_notes.py`, and force-updates rolling `dev` tag & pre-release.

---

## References

### Uses / Redirects To
- [Workflows Index](README.md) — Parent workflows group.
- [Verification Index](../verification/README.md) — CI gates executed.
- [Publishing Index](../publishing/README.md) — Release scripts executed.

### Used By / Referenced From
- [Workflows Index](README.md) — Parent workflows group.
