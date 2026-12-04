# Fork PR Discussion Sync Workflow (`pr-discussion-sync.yml`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`.github/workflows/pr-discussion-sync.yml`](../../../../.github/workflows/pr-discussion-sync.yml) |
| **Last Verified** | `2026-12-03` |

## Summary

The Fork PR Discussion Sync workflow (`.github/workflows/pr-discussion-sync.yml`, named `Pull Request Discussion Sync`) synchronizes sticky PR comments and `sensitive` labels for pull requests opened from external forks. When [Continuous Integration Workflow (`ci.yml`)](ci.md) runs on a fork PR, GitHub Actions downgrades `GITHUB_TOKEN` to read-only permissions, blocking `ci.yml` from calling `gh api` or `gh pr edit` to post risk advisories, coverage summaries, or benchmark comparisons.

To preserve least-privilege security without using `pull_request_target`, `ci.yml` writes Markdown and JSON reports into workflow artifacts (`pr-risk-audit`, `pr-benchmark-report`, and `pr-coverage-report`) and exits cleanly. Once `Solix Continuous Integration` finishes, `pr-discussion-sync.yml` fires in a trusted repository context via `workflow_run`, downloads those artifacts, and upserts or deletes the corresponding sticky comments and labels on the fork PR.

> [!CAUTION]
> Because `pr-discussion-sync.yml` executes with `pull-requests: write` and `issues: write` after an untrusted fork workflow run, it **MUST NOT** execute any downloaded scripts or binaries; it reads only static `.txt`, `.json`, and `.md` data files via Python's `pathlib` and `json` modules.

## Triggers, Permissions & Concurrency

The workflow triggers on `workflow_run` completion of `Solix Continuous Integration` and filters strictly to external fork pull requests so same-repo PRs (already updated inline by `ci.yml`) are skipped.

```yaml
on:
  # zizmor: ignore[dangerous-triggers]
  workflow_run:
    workflows: [Solix Continuous Integration]
    types: [completed]

permissions:
  contents: read

jobs:
  sync-pr-discussion:
    if: >-
      github.event.workflow_run.event == 'pull_request'
      && github.event.workflow_run.head_repository.full_name != github.repository
    runs-on: ubuntu-latest
    permissions:
      contents: read
      pull-requests: write
      issues: write
```

Its `run-name` renders `PR Discussion Sync | Run #${{ github.event.workflow_run.id }}`.

## Artifact Ingestion & Sticky Comment Reconciliation

`sync-pr-discussion` downloads all artifacts from the triggering run via `gh run download "$WORKFLOW_RUN_IDENTIFIER" --dir "$TARGET_DIRECTORY" || true`. It discovers the PR number from any `**/pr_number.txt` artifact file, falling back to `github.event.workflow_run.pull_requests[0].number` (exiting `0` if none is numeric).

After fetching existing comments via `gh api --paginate repos/${REPOSITORY_NAME}/issues/${pull_request_number}/comments`, it reconciles three artifact directories independently:

| Artifact Directory | Files Read | Sticky Marker | Reconciliation Behavior |
| :--- | :--- | :--- | :--- |
| `pr-risk-audit` | `report.json`, `advisory.md` | `<!-- solix-pr-risk-audit -->` | When `has_sensitive_changes` is true, adds `labels` and upserts comment; when false, removes `labels` and deletes obsolete comment |
| `pr-benchmark-report` | `report.md` | `<!-- solix-pr-benchmark -->` | Wraps Markdown under `## PR Benchmark Report (vs dev)` and upserts sticky comment |
| `pr-coverage-report` | `coverage.md` | `<!-- solix-pr-coverage -->` | Upserts sticky coverage summary comment directly |

## Failure Modes & Operational Boundaries

Each artifact block (`pr-risk-audit`, `pr-benchmark-report`, `pr-coverage-report`) and every `gh api` mutation is wrapped in its own exception handler. If an artifact is absent (for example, `pr-benchmark-report` is not uploaded on `docs_only` PRs or `pr-coverage-report` is absent when `lint-and-docs` fails) or if a single GitHub API request fails, the script logs `[ERROR]` or `[WARNING]` and continues processing remaining artifacts without failing the synchronization run.

---

## References

### Uses / Redirects To
- [Workflows Index](README.md) — Parent category index for all GitHub Actions workflows.
- [Continuous Integration Workflow (`ci.yml`)](ci.md) — Produces and uploads `pr-risk-audit`, `pr-coverage-report`, and `pr-benchmark-report` artifacts during fork PR runs.
- [PR Risk Audit](../verification/pr_risk_audit.md) — Generates `report.json` and `advisory.md` consumed by `sync-pr-discussion`.
- [Coverage Gate](../verification/coverage_gate.md) — Generates `coverage.md` with the `<!-- solix-pr-coverage -->` marker.
- [Benchmark Comparison](../benchmarks/comparison.md) — Generates `report.md` wrapped with `<!-- solix-pr-benchmark -->`.

### Used By / Referenced From
- [Workflows Index](README.md) — Lists `pr-discussion-sync.yml` as the fork PR comment and label synchronization workflow.
- [Continuous Integration Workflow (`ci.yml`)](ci.md) — Delegates fork PR comment and label mutations to `pr-discussion-sync.yml`.
