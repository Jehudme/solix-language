# Coordinated Binary Context (`RuntimeContext`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/context.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Loads single or multiple dependent `.slxb` programs, validates dependency SHA-256 checksums, interns pooled constants, deduplicates content-addressed symbols (`R0024`), attaches native shared libraries, and exposes `BinaryProgram` metadata.

## Embedding API Contract
* Loads single or multiple dependent `.slxb` programs, validates dependency SHA-256 checksums, interns pooled constants, deduplicates content-addressed symbols (`R0024`), attaches native shared libraries, and exposes `BinaryProgram` metadata.

---

## References

### Uses / Redirects To
- [Embedding Index](README.md) — Parent embedding group.
- [Runtime Index](../README.md) — Subsystem execution, loader & memory contracts.

### Used By / Referenced From
- [Embedding Index](README.md) — Parent embedding group.
