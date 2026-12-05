# Non-Blocking CODEOWNERS Risk Auditor (`pr_risk_audit.py`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/ci/pr_risk_audit.py`](../../../../scripts/ci/pr_risk_audit.py) |
| **Last Verified** | `2026-12-03` |

## Summary

The Non-Blocking CODEOWNERS Risk Auditor ([`scripts/ci/pr_risk_audit.py`](../../../../scripts/ci/pr_risk_audit.py)) implements `GL-0014` sensitive-path auditing for Solix pull requests. It inspects modified repository-relative paths against four governance risk tiers covering CI automation, engineering guidelines, supply-chain manifests, and runtime security or FFI boundaries. When any file matches a protected pattern, the auditor records structured findings, attaches the `sensitive` label metadata, optionally emits GitHub Actions `::warning` annotations, and renders a Markdown advisory table prefixed with `<!-- solix-pr-risk-audit -->` for sticky PR comments and job step summaries.

By design, `pr_risk_audit.py` is strictly advisory and **always exits `0`**. Legitimate pull requests frequently modify `.github/` workflows, `Cargo.toml`, or `scripts/ci/` utilities, so blocking merges on path matches alone would stall routine maintenance and Dependabot updates. Instead, the script surfaces high-signal reviewer checklists and visibility labels while leaving hard pass/fail enforcement to dedicated gates such as the [Code-to-Doc Sync & `GL-0011` Gate](doc_sync_gate.md) and [Comprehensive Documentation Verifier](doc_verification.md).

> [!NOTE]
> The `sensitive` label emitted by this auditor aligns with the `sensitive` label applied automatically to Cargo and GitHub Actions updates in [Dependabot Update & Grouping Policy](dependabot_config.md).

## CLI Flags and Input Collection

`pr_risk_audit.py` supports three mutually prioritized input modes (`--files-json`, `--files`, and `--base`) and four output channels (`--json-out`, `--markdown-out`, `--step-summary`, and `--emit-annotations`).

```bash
# Audit explicit file paths locally
python3 scripts/ci/pr_risk_audit.py \
  --files .github/workflows/ci.yml Cargo.toml \
  --json-out /tmp/risk_report.json \
  --markdown-out /tmp/risk_advisory.md

# Audit current branch against origin/dev with GitHub annotations
python3 scripts/ci/pr_risk_audit.py --base origin/dev --emit-annotations
```

```text
[pr_risk_audit] Audited 2 file(s); risk labels: sensitive.
```

| Flag | Type / Default | Behavior |
| :--- | :--- | :--- |
| `--files-json` | `Path` / `None` | Reads a JSON array of path strings or objects containing `"filename"`; takes precedence over `--files` and `--base`. |
| `--files` | `nargs="*"` / `None` | Accepts an explicit list of repository-relative file paths on the command line. |
| `--base` | `str` / `None` | Diffs `<base>...HEAD` via git, falling back to `git diff --name-only <base> HEAD` and `git diff-tree --no-commit-id --name-only -r HEAD`. All-zero SHAs resolve to `HEAD~1`. |
| `--json-out` | `Path` / `None` | Writes the full audit report (`has_sensitive_changes`, `total_changed_files`, `labels`, `findings`) as indented JSON. |
| `--markdown-out` | `Path` / `None` | Writes the rendered Markdown advisory containing `<!-- solix-pr-risk-audit -->`. |
| `--step-summary` | `store_true` | Appends the rendered Markdown advisory to the file at `GITHUB_STEP_SUMMARY` when the environment variable is set. |
| `--emit-annotations` | `store_true` | Prints `::warning file=<path>,title=Sensitive Path (<title>)::Modified sensitive path; confirm maintainer review.` for each matched file. |

All discovered paths are normalized to POSIX format with leading `./` segments stripped and deduplicated in sorted order before pattern matching. Exit status is always `0`.

## Governance Risk Tiers and Advisory Output

`audit_paths` evaluates every normalized path against four immutable `RiskTier` definitions, each carrying a severity (`HIGH` or `ELEVATED`), the `sensitive` label, and a reviewer checklist:

| Tier ID | Severity | Matched Path Patterns | Reviewer Checklist Focus |
| :--- | :--- | :--- | :--- |
| `ci-workflow` | `HIGH` | `^\.github/` | Least-privilege `permissions:`, 40-char SHA action pinning, and safe event triggers. |
| `guidelines` | `HIGH` | `^docs/guidelines/`, `^CONTRIBUTING\.md$`, `^scripts/(ci\|docs\|release\|bench)/.*\.py$` | Consistency across governance rules and automated test/doc gates. |
| `supply-chain` | `ELEVATED` | `^Cargo\.(toml\|lock)$`, `^deny\.toml$`, `^release-plz\.toml$`, `^cliff\.toml$`, `^scripts/`, `(^\|/)build\.rs$`, `^libraries/[^/]+/scripts/`, `^crates/solix-toolchain/assets/` | Dependency updates, build scripts, and packaged release assets. |
| `runtime-security` | `HIGH` | `^crates/solix-common/src/(project\|hash)\.rs$`, `^crates/solix-runtime/src/native/`, `^ffi/` | Archive extraction path safety, SHA-256 verification, native plugins, and FFI bounds. |

When no paths match any tier, `render_markdown_report` emits a single-line confirmation (`No sensitive paths modified across <N> file(s).`) below `MARKER_COMMENT`, allowing the [CI Workflow](../workflows/ci.md) to update or clear existing sticky advisories cleanly and remove the `sensitive` label when a PR no longer touches protected paths.

> [!IMPORTANT]
> `pr_risk_audit.py` never returns a non-zero exit code on sensitive-path findings; exit status `0` is guaranteed by `main()` so advisory labeling cannot falsely fail a pull request.

---

## References

### Uses / Redirects To
- [Verification Index](README.md) — Parent verification category overview indexing all CI gates.
- [Changed Subsystem Detector](subsystem_detection.md) — Sibling diff-inspection script computing CI job-skipping flags rather than risk tiers.
- [Dependabot Update & Grouping Policy](dependabot_config.md) — Configures the `sensitive` label on Cargo and GitHub Actions dependency PRs.

### Used By / Referenced From
- [Verification Index](README.md) — Lists the non-blocking risk auditor among PR governance checks.
- [CI Workflow](../workflows/ci.md) — Executes `pr_risk_audit.py` on pull requests to manage the `sensitive` label and sticky risk advisory comments.
