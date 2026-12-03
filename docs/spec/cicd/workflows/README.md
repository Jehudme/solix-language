# GitHub Actions Workflows Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`.github/workflows/`](../../../../../.github/workflows/), [`.github/actions/`](../../../../../.github/actions/) |
| **Last Verified** | `2026-12-03` |

## Summary
Specifies all repository workflows, triggers, secrets, permissions, and shared composite actions.

## Workflows

- [Continuous Integration Workflow (`ci.yml`)](ci.md) — `pull_request` -> `dev`, `push` -> `dev`/`master`, weekly cron, & `workflow_dispatch`. Stages: path detection 
- [Composite Setup Action (`.github/actions/solix-setup`)](solix_setup.md) — Reusable composite action configuring Rust toolchain, `Swatinem/rust-cache`, Python 3.12, Node.js, prebuilt CI
- [Rolling Dev Pre-Release Workflow (`dev-release.yml`)](dev_release.md) — Executes on `push` to `dev` (and `workflow_dispatch`): builds toolchain binaries & bundled `solixlib`, runs te
- [Production Release Workflow (`release.yml`)](production_release.md) — Maintainer-dispatched release pipeline promoting `dev -> master`: validates SemVer, runs cargo/project version
- [Fork PR Discussion Sync Workflow (`pr-discussion-sync.yml`)](pr_discussion_sync.md) — Triggers on `workflow_run` completion of `Solix Continuous Integration` for external fork PRs (`head_repositor
- [Dependabot Auto-Merge & Rebase Workflow (`dependabot-auto-merge.yml`)](dependabot_auto_merge.md) — Triggers on `workflow_run` (`Solix Continuous Integration`), `push` (`dev`), and `workflow_dispatch` (avoiding

---

## References

### Uses / Redirects To
- [Continuous Integration Workflow (`ci.yml`)](ci.md) — `pull_request` -> `dev`, `push` -> `dev`/`master`, weekly cron, & `workflow_dispatch`. Sta
- [Composite Setup Action (`.github/actions/solix-setup`)](solix_setup.md) — Reusable composite action configuring Rust toolchain, `Swatinem/rust-cache`, Python 3.12, 
- [Rolling Dev Pre-Release Workflow (`dev-release.yml`)](dev_release.md) — Executes on `push` to `dev` (and `workflow_dispatch`): builds toolchain binaries & bundled
- [Production Release Workflow (`release.yml`)](production_release.md) — Maintainer-dispatched release pipeline promoting `dev -> master`: validates SemVer, runs c
- [Fork PR Discussion Sync Workflow (`pr-discussion-sync.yml`)](pr_discussion_sync.md) — Triggers on `workflow_run` completion of `Solix Continuous Integration` for external fork 
- [Dependabot Auto-Merge & Rebase Workflow (`dependabot-auto-merge.yml`)](dependabot_auto_merge.md) — Triggers on `workflow_run` (`Solix Continuous Integration`), `push` (`dev`), and `workflow
- [PR & Release Governance](../../../guidelines/pr-and-release-governance.md) — Normative `GL-0014` CI policy.
- [Branching Conventions](../../../guidelines/branching-conventions.md) — `dev -> master` topology.

### Used By / Referenced From
- [CICD Index](../README.md) — Parent CICD tree.
- [Verification Index](../verification/README.md) — Gates invoked by workflows.
- [Benchmarks Index](../benchmarks/README.md) — Benchmark steps invoked by CI & Dev Release.
- [Publishing Index](../publishing/README.md) — Publishing steps invoked by Dev & Production Release.
