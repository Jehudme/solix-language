# Dev Pre-Release Notes Assembler (`assemble_dev_release_notes.py`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/release/assemble_dev_release_notes.py`](../../../../scripts/release/assemble_dev_release_notes.py) |
| **Last Verified** | `2026-12-03` |

## Summary

The Dev Pre-Release Notes Assembler (`scripts/release/assemble_dev_release_notes.py`) renders the rolling Markdown body published on GitHub's mutable `dev` pre-release tag after every verified push to the `dev` branch. Because `dev` acts as a continuously updated nightly channel rather than an immutable SemVer tag, its release notes must immediately tell testers which commit and merge PR produced the artifacts, when the build ran in UTC, how to install it, and how performance, coverage, and sensitive-path risk compare against the latest stable `master` release.

The script ingests optional Markdown telemetry reports produced by upstream CI jobs—specifically cross-language benchmark comparisons, cumulative coverage summaries, and sensitive-path audit tables—alongside git commit summaries and metadata flags, combining them into a single deterministic Markdown document written to `--output`. Missing or unreadable telemetry files degrade gracefully into explicit status messages rather than aborting release note generation.

> [!NOTE]
> Downstream telemetry inputs are produced by the subsystems documented in [Benchmarks Index](../benchmarks/README.md), [Coverage Gate](../verification/coverage_gate.md), and [PR Risk Audit](../verification/pr_risk_audit.md).

## CLI Invocation & Telemetry Fallbacks

`assemble_dev_release_notes.py` writes the rendered rolling pre-release Markdown to `--output` (creating parent directories automatically). Every optional telemetry file is loaded through `read_report_section`, substituting an explicit fallback notice if absent or unreadable.

```bash
python3 scripts/release/assemble_dev_release_notes.py \
  --repo-name Jehudme/solix-language \
  --short-sha "$(git rev-parse --short HEAD)" \
  --latest-stable-tag v3.0.0 \
  --updated-at "$(date -u '+%Y-%m-%d %H:%M:%S UTC')" \
  --merge-title "feat: example dev update (#123)" \
  --benchmark-report /tmp/benchmark_report.md \
  --coverage-report /tmp/coverage_report.md \
  --sensitive-audit /tmp/sensitive_audit.md \
  --changelog-preview "- feat: example dev update (abc1234)" \
  --output /tmp/dev_release_notes.md
```

| Flag | Default / Fallback | Rendered Section & Behavior |
| :--- | :--- | :--- |
| `--short-sha <sha>` | Required | Title (`# Solix Dev (Nightly) Build — <short_sha>`) and **Commit SHA** bullet. |
| `--output <path>` | Required | Destination path for assembled Markdown notes. |
| `--repo-name <slug>` | `Jehudme/solix-language` | Populates the **One-Line Dev Install** URL (`releases/download/dev/solix-toolchain-installer.sh`). |
| `--latest-stable-tag <tag>` | `"Initial Release"` | Baseline tag shown in sensitive-path and commit-log section headings. |
| `--updated-at <utc>` | `"Automated CI Build"` | Populates **Last Updated (UTC)** header bullet. |
| `--merge-title <str>` | ``Commit `<short_sha>` `` | Populates **Latest Merge / Commit** header bullet. |
| `--benchmark-report <path>` | `"Benchmark telemetry report not generated."` | Embeds benchmark comparison; prepends `solix_bench.render_benchmark_environment_markdown()` if `### Benchmark Environment` is absent. |
| `--coverage-report <path>` | `"Coverage telemetry report not generated."` | Embeds cumulative repository coverage summary. |
| `--sensitive-audit <path>` | `"No sensitive paths modified."` | Embeds sensitive-path audit accumulated since `--latest-stable-tag`. |
| `--changelog-preview <str>` | `"- Development iterations on dev trunk"` | Lists recent commits ahead of `--latest-stable-tag`. |

## Metadata Header & Installer Banner

`assemble_dev_release_notes` opens with `# Solix Dev (Nightly) Build — <short_sha>`, three structured metadata bullets (**Last Updated (UTC)**, **Latest Merge / Commit**, and **Commit SHA**), a `[!NOTE]` rolling-channel banner, and a **One-Line Dev Install** shell snippet targeting `solix-toolchain-installer.sh`.

---

## References

### Uses / Redirects To
- [Publishing Index](README.md) — Parent category overview organizing all release and documentation publishing tools.
- [Benchmarks Index](../benchmarks/README.md) — Specifies the benchmark comparison reports and `solix_bench` environment banner consumed by `--benchmark-report`.
- [Coverage Gate](../verification/coverage_gate.md) — Specifies the coverage telemetry report consumed by `--coverage-report`.
- [PR Risk Audit](../verification/pr_risk_audit.md) — Specifies the sensitive-path audit report consumed by `--sensitive-audit`.

### Used By / Referenced From
- [Publishing Index](README.md) — Indexes `assemble_dev_release_notes.py` as the rolling `dev` release-notes generator.
- [Dev Release Workflow](../workflows/dev_release.md) — Invokes `assemble_dev_release_notes.py` before updating the rolling `dev` GitHub Pre-Release.
- [CICD Architecture](../../../architecture/cicd.md) — Documents how rolling `dev` telemetry is surfaced to early adopters.
