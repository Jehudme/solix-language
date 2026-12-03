# Fork PR Discussion Sync Workflow (`pr-discussion-sync.yml`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | `.github/workflows/pr-discussion-sync.yml` |
| **Last Verified** | `2026-12-03` |

## Summary
Triggers on `workflow_run` completion of `Solix Continuous Integration` for external fork PRs (`head_repository != repository`), downloading uploaded Markdown artifacts (`pr-risk-audit`, `pr-benchmark-report`, `pr-coverage-report`) and upserting sticky comments + `sensitive` labels cleanly.

> [!IMPORTANT]
> Third-party actions **MUST** pin full 40-character commit SHAs alongside exact version comments (`# vX.Y.Z`) enforced by `zizmor` and `GL-0014`.

## Trigger, Permissions & Execution Contract
* Triggers on `workflow_run` completion of `Solix Continuous Integration` for external fork PRs (`head_repository != repository`), downloading uploaded Markdown artifacts (`pr-risk-audit`, `pr-benchmark-report`, `pr-coverage-report`) and upserting sticky comments + `sensitive` labels cleanly.

---

## References

### Uses / Redirects To
- [Workflows Index](README.md) — Parent workflows group.
- [Verification Index](../verification/README.md) — CI gates executed.
- [Publishing Index](../publishing/README.md) — Release scripts executed.

### Used By / Referenced From
- [Workflows Index](README.md) — Parent workflows group.
