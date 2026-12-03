# Standard Library Test Runner (`run_library_tests_with_recovery.py`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | `scripts/ci/run_library_tests_with_recovery.py` |
| **Last Verified** | `2026-12-03` |

## Summary
Executes `solix test` across `libraries/` (including `solixlib`), recovering cleanly from stale bytecode caches via clean rebuilds when runtime ABI changes.

## Gate Contract
* Executes `solix test` across `libraries/` (including `solixlib`), recovering cleanly from stale bytecode caches via clean rebuilds when runtime ABI changes.

---

## References

### Uses / Redirects To
- [Verification Index](README.md) — Parent verification group.

### Used By / Referenced From
- [Verification Index](README.md) — Parent verification group.
