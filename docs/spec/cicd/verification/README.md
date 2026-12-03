# CI Verification & Governance Scripts Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/ci/`](../../../../../scripts/ci/), [`scripts/tests/`](../../../../../scripts/tests/) |
| **Last Verified** | `2026-12-03` |

## Summary
Specifies automated CI gates auditing subsystem changes, documentation parity, code coverage, FFI suites, library tests, CLI workflows, and Dependabot configuration.

## Verification Gates

- [Changed Subsystem Detector (`detect_changed_subsystems.py`)](subsystem_detection.md) — Inspects PR file diffs against `origin/dev` to compute `docs_only`, `benchmarks_needed`, Rust/library/VS 
- [Non-Blocking CODEOWNERS Risk Auditor (`pr_risk_audit.py`)](pr_risk_audit.md) — Audits diffs against protected `.github/CODEOWNERS` paths, attaches/removes the `sensitive` label, emits 
- [Comprehensive Documentation Verifier (`verify_docs.py`)](doc_verification.md) — Verifies all active CLI subcommands (`cli.rs`), `--long` flag parity, deprecated terms (`DEPRECATED_TERMS
- [Relative Link Integrity Auditor (`verify_doc_links.py`)](doc_link_audit.md) — Audits every Markdown link across `README.md` and `docs/` outside fenced blocks to ensure zero dangling f
- [Code-to-Doc Sync & `GL-0011` Gate (`doc_sync_check.py`)](doc_sync_gate.md) — Enforces `GL-0013` Trigger Matrix synchronization across changed subsystems, exempts verified pure depend
- [Code Coverage Floor & Summary (`render_coverage_summary.py`)](coverage_gate.md) — Renders per-crate `cargo-llvm-cov` metrics (`Total`, `Executed`, `Missed`, `Coverage %`) into sticky PR c
- [Native FFI End-to-End Test Runner (`run_ffi_suite.py`)](ffi_runner.md) — Compiles C (`solix_ffi.h`), C++, and Rust (`solix-ffi`) FFI test targets + examples (`examples/ffi_dual_b
- [Standard Library Test Runner (`run_library_tests_with_recovery.py`)](library_test_runner.md) — Executes `solix test` across `libraries/` (including `solixlib`), recovering cleanly from stale bytecode 
- [CLI Lifecycle Test Matrix (`test_cli_lifecycle_matrix.py`, `test_scaffold.py`)](cli_lifecycle_runner.md) — Drives end-to-end `solix` CLI project creation (`new`, `init`), `add`, `check`, `compile`, `build`, `run`
- [Governance & Docs Unit Tests (`test_governance_and_docs.py`)](governance_tests.md) — Python `unittest` suite validating `verify_docs`, `doc_sync_check` dependency bump filters, `build_docs_s
- [Dependabot Update & Grouping Policy (`.github/dependabot.yml`)](dependabot_config.md) — Configures weekly Cargo, GitHub Actions, and npm (`editors/vscode`) dependency updates targeting `dev` wi

---

## References

### Uses / Redirects To
- [Changed Subsystem Detector (`detect_changed_subsystems.py`)](subsystem_detection.md) — Inspects PR file diffs against `origin/dev` to compute `docs_only`, `benchmarks_needed`, R
- [Non-Blocking CODEOWNERS Risk Auditor (`pr_risk_audit.py`)](pr_risk_audit.md) — Audits diffs against protected `.github/CODEOWNERS` paths, attaches/removes the `sensitive
- [Comprehensive Documentation Verifier (`verify_docs.py`)](doc_verification.md) — Verifies all active CLI subcommands (`cli.rs`), `--long` flag parity, deprecated terms (`D
- [Relative Link Integrity Auditor (`verify_doc_links.py`)](doc_link_audit.md) — Audits every Markdown link across `README.md` and `docs/` outside fenced blocks to ensure 
- [Code-to-Doc Sync & `GL-0011` Gate (`doc_sync_check.py`)](doc_sync_gate.md) — Enforces `GL-0013` Trigger Matrix synchronization across changed subsystems, exempts verif
- [Code Coverage Floor & Summary (`render_coverage_summary.py`)](coverage_gate.md) — Renders per-crate `cargo-llvm-cov` metrics (`Total`, `Executed`, `Missed`, `Coverage %`) i
- [Native FFI End-to-End Test Runner (`run_ffi_suite.py`)](ffi_runner.md) — Compiles C (`solix_ffi.h`), C++, and Rust (`solix-ffi`) FFI test targets + examples (`exam
- [Standard Library Test Runner (`run_library_tests_with_recovery.py`)](library_test_runner.md) — Executes `solix test` across `libraries/` (including `solixlib`), recovering cleanly from 
- [CLI Lifecycle Test Matrix (`test_cli_lifecycle_matrix.py`, `test_scaffold.py`)](cli_lifecycle_runner.md) — Drives end-to-end `solix` CLI project creation (`new`, `init`), `add`, `check`, `compile`,
- [Governance & Docs Unit Tests (`test_governance_and_docs.py`)](governance_tests.md) — Python `unittest` suite validating `verify_docs`, `doc_sync_check` dependency bump filters
- [Dependabot Update & Grouping Policy (`.github/dependabot.yml`)](dependabot_config.md) — Configures weekly Cargo, GitHub Actions, and npm (`editors/vscode`) dependency updates tar
- [Doc Update Protocol](../../../guidelines/documentation-update-protocol.md) — `GL-0013` enforcement rules.
- [Authoring Docs](../../../guidelines/authoring-docs.md) — `GL-0010` header & link standard.
- [Authoring Specs](../../../guidelines/authoring-specs.md) — `GL-0005` per-architecture rules.

### Used By / Referenced From
- [CICD Index](../README.md) — Parent CICD tree.
- [CI Workflow](../workflows/ci.md) — Runs all verification gates.
- [Dependabot Auto-Merge](../workflows/dependabot_auto_merge.md) — Waits on green CI gates.
