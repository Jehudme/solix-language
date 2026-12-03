# Semantic Binder Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/binder/binder.rs`](../../../../../../crates/solix-compilation/src/phases/binder/binder.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Multi-pass semantic analyzer validating symbols, inheritance, types, generics, object layouts, overload resolution, and visibility invariants (`BindingArtifacts`).

## Binder Passes & Submodules

| Component | Purpose |
| :--- | :--- |
| [Symbol Discovery](symbol_discovery.md) | Pass 1 global outline & `E0326` root ownership |
| [Type Hierarchy](type_hierarchy.md) | Pass 2 `extends`, `implements`, `final` & `override` verification |
| [Type Checking](type_checking.md) | Pass 3 body validation, returns, `::` vs `.` & span type maps |
| [Type Resolver](type_resolver.md) | AST `TypeAnnotation` -> `Type` lowering |
| [Class Layout](layout.md) | Field byte offsets & virtual/interface dispatch tables |
| [Call Normalization](call_normalization.md) | Overload resolution & operator rewriting |
| [Visibility Audit](visibility_audit.md) | Member visibility & transitive dependency privacy |

---

## References

### Uses / Redirects To
- [Pass 1: Symbol Discovery](symbol_discovery.md) — Registers package namespaces, root ownership (`E0326`), classes, interfaces, enums, aliase
- [Pass 2: Inheritance & Type Hierarchy Verification](type_hierarchy.md) — Resolves superclass inheritance (`extends`), checks cycles (`E0204`), enforces `final` inh
- [Pass 3: Expression & Statement Type Checking](type_checking.md) — Type-checks all method bodies, populates `node_types` and `resolved_symbols` for LSP hover
- [Type Annotation Resolver (`type_resolver.rs`)](type_resolver.md) — Converts syntactic `TypeAnnotation` ASTs into canonical `solix_common::Type` descriptors, 
- [Object Field & VTable Layout Computation (`layout.rs`)](layout.md) — Computes inherited class field offsets, ARC reference bitmasks (`reference_fields`), `vtab
- [Overload & Operator Call Normalization (`call_normalizer.rs`)](call_normalization.md) — Resolves overloaded methods/constructors and lowers overloaded class operators to concrete
- [Visibility & Package Leak Audit](visibility_audit.md) — Enforces `public`/`protected`/`private`/`internal` member access rules (`E0208`, `E0209`) 
- [Static Type System](../../../language/types.md) — Language type semantics.
- [Modifiers Index](../../../language/modifiers/README.md) — Visibility & inheritance qualifiers.
- [Binder Errors](../../diagnostics/binder_errors.md) — `E0201`–`E0328` diagnostics.

### Used By / Referenced From
- [Pipeline Index](../README.md) — Phase 4 of compilation.
- [Optimizer Index](../optimizer/README.md) — Consumes bound `BindingArtifacts`.
- [Emitter Index](../emitter/README.md) — Consumes layouts and resolved symbols.
- [LSP Intelligence](../../../toolchain/services/lsp/completion.md) — Reads `node_types` & `resolved_symbols`.
