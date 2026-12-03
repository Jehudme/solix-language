# AST Visitor Framework (`AstVisitor`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/visitor.rs`](../../../../crates/solix-compilation/src/phases/parser/visitor.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`AstVisitor` provides a standardized, immutable Visitor pattern over the Solix Abstract Syntax Tree (`ProgramAst`, `Declaration`, `Statement`, `Expression`, and `TypeAnnotation`). Defined alongside the parser in [`visitor.rs`](../../../../crates/solix-compilation/src/phases/parser/visitor.rs), it decouples AST node traversal from analysis logic so downstream passes—most notably `TypeCheckingVisitor` in semantic binding—only override the specific node handlers they inspect.

Every `visit_*` method on `AstVisitor<ResultType = ()>` carries a default implementation that delegates to a corresponding free `walk_*` function when `ResultType: Default`. Companion trait `Visitable` is implemented on `ProgramAst`, `Declaration`, `Statement`, and `Expression` to support double-dispatch via `node.accept(&mut visitor)`.

> [!NOTE]
> `AstVisitor` operates exclusively on shared (`&`) AST references. Passes that rewrite AST structures in place—such as [AST Inliner](optimizer/ast_inliner.md) and [Dead Code Elimination](optimizer/dead_code_elimination.md)—operate directly on mutable AST nodes rather than through `AstVisitor`.

## Trait Contract and Default Walkers

`AstVisitor<ResultType = ()>` defines handler methods for the root `ProgramAst` (`visit_program`), module header statements (`visit_package_statement`, `visit_import_statement`, `visit_alias_statement`), declarations (`visit_declaration`, `visit_class_declaration`, `visit_interface_declaration`, `visit_enum_declaration`, `visit_field_declaration`, `visit_method_declaration`, `visit_constructor_declaration`, `visit_destructor_declaration`, `visit_operator_declaration`), all statement variants (`visit_statement`, `visit_block_statement`, `visit_if_statement`, `visit_while_statement`, `visit_do_while_statement`, `visit_for_statement`, `visit_switch_statement`, `visit_case_clause`, `visit_try_statement`, `visit_catch_clause`, `visit_throw_statement`, `visit_return_statement`, `visit_break_statement`, `visit_continue_statement`, `visit_variable_declaration`, `visit_expression_statement`, `visit_assert_statement`, `visit_exit_statement`), expressions (`visit_expression`), and type annotations (`visit_type_annotation`).

Each composite handler's default body calls its matching `walk_*` helper (`walk_program`, `walk_declaration`, `walk_class_declaration`, `walk_interface_declaration`, `walk_enum_declaration`, `walk_field_declaration`, `walk_method_declaration`, `walk_constructor_declaration`, `walk_operator_declaration`, `walk_statement`, `walk_expression`, `walk_type_annotation`) and returns `ResultType::default()`. When a consumer overrides a `visit_*` method to perform custom pre-order or post-order work, it can still invoke the corresponding `walk_*` helper explicitly to continue recursive traversal into child nodes without duplicating structural matching code.

> [!IMPORTANT]
> Because `walk_program` visits `package`, `imports`, `aliases`, and `declarations` in source order, and `walk_expression` visits sub-expressions left-to-right (for example, `left` before `right` in `Expression::Binary`, `callee` before `arguments` in `Expression::MethodCall`, and `condition` before `then_branch` and `else_branch` in `Expression::Ternary`), any visitor that relies on `walk_*` inherits deterministic source-order traversal.

## `Visitable` Dispatch and Semantic Integration

The `Visitable` trait exposes a single generic method, `accept<VisitorType: AstVisitor<ResultType>, ResultType: Default>(&self, visitor: &mut VisitorType) -> ResultType`, implemented for `ProgramAst`, `Statement`, `Declaration`, and `Expression`. Both `AstVisitor` and `Visitable` are re-exported from `crates/solix-compilation/src/phases/parser/mod.rs` for use by [`BinderPhase`](binder/README.md), where `TypeCheckingVisitor` implements `AstVisitor` during Pass 3 type checking.

---

## References

### Uses / Redirects To
- [Pipeline Index](README.md) — Places `AstVisitor` within the compilation pipeline architecture.
- [Parser Phase](parser.md) — Produces the `ProgramAst` node hierarchy traversed by `AstVisitor`.
- [AST Inliner](optimizer/ast_inliner.md) — Performs mutable AST call-site inlining outside the immutable `AstVisitor` trait.
- [Dead Code Elimination](optimizer/dead_code_elimination.md) — Performs reachability pruning over AST and bytecode structures.

### Used By / Referenced From
- [Pipeline Index](README.md) — Indexes `AstVisitor` as the shared immutable traversal abstraction.
- [Parser Phase](parser.md) — Defines `visitor.rs` alongside the recursive-descent parser.
- [Binder Index](binder/README.md) — Uses `AstVisitor` in `TypeCheckingVisitor` during Pass 3 semantic type checking.
