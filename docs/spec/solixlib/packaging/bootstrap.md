# Toolchain Store Auto-Bootstrap

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/assets.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Extracts the matching bundled `solixlib-<profile>@<version>.slxp` artifact into `~/.solix/packages/` on first CLI launch unless suppressed via `--no-std`.

## Contract
* Extracts the matching bundled `solixlib-<profile>@<version>.slxp` artifact into `~/.solix/packages/` on first CLI launch unless suppressed via `--no-std`.

---

## References

### Uses / Redirects To
- [Packaging Index](README.md) — Parent packaging group.

### Used By / Referenced From
- [Packaging Index](README.md) — Parent packaging group.
