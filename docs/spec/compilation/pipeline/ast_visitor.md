# AST Visitor Framework (`AstVisitor`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/parser/visitor.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Provides structured AST traversal traits used across semantic analysis, generic call normalization, AST inlining, and AST dead-code elimination.

## Phase Contract
* Provides structured AST traversal traits used across semantic analysis, generic call normalization, AST inlining, and AST dead-code elimination.

---

## References

### Uses / Redirects To
- [Pipeline Index](README.md) — Parent compiler pipeline.
- [Parser Phase](parser.md) — AST producer.
- [AST Inliner](optimizer/ast_inliner.md) — Rewrites inlined calls via AST traversal.
- [Dead Code Elimination](optimizer/dead_code_elimination.md) — Walks reachable AST nodes.

### Used By / Referenced From
- [Pipeline Index](README.md) — Shared AST traversal.
- [Parser Phase](parser.md) — Source AST module.
