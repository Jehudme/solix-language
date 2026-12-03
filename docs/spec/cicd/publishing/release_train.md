# Release Train Automator (`prepare_release_train.py`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | `scripts/release/prepare_release_train.py` |
| **Last Verified** | `2026-12-03` |

## Summary
Calculates SemVer bump from `origin/master..HEAD` commits, synchronizes root/crate/VS Code/C/Rust FFI versions + `Cargo.lock` + `package-lock.json`, updates changelogs, and emits JSON metadata & PR summary.

## Publishing Contract
* Calculates SemVer bump from `origin/master..HEAD` commits, synchronizes root/crate/VS Code/C/Rust FFI versions + `Cargo.lock` + `package-lock.json`, updates changelogs, and emits JSON metadata & PR summary.

---

## References

### Uses / Redirects To
- [Publishing Index](README.md) — Parent publishing group.

### Used By / Referenced From
- [Publishing Index](README.md) — Parent publishing group.
