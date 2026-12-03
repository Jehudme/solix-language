# Content-Addressed Symbol & External Name Schema

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-common/src/bytecode/symbols.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Canonical `pkg::Symbol`, `@`-prefixed synthetic names (`@ctor`, `@dtor`, `@init`, `@lambda`, `@op`), and `<pkg>#<sha256_16>::<Symbol>(<params>)` external relocation descriptors.

## Format Contract
* Canonical `pkg::Symbol`, `@`-prefixed synthetic names (`@ctor`, `@dtor`, `@init`, `@lambda`, `@op`), and `<pkg>#<sha256_16>::<Symbol>(<params>)` external relocation descriptors.

---

## References

### Uses / Redirects To
- [Outputs Index](README.md) — Parent outputs group.
- [Runtime VM ISA](../../runtime/execution/isa.md) — Encoded bytecode instruction words.

### Used By / Referenced From
- [Outputs Index](README.md) — Parent outputs group.
- [Runtime Binary Loader](../../runtime/loader/binary_loader.md) — Consumes emitted formats.
