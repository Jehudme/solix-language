# Statements Specifications Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/mod.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/mod.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Organizes Solix's syntactic statements into expression statements, top-level/member/local declarations, and structured control-flow constructs.

## Statement Groups

| Group / Leaf | Scope | Link |
| :--- | :--- | :--- |
| **Expression Statement** | Side-effecting expression evaluation terminated by `;` | [expression_statement.md](expression_statement.md) |
| **Declarations** | Modules (`package`, `import`, `extern_import`), `alias`, types (`class`, `interface`, `enum`, `generic`), members (`field`, `method`, `constructor`, `destructor`, `operator`), & `variable` | [declarations/README.md](declarations/README.md) |
| **Control Flow** | `block`, branches (`if`, `else`, `switch`), loops (`for`, `while`, `do_while`, `break`, `continue`), `return`, exceptions (`try`, `catch`, `finally`, `throw`), `assertion`, & `exit` | [control_flow/README.md](control_flow/README.md) |

---

## References

### Uses / Redirects To
- [Expression Statement](expression_statement.md) — Side-effecting statement wrapper.
- [Declarations Index](declarations/README.md) — All 14 declaration forms.
- [Control Flow Index](control_flow/README.md) — All 16 control-flow statements.
- [Parser Pipeline Stage](../../compilation/pipeline/parser.md) — Statement AST construction.

### Used By / Referenced From
- [Language Specs Index](../README.md) — Parent language spec index.
- [Parser Pipeline Stage](../../compilation/pipeline/parser.md) — Compiler parser target.
- [Expression Statement](expression_statement.md) — Child statement leaf.
- [Declarations Index](declarations/README.md) — Child group.
- [Control Flow Index](control_flow/README.md) — Child group.
