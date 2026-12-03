# Diagnostic Representation & Display Hygiene

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/diagnostics/mod.rs`](../../../../../crates/solix-compilation/src/diagnostics/mod.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Defines the unified `CompilationDiagnostic` wrapper, `miette` labeled source spans, remediation help hints, and the ban on Rust `{:?}` formatting in user-facing error text.

> [!IMPORTANT]
> User-facing error templates and builders **MUST** render human-readable `Display` text without leaking Rust `{:?}` debug structures or obsolete manifest filenames (`verify_docs.py` Section 7).

---

## References

### Uses / Redirects To
- [Diagnostics Index](README.md) — Parent diagnostics group.
- [Spans & Tokens](../inputs/spans_and_tokens.md) — Labeled source spans.

### Used By / Referenced From
- [Diagnostics Index](README.md) — Parent diagnostics group.
