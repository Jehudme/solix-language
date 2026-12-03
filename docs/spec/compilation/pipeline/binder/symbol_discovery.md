# Pass 1: Symbol Discovery

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/binder/passes/pass1_symbol_discovery.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Registers package namespaces, root ownership (`E0326`), classes, interfaces, enums, aliases, fields, methods, constructors, destructors, and operators into `SymbolTable`.

## Semantic Contract
* Registers package namespaces, root ownership (`E0326`), classes, interfaces, enums, aliases, fields, methods, constructors, destructors, and operators into `SymbolTable`.

---

## References

### Uses / Redirects To
- [Binder Index](README.md) — Parent semantic binder.
- [Binder Errors](../../diagnostics/binder_errors.md) — Semantic failure codes.

### Used By / Referenced From
- [Binder Index](README.md) — Parent semantic binder.
