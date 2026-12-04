# Dependabot Update & Grouping Policy (`.github/dependabot.yml`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`.github/dependabot.yml`](../../../../.github/dependabot.yml) |
| **Last Verified** | `2026-12-03` |

## Summary

The Dependabot configuration in [`.github/dependabot.yml`](../../../../.github/dependabot.yml) governs automated dependency maintenance across Solix's three package ecosystems: Rust (`cargo`), CI automation (`github-actions`), and the VS Code extension (`npm` under `/editors/vscode`). Every ecosystem targets the `dev` integration branch on a weekly Monday schedule and enforces a mandatory 7-day release cooldown (`cooldown.default-days: 7`) so newly published upstream versions mature before pull requests are opened, reducing exposure to compromised or yanked releases.

To prevent pull-request churn and avoid split-version conflicts across tightly coupled crates or actions, Dependabot consolidates related packages into named update groups and caps concurrent open pull requests per ecosystem. Pull requests opened under this policy carry standardized priority and governance labels (`dependencies`, `P2`, and `sensitive` for Cargo and GitHub Actions) and conventional commit prefixes (`chore(deps)` or `ci(deps)`), allowing downstream automation in [Dependabot Auto-Merge](../workflows/dependabot_auto_merge.md) and the [Code-to-Doc Sync & `GL-0011` Gate](doc_sync_gate.md) to classify, exempt, and merge routine bumps cleanly.

> [!NOTE]
> Because `dev` enforces `strict_required_status_checks_policy`, Dependabot pull requests that touch only lockfiles, dependency tables, or 40-character action SHAs are automatically exempted from documentation-sync requirements by `is_pure_dependency_bump_diff` in [doc_sync_gate.md](doc_sync_gate.md).

## Ecosystem Schedules, Cooldowns, and Concurrency Limits

All three update blocks in `.github/dependabot.yml` use schema `version: 2`, target `target-branch: "dev"`, run on `interval: "weekly"` every `day: "monday"`, and apply `cooldown.default-days: 7`. Waiting seven days after an upstream release ensures security advisories, broken builds, or supply-chain compromises have time to surface before Solix's CI evaluates the update.

The `cargo` ecosystem monitors the workspace root directory (`/`) with `open-pull-requests-limit: 10`, reflecting the larger dependency graph of the compiler, Cranelift JIT backend, and CLI toolchain. The `github-actions` ecosystem also monitors `/` with a tighter `open-pull-requests-limit: 5`, while the `npm` ecosystem scopes specifically to `directory: "/editors/vscode"` with `open-pull-requests-limit: 5` so extension dependencies are isolated from the repository root.

> [!IMPORTANT]
> Targeting `dev` rather than `master` ensures every dependency update passes the full [CI Workflow](../workflows/ci.md) and soaks on the integration branch before reaching a production release train.

## Grouping, Exclusions, and Supply-Chain Labeling

Dependabot groups related packages into atomic pull requests so coupled interfaces upgrade together rather than failing individual builds:

| Ecosystem | Directory | Group Name | Matched Patterns | Commit Prefix | Labels |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `cargo` | `/` | `cranelift` | `cranelift*` | `chore(deps)` | `dependencies`, `sensitive`, `P2` |
| `cargo` | `/` | `clap` | `clap*` | `chore(deps)` | `dependencies`, `sensitive`, `P2` |
| `cargo` | `/` | `serde` | `serde*` | `chore(deps)` | `dependencies`, `sensitive`, `P2` |
| `github-actions` | `/` | `codeql-action` | `github/codeql-action*` | `ci(deps)` | `dependencies`, `sensitive`, `P2` |
| `github-actions` | `/` | `actions-core` | `actions/*` | `ci(deps)` | `dependencies`, `sensitive`, `P2` |
| `github-actions` | `/` | `security-tools` | `zizmorcore/*`, `rhysd/*`, `EmbarkStudios/*`, `rustsec/*` | `ci(deps)` | `dependencies`, `sensitive`, `P2` |
| `npm` | `/editors/vscode` | `vscode-lsp-client` | `vscode-languageclient*`, `vscode-languageserver*` | `chore(deps)` | `dependencies`, `P2` |
| `npm` | `/editors/vscode` | `typescript-and-types` | `typescript`, `@types/*` | `chore(deps)` | `dependencies`, `P2` |

In the `cargo` ecosystem, `bincode` versions `>= 2.0.0` are explicitly ignored (`ignore: [{dependency-name: "bincode", versions: [">= 2.0.0"]}]`) to prevent major-version serialization breakage across bytecode and metadata codecs. Cargo and GitHub Actions updates are tagged with `sensitive` in addition to `dependencies` and `P2`, matching the supply-chain and CI-workflow risk tiers audited by the [Non-Blocking CODEOWNERS Risk Auditor](pr_risk_audit.md).

> [!CAUTION]
> When Dependabot updates `github-actions` workflows, `zizmor` and `doc_sync_check.py` require action references to remain pinned to full 40-character commit SHAs rather than mutable tags.

---

## References

### Uses / Redirects To
- [Verification Index](README.md) — Parent verification category overview indexing all CI gates and dependency policies.
- [Code-to-Doc Sync & `GL-0011` Gate](doc_sync_gate.md) — Explains how `is_pure_dependency_bump_diff` exempts pure Dependabot lockfile, manifest, and 40-char action SHA bumps from `GL-0013` doc-sync failures.
- [Non-Blocking CODEOWNERS Risk Auditor](pr_risk_audit.md) — Explains how Cargo and `.github/` modifications map to `supply-chain` and `ci-workflow` risk tiers and the `sensitive` label.

### Used By / Referenced From
- [Verification Index](README.md) — Lists Dependabot configuration as part of the repository's automated verification and governance surface.
- [Dependabot Auto-Merge](../workflows/dependabot_auto_merge.md) — Consumes pull requests opened under this configuration and merges eligible updates once CI gates pass.
- [CI Workflow](../workflows/ci.md) — Runs all required verification checks against Dependabot pull requests targeting `dev`.
