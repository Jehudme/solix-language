# Governance & Docs Unit Tests (`test_governance_and_docs.py`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/tests/test_governance_and_docs.py`](../../../../scripts/tests/test_governance_and_docs.py) |
| **Last Verified** | `2026-12-03` |

## Summary

The governance and documentation unit test suite acts as the automated regression harness for Solix's CI, release-engineering, packaging, documentation parity, and benchmarking scripts. Because repository governance relies on standalone Python tooling in `scripts/` rather than compiled Rust crates, [`test_governance_and_docs.py`](../../../../scripts/tests/test_governance_and_docs.py) ensures that changes to verification scripts, GitHub Actions workflows, or documentation generators cannot silently weaken security checks, break version synchronization, or introduce false negatives in parity gates.

Running under Python's standard `unittest` framework, the suite imports modules directly from `scripts/ci/`, `scripts/docs/`, `scripts/release/`, `scripts/bench/`, and `crates/solix-toolchain/assets/scripts/`. It exercises both live repository state (confirming zero documentation parity errors, valid workflow YAML syntax, and emoji-free scripts) and isolated synthetic temporary workspaces (verifying that negative cases such as ZIP-Slip path traversal, missing CLI flags, or stale error codes are reliably rejected).

> [!NOTE]
> For the specifications of the individual CI gates verified by this test suite, see [Comprehensive Documentation Verifier](doc_verification.md), [Code-to-Doc Sync & `GL-0011` Gate](doc_sync_gate.md), [Non-Blocking CODEOWNERS Risk Auditor](pr_risk_audit.md), and [Code Coverage Floor & Summary](coverage_gate.md).

By co-locating unit tests for documentation generation, release-train version calculation, native archive security, and benchmark rendering in one fast-running suite, CI catches regressions in repository automation before those scripts ever run against live pull requests or release tags.

## Local Invocation & Test Suites

CI executes all Python governance, scaffold, and bindgen unit tests together via standard library `unittest` discovery, or individual classes can be targeted locally during script development:

```bash
# Run the full Python governance, wiki, scaffold, and bindgen test suite (CI command)
python3 -m unittest discover -s scripts/tests -v

# Run only governance & docs unit tests
python3 -m unittest scripts/tests/test_governance_and_docs.py -v
```

| Exit Code | Condition |
| :--- | :--- |
| `0` | All discovered `unittest` test cases passed (or were skipped cleanly, e.g., CLI matrix without a compiled binary). |
| `1` | One or more assertions or regressions failed. |

## Risk Audit, Coverage, and Release-Note Assertions

`PrRiskAuditTests` validates the non-blocking risk classification contract implemented by `pr_risk_audit.py`. It confirms that clean feature file paths produce zero risk alerts and exit with status `0`, that all four risk tiers (`CRITICAL`, `HIGH`, `MEDIUM`, and `LOW` / `INFO` equivalents defined in `pr_risk_audit`) classify sensitive paths accurately, and that CLI invocations always exit `0` even when protected `CODEOWNERS` paths are modified, including writing formatted reports when `--step-summary` is enabled.

`CoverageSummaryRendererTests` exercises `render_coverage_summary.py` against sample `cargo-llvm-cov` text output, verifying per-subsystem aggregation, Markdown table rendering, and pull request delta computation when `--pr-mode` and `--changed-files` are supplied. Adjacent release-note tests verify that `bump_solix_projects` discovers Solix packages accurately and that `assemble_dev_release_notes` renders structured rolling pre-release sections cleanly.

## Documentation Portal, Parity Gates, and Security Packaging

`StaticDocsAndWikiPortalTests` verifies both offline and wiki documentation pipelines. It confirms that `build_docs_site` compiles user-facing HTML documentation from `docs/guide/`, `docs/architecture/`, and `docs/spec/` while strictly excluding repository-internal governance under `docs/guidelines/`. It also verifies that `sync_github_wiki` stages a versioned documentation banner in temporary wiki output without mutating tracked source Markdown files.

Documentation parity and hygiene assertions validate the live repository against `verify_docs.py` and `doc_sync_check.py`. The suite checks that every active subcommand in `crates/solix-toolchain/src/cli.rs` is documented, that all Markdown files under `docs/` pass `GL-0011` single-letter variable hygiene, and that `test_cli_lifecycle_matrix.py` is registered in `.github/workflows/ci.yml`, referenced in `authoring-test.md`, and invokes every active CLI subcommand. Using synthetic temporary trees, `test_verify_docs_error_cli_ffi_and_hygiene_gates` proves that `verify_docs` rejects duplicate or stale diagnostic codes, debug-formatting (`{:?}`) or legacy `manifest.toml` leaks in diagnostics, undocumented `--long` CLI flags, missing `solix_vm_*` FFI symbols, and deprecated terms, while `doc_sync_check.check_trigger_matrix` flags unsynced diagnostic or VS Code extension edits and exempts `crates/solix-lsp/Cargo.toml` dependency bumps.

> [!CAUTION]
> `SecurityAndPackagingRegressionTests` enforces critical supply-chain and archive safety invariants. It verifies that `solix_build` rejects ZIP-Slip traversal entries in dependency native libraries, that `merge_bundled_packages` merges target triples and recomputes SHA-256 checksums for both JSON and `manifest.yaml` package layouts, and that all GitHub issue templates and workflow files parse as valid YAML.

## Release Train, Benchmarks, and Workflow Contracts

`ReleaseTrainVersionCalculationTests` tests conventional-commit version bumping and label overrides in `prepare_release_train.py`, verifying `Cargo.toml` and `CHANGELOG.md` updates as well as VS Code extension `package.json` version synchronization.

`SolixBenchCliTests` validates `solix_bench.py` across multi-baseline comparison, cross-language Markdown rendering (including the column glossary), telemetry and scaling flags, Java and Lua/luac engine resolution, and independent child-process memory measurement. Finally, dedicated workflow contract tests inspect `.github/workflows/ci.yml`, `.github/workflows/pr-discussion-sync.yml`, and `.github/workflows/release.yml` to guarantee that `ci.yml` removes stale `sensitive` labels and runs PR benchmarks, `pr-discussion-sync.yml` handles artifacts and sticky comments, and `release.yml` executes universal Docker builds on a single runner.

## References

### Uses / Redirects To
- [Verification Index](README.md) — Indexes all verification and governance specifications in the CICD subsystem.
- [Comprehensive Documentation Verifier (`verify_docs.py`)](doc_verification.md) — Documents the parity and hygiene gates exercised by `test_governance_and_docs.py`.
- [Code-to-Doc Sync & `GL-0011` Gate (`doc_sync_check.py`)](doc_sync_gate.md) — Documents the Trigger Matrix and dependency-bump rules verified by this suite.
- [Non-Blocking CODEOWNERS Risk Auditor (`pr_risk_audit.py`)](pr_risk_audit.md) — Documents the four-tier risk audit behavior tested by `PrRiskAuditTests`.
- [Code Coverage Floor & Summary (`render_coverage_summary.py`)](coverage_gate.md) — Documents the coverage summary parser and PR delta formatter tested by `CoverageSummaryRendererTests`.
- [CLI Lifecycle Test Matrix (`test_cli_lifecycle_matrix.py`, `test_scaffold.py`)](cli_lifecycle_runner.md) — Companion end-to-end CLI suite whose subcommand coverage is asserted by `test_governance_and_docs.py`.

### Used By / Referenced From
- [Verification Index](README.md) — Lists this specification as the normative reference for `test_governance_and_docs.py`.
- [CI Workflow](../workflows/ci.md) — Executes `test_governance_and_docs.py` as part of continuous integration governance checks.
- [CICD Architecture](../../../architecture/cicd.md) — Explains how governance unit tests safeguard CI scripts and release automation.
