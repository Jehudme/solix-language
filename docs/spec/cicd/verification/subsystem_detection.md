# Changed Subsystem Detector (`detect_changed_subsystems.py`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | `scripts/ci/detect_changed_subsystems.py` |
| **Last Verified** | `2026-12-03` |

## Summary
Inspects PR file diffs against `origin/dev` to compute `docs_only`, `benchmarks_needed`, Rust/library/VS Code dirty flags so doc-only PRs skip redundant heavy test/benchmark jobs cleanly.

## Gate Contract
* Inspects PR file diffs against `origin/dev` to compute `docs_only`, `benchmarks_needed`, Rust/library/VS Code dirty flags so doc-only PRs skip redundant heavy test/benchmark jobs cleanly.

---

## References

### Uses / Redirects To
- [Verification Index](README.md) — Parent verification group.

### Used By / Referenced From
- [Verification Index](README.md) — Parent verification group.
