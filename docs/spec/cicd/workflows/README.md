# GitHub Actions Workflows Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`.github/workflows/`](../../../../.github/workflows/), [`.github/actions/`](../../../../.github/actions/) |
| **Last Verified** | `2026-12-03` |

## Summary

This category specifies the five GitHub Actions workflows and one composite setup action that automate Solix validation, dependency maintenance, rolling nightly builds, and production releases. Every workflow operates under a least-privilege security posture: top-level `permissions:` default to `contents: read`, write scopes are granted only to the specific jobs that mutate PR comments, security events, tags, or branches, and all third-party actions are pinned to immutable 40-character commit SHAs enforced by `zizmor`.

The orchestration topology separates untrusted pull request execution from privileged repository mutations. Primary validation runs in [Continuous Integration Workflow (`ci.yml`)](ci.md) using the shared [Composite Setup Action (`solix-setup`)](solix_setup.md) to provision Rust, Cargo caches, Python, Node.js, and bundled libraries. Because external fork pull requests execute with read-only tokens, [Fork PR Discussion Sync Workflow (`pr-discussion-sync.yml`)](pr_discussion_sync.md) bridges the privilege gap via `workflow_run` to publish sticky risk, coverage, and benchmark reports. Similarly, [Dependabot Auto-Merge Workflow (`dependabot-auto-merge.yml`)](dependabot_auto_merge.md) uses `workflow_run` and `secrets.RELEASE_TOKEN` to approve, rebase, and auto-merge dependency updates safely without exposing `pull_request_target`.

> [!IMPORTANT]
> Production promotion follows a strict `dev -> master` topology defined in [Branching Conventions](../../../guidelines/branching-conventions.md). Continuous integration gates changes into `dev`, [Rolling Dev Pre-Release Workflow (`dev-release.yml`)](dev_release.md) publishes nightly snapshots on every push to `dev`, and [Production Release Workflow (`release.yml`)](production_release.md) promotes verified `dev` commits to `master` with immutable SemVer tags and crates.io releases.

## Workflows

The diagram below summarizes how pull requests, `dev` trunk merges, and manual maintainer dispatches flow across the five workflows and the shared `solix-setup` action.

```mermaid
flowchart LR
    PR["PR targeting dev"] --> CI["ci.yml"]
    CI -->|"workflow_run (fork PR)"| SYNC["pr-discussion-sync.yml"]
    CI -->|"workflow_run (Dependabot)"| DEP["dependabot-auto-merge.yml"]
    DEV["push to dev"] --> DEP
    DEV --> DEVREL["dev-release.yml"]
    DISP["workflow_dispatch"] --> REL["release.yml (dev -> master)"]
    SETUP["solix-setup action"] -.-> CI
    SETUP -.-> DEVREL
    SETUP -.-> REL
```

The table below indexes every workflow and composite action specification in this directory, along with its primary trigger surface and operational scope.

| Subject | Source File | Primary Triggers & Operational Scope | Specification |
| :--- | :--- | :--- | :--- |
| **Continuous Integration** | `.github/workflows/ci.yml` | `pull_request` (`dev`), weekly `schedule`, `workflow_dispatch`; path gating, security/CodeQL, lint/docs, 3-OS test matrix, coverage, and PR benchmarks | [ci.md](ci.md) |
| **Composite Setup Action** | `.github/actions/solix-setup/action.yml` | Composite action configuring Rust, `Swatinem/rust-cache`, Python 3.12, Node.js 22, and bundled `.slxp`/`.slxarc` caches | [solix_setup.md](solix_setup.md) |
| **Rolling Dev Pre-Release** | `.github/workflows/dev-release.yml` | `push` (`dev`), `workflow_dispatch`; Linux release/debug builds, telemetry benchmarks, coverage, and rolling `dev` tag/pre-release update | [dev_release.md](dev_release.md) |
| **Production Release** | `.github/workflows/release.yml` | `workflow_dispatch`; CI check verification, SemVer bump, `dev -> master` promotion, crates.io publish, `cargo-dist` installers, GitHub Release, Wiki sync, and `master -> dev` sync | [production_release.md](production_release.md) |
| **Fork PR Discussion Sync** | `.github/workflows/pr-discussion-sync.yml` | `workflow_run` (`Solix Continuous Integration` completed); downloads fork PR artifacts and upserts sticky comments and `sensitive` labels | [pr_discussion_sync.md](pr_discussion_sync.md) |
| **Dependabot Auto-Merge** | `.github/workflows/dependabot-auto-merge.yml` | `workflow_run` (`Solix Continuous Integration` completed), `push` (`dev`), `workflow_dispatch`; approves, arms `--auto --squash`, and rebases behind Dependabot PRs | [dependabot_auto_merge.md](dependabot_auto_merge.md) |

---

## References

### Uses / Redirects To
- [Continuous Integration Workflow (`ci.yml`)](ci.md) — Specifies the primary PR, scheduled, and manual validation DAG.
- [Composite Setup Action (`solix-setup`)](solix_setup.md) — Specifies the shared composite environment and cache provisioning action.
- [Rolling Dev Pre-Release Workflow (`dev-release.yml`)](dev_release.md) — Specifies the automated rolling `dev` pre-release pipeline.
- [Production Release Workflow (`release.yml`)](production_release.md) — Specifies the maintainer-dispatched `dev -> master` production release pipeline.
- [Fork PR Discussion Sync Workflow (`pr-discussion-sync.yml`)](pr_discussion_sync.md) — Specifies privileged `workflow_run` comment and label synchronization for fork PRs.
- [Dependabot Auto-Merge Workflow (`dependabot-auto-merge.yml`)](dependabot_auto_merge.md) — Specifies `RELEASE_TOKEN`-authenticated approval, auto-merge arming, and branch updates for Dependabot PRs.
- [PR & Release Governance](../../../guidelines/pr-and-release-governance.md) — Normative `GL-0014` policy governing CI gates, SHA pinning, and release promotion.
- [Branching Conventions](../../../guidelines/branching-conventions.md) — Defines the `dev -> master` branch topology enforced by CI and release workflows.

### Used By / Referenced From
- [CICD Index](../README.md) — Parent CICD specification catalog.
- [Verification Index](../verification/README.md) — Documents the verification scripts invoked across `ci.yml` and `release.yml`.
- [Benchmarks Index](../benchmarks/README.md) — Documents the benchmark harness invoked by `ci.yml`, `dev-release.yml`, and `release.yml`.
- [Publishing Index](../publishing/README.md) — Documents the build, release train, docs portal, and wiki sync scripts invoked by `dev-release.yml` and `release.yml`.
