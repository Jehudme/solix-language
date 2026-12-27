# Doc Examples & Error-Code Test Verifiers

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/ci/verify_doc_examples.py`](../../../../scripts/ci/verify_doc_examples.py), [`scripts/ci/verify_error_code_tests.py`](../../../../scripts/ci/verify_error_code_tests.py) |
| **Last Verified** | `2026-12-27` |

## Summary

Two CI verification scripts invoked by the `lint-and-docs` job in [ci.yml](../workflows/ci.md) keep documentation code samples compiling and ensure compiler error codes remain covered by automated tests.

## `verify_doc_examples.py`

Scans fenced `solix` code blocks across `docs/` (skipping intentionally illustrative snippets marked `solix,fragment` or `solix,ignore`) and validates them against the Solix toolchain so tutorial examples do not silently rot when syntax or diagnostics change.

## `verify_error_code_tests.py`

Cross-checks registered diagnostic error codes (`E00xx`–`E04xx`, `E9xxx`) against the repository's Rust and integration test suites to verify active diagnostic variants have regression coverage.

---

## References

### Uses / Redirects To
- [Comprehensive Documentation Verifier](doc_verification.md) — Complementary structural and parity auditor.
- [Continuous Integration Workflow](../workflows/ci.md) — Runs both scripts inside `lint-and-docs`.

### Used By / Referenced From
- [Verification Index](README.md) — Indexes all CI verification scripts.
- [CICD Architecture](../../../architecture/cicd.md) — Summarizes the `lint-and-docs` verification gates.
