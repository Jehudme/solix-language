# Dependabot Update & Grouping Policy (`.github/dependabot.yml`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | `.github/dependabot.yml` |
| **Last Verified** | `2026-12-03` |

## Summary
Configures weekly Cargo, GitHub Actions, and npm (`editors/vscode`) dependency updates targeting `dev` with 7-day cooldowns and atomic groups (`cranelift*`, `clap*`, `serde*`, `github/codeql-action*`, `actions/*`, security tools, `vscode-lsp-client*`).

## Gate Contract
* Configures weekly Cargo, GitHub Actions, and npm (`editors/vscode`) dependency updates targeting `dev` with 7-day cooldowns and atomic groups (`cranelift*`, `clap*`, `serde*`, `github/codeql-action*`, `actions/*`, security tools, `vscode-lsp-client*`).

---

## References

### Uses / Redirects To
- [Verification Index](README.md) — Parent verification group.

### Used By / Referenced From
- [Verification Index](README.md) — Parent verification group.
