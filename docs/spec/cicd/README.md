# CICD Specifications Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`.github/`](../../../../.github/), [`scripts/`](../../../../scripts/) |
| **Last Verified** | `2026-12-03` |

## Summary
Indexes all GitHub Actions workflows, CI security & documentation gates, performance benchmark runners, and automated release/publishing scripts.

## CICD Domains

| Group | Scope | Link |
| :--- | :--- | :--- |
| **Workflows** | `ci.yml`, `dev-release.yml`, `release.yml`, `pr-discussion-sync.yml`, `dependabot-auto-merge.yml` & `solix-setup` | [workflows/README.md](workflows/README.md) |
| **Verification** | Path gating, risk audit, doc/link/sync verifiers, coverage, FFI/stdlib/CLI test runners & Dependabot | [verification/README.md](verification/README.md) |
| **Benchmarks** | Cross-language & self-comparison benchmark harness, workloads & Markdown reporters | [benchmarks/README.md](benchmarks/README.md) |
| **Publishing** | Default library Docker builds, bundle merger, version bump, release train, notes, HTML portal & wiki sync | [publishing/README.md](publishing/README.md) |

---

## References

### Uses / Redirects To
- [Workflows Index](workflows/README.md) — All GitHub Actions workflows & shared setup action.
- [Verification Index](verification/README.md) — CI gates, auditors & Python test runners.
- [Benchmarks Index](benchmarks/README.md) — Cross-language & PR performance benchmarks.
- [Publishing Index](publishing/README.md) — Build, release & documentation site publishing scripts.
- [Engineering Guidelines](../../guidelines/README.md) — Contributor governance rules (`GL-0001`–`GL-0014`).

### Used By / Referenced From
- [CICD Architecture](../../architecture/cicd.md) — Parent domain architecture.
- [Specifications Hub](../README.md) — Top-level specifications tree.
- [Workflows Index](workflows/README.md) — Child group.
- [Verification Index](verification/README.md) — Child group.
- [Benchmarks Index](benchmarks/README.md) — Child group.
- [Publishing Index](publishing/README.md) — Child group.
