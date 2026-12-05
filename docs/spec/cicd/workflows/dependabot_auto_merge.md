# Dependabot Auto-Merge Workflow (`dependabot-auto-merge.yml`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`.github/workflows/dependabot-auto-merge.yml`](../../../../.github/workflows/dependabot-auto-merge.yml) |
| **Last Verified** | `2026-12-03` |

## Summary

The Dependabot Auto-Merge workflow (`.github/workflows/dependabot-auto-merge.yml`, named `Dependabot Auto-Merge`) automates review approval, auto-merge arming, and branch synchronization for open Dependabot pull requests targeting `dev`. Under the repository's branch protection policy (`strict_required_status_checks_policy`), pull requests cannot merge until they are approved by a maintainer-authorized token, pass all required CI checks, and remain up to date with `dev`. Because Dependabot PRs arrive from automated branches and frequently fall `BEHIND` after another PR merges into `dev`, this workflow keeps dependency updates moving without manual maintainer intervention.

Rather than using `pull_request_target` (which `zizmor` flags as a dangerous trigger when combined with privileged tokens), the workflow triggers on `workflow_run` completion of `Solix Continuous Integration`, `push` to `dev`, and manual `workflow_dispatch`. It authenticates all `gh pr` mutations with `secrets.RELEASE_TOKEN` so approvals and auto-merge requests satisfy branch protection rules that ignore actions performed by `github-actions[bot]` via `GITHUB_TOKEN`.

> [!IMPORTANT]
> The `workflow_run:` trigger carries `# zizmor: ignore[dangerous-triggers]` because the workflow never checks out PR code or downloads untrusted artifacts; it inspects only pull request metadata returned by `gh pr list --author "app/dependabot"`.

## Triggers, Permissions & Concurrency

The workflow listens to three events so Dependabot PRs are evaluated both when CI completes and when new commits land on `dev`. No concurrency block is declared, allowing independent idempotent evaluations.

```yaml
on:
  # zizmor: ignore[dangerous-triggers]
  workflow_run:
    workflows: [Solix Continuous Integration]
    types: [completed]
  push:
    branches: [dev]
  workflow_dispatch:

permissions:
  contents: read

jobs:
  approve-and-arm-automerge:
    if: >-
      github.event_name != 'workflow_run'
      || (github.event.workflow_run.event == 'pull_request' && github.event.workflow_run.conclusion == 'success')
    runs-on: ubuntu-latest
    permissions:
      contents: read
      pull-requests: write
```

Its `run-name` renders `Dependabot Auto-Merge | ${{ github.event_name }}`.

## Job Execution & Branch Synchronization

`approve-and-arm-automerge` checks out nothing and authenticates with `GH_TOKEN: ${{ secrets.RELEASE_TOKEN }}`. If `GH_TOKEN` is empty (such as in forks), it logs `::warning::RELEASE_TOKEN secret is unavailable; skipping automated approval and merge.` and exits `0`.

Otherwise, it queries `gh pr list --base dev --author "app/dependabot" --state open` for non-draft PRs (`isDraft == false`) and evaluates three idempotent gates per PR:

| Gate Condition | Action Executed | Fallback / Guard |
| :--- | :--- | :--- |
| `reviewDecision != "APPROVED"` | `gh pr review <N> --approve --body "..."` | `\|\| true` (continues loop) |
| `autoMergeRequest == null` | `gh pr merge <N> --auto --squash --delete-branch` | `\|\| true` (continues loop) |
| `mergeStateStatus == "BEHIND"` and `mergeable == "CONFLICTING"` | `gh pr comment <N> --body "@dependabot rebase"` | `\|\| true` (continues loop) |
| `mergeStateStatus == "BEHIND"` and not `CONFLICTING` | `gh pr update-branch <N>` | Falls back to commenting `@dependabot rebase \|\| true` |

> [!NOTE]
> Every `gh pr` mutation uses `|| true` so a transient permission or race condition on one Dependabot PR does not prevent the loop from evaluating and updating subsequent open Dependabot PRs.

## Failure Modes & Operational Boundaries

If `secrets.RELEASE_TOKEN` is missing or revoked, automated approvals and auto-merges degrade gracefully to a warning without failing CI status checks. Because the job filters strictly on `--author "app/dependabot"` and `--base dev`, contributor pull requests and `master`-targeted PRs are never touched.

---

## References

### Uses / Redirects To
- [Workflows Index](README.md) — Parent category index for all GitHub Actions workflows.
- [Continuous Integration Workflow (`ci.yml`)](ci.md) — Emits the `Solix Continuous Integration` `workflow_run` completion events that trigger Dependabot evaluation.
- [Dependabot Configuration](../verification/dependabot_config.md) — Defines the Cargo, npm, and GitHub Actions update schedules that open Dependabot PRs.
- [PR & Release Governance](../../../guidelines/pr-and-release-governance.md) — Normative `GL-0014` policy covering `strict_required_status_checks_policy` and `RELEASE_TOKEN`.

### Used By / Referenced From
- [Workflows Index](README.md) — Lists `dependabot-auto-merge.yml` as the automated dependency maintenance workflow.
