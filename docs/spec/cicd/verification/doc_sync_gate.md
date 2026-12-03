# Code-to-Doc Sync & `GL-0011` Gate (`doc_sync_check.py`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | `scripts/ci/doc_sync_check.py` |
| **Last Verified** | `2026-12-03` |

## Summary
Enforces `GL-0013` Trigger Matrix synchronization across changed subsystems, exempts verified pure dependency/lockfile/40-char action SHA bumps (`is_pure_dependency_bump_diff`), and audits docs for zero `GL-0011` single-letter variables.

## Gate Contract
* Enforces `GL-0013` Trigger Matrix synchronization across changed subsystems, exempts verified pure dependency/lockfile/40-char action SHA bumps (`is_pure_dependency_bump_diff`), and audits docs for zero `GL-0011` single-letter variables.

---

## References

### Uses / Redirects To
- [Verification Index](README.md) — Parent verification group.

### Used By / Referenced From
- [Verification Index](README.md) — Parent verification group.
