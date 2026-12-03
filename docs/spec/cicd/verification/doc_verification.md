# Comprehensive Documentation Verifier (`verify_docs.py`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | `scripts/ci/verify_docs.py` |
| **Last Verified** | `2026-12-03` |

## Summary
Verifies all active CLI subcommands (`cli.rs`), `--long` flag parity, deprecated terms (`DEPRECATED_TERMS`), manifest sections, 1:1 error-code parity, `{:?}` diagnostic hygiene, standard headers, bidirectional refs, and C FFI `solix_vm_*` parity.

## Gate Contract
* Verifies all active CLI subcommands (`cli.rs`), `--long` flag parity, deprecated terms (`DEPRECATED_TERMS`), manifest sections, 1:1 error-code parity, `{:?}` diagnostic hygiene, standard headers, bidirectional refs, and C FFI `solix_vm_*` parity.

---

## References

### Uses / Redirects To
- [Verification Index](README.md) — Parent verification group.

### Used By / Referenced From
- [Verification Index](README.md) — Parent verification group.
