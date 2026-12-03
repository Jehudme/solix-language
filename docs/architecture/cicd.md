# CICD Architecture

| Field | Value |
| :--- | :--- |
| **Tier** | Architecture |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`.github/`](../../.github/), [`scripts/`](../../scripts/) |
| **Last Verified** | `2026-12-03` |

## Summary
The CICD Architecture governs Solix's automated verification, security auditing, cross-language performance telemetry, Dependabot automation, offline documentation site generation, rolling `dev` pre-releases, and production `dev -> master` release pipelines.

> [!IMPORTANT]
> Every pull request targets protected `dev` with strict up-to-date status checks (`Lint, Formatting & Documentation Gate`, `Security & Supply-Chain Audit`, `Test Matrix`), while production releases (`master` promotion, git tags, Cargo/VS Code/GitHub releases) run exclusively via on-demand [`release.yml`](../../.github/workflows/release.yml).

---

## Automation Pipelines

```mermaid
flowchart LR
    PR["Pull Request -> dev"] --> Staged["ci.yml (Detect -> Lint/Docs -> Security -> Matrix -> Coverage -> Bench)"]
    PR --> SyncFork["pr-discussion-sync.yml (Fork Comments)"]
    DepPR["Dependabot PR"] --> AutoMerge["dependabot-auto-merge.yml (Approve / Rebase / Merge)"]
    DevPush["Push -> dev"] --> DevRel["dev-release.yml (Nightly Build + Notes)"]
    Maintainer["Maintainer Dispatch"] --> ProdRel["release.yml (dev -> master Release Train)"]
```

* **Workflows:** Continuous Integration (`ci.yml`), Rolling Dev Pre-Release (`dev-release.yml`), Production Release (`release.yml`), Fork Discussion Sync (`pr-discussion-sync.yml`), and Dependabot Auto-Merge (`dependabot-auto-merge.yml`) sharing `.github/actions/solix-setup`.
* **Verification & Security Gates:** Path-based subsystem detection, non-blocking `CODEOWNERS` risk auditing, drift/link/header/flag/FFI/error verification (`verify_docs.py`, `verify_doc_links.py`, `doc_sync_check.py`), `actionlint` + `zizmor` + `CodeQL` + `cargo-deny` + `cargo-audit`, 55% coverage floor, and end-to-end CLI/FFI/stdlib test runners.
* **Benchmarks & Publishing:** Cross-language & self-comparison telemetry harness (`solix_bench.py`), Docker multi-target `solixlib` builder (`build_default_libraries.py`), release notes assembler, release train automation, offline `solix wiki` HTML generator (`build_docs_site.py`), and GitHub Wiki sync (`sync_github_wiki.py`).

---

## References

### Uses / Redirects To
- [CICD Specifications Index](../spec/cicd/README.md) — Entrypoint into workflow, verification, benchmark & publishing specs.
- [Engineering Guidelines Suite](../guidelines/README.md) — Commit, branching, testing, doc-audit & release governance rules (`GL-0001`–`GL-0014`).
- [Toolchain Architecture](toolchain.md) — Provides CLI, `solix wiki` portal assets, and VS Code extension artifacts.
- [Solixlib Architecture](solixlib.md) — Built cross-platform inside CI & release Docker builders.

### Used By / Referenced From
- [Architectures Index](README.md) — Top-level architecture hub.
- [CICD Specifications Index](../spec/cicd/README.md) — Child specification tree.
- [PR & Release Governance](../guidelines/pr-and-release-governance.md) — Normative `GL-0014` CI/release policy.
