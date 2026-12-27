# Pass 3: Expression & Statement Type Checking

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs) |
| **Last Verified** | `2026-12-07` |

## Summary

Pass 3 (`TypeCheckingVisitor`) performs full intra-procedural semantic analysis across every non-external `ProgramAst` in `CompilationContext`. Walking declarations, statements, and expressions in lexical order, it verifies type compatibility (`E0203`), enforces `const` and read-only immutability (`E0210`, `E0253`), checks definite initialization (`E0272`), validates control-flow return exhaustiveness (`E0212`), resolves overloaded calls (`E0214`, `E0215`), and instantiates generic class blueprints on demand.

Beyond error checking, Pass 3 produces the span-indexed semantic maps required by downstream compiler stages and IDE tooling. Every evaluated expression span is recorded in `node_types: HashMap<Span, Type>`, and every resolved identifier, member access, and call target is recorded in `resolved_symbols: HashMap<Span, SymbolId>`, enabling LSP hover, go-to-definition, and bytecode emission without re-running type inference.

> [!NOTE]
> Pass 3 relies on [Call Normalization](call_normalization.md) having already injected default arguments and bundled variadic arguments into `TupleCreation` nodes. It also delegates syntactic type annotations to [Type Resolver](type_resolver.md) and member visibility rules to [Visibility Audit](visibility_audit.md).

## `TypeCheckingVisitor` State and Scope Tracking

`bind_context` instantiates `TypeCheckingVisitor<'ctx>` once per `source_id` (including external dependency sources whose exported `.slxp` generic template bodies may be specialized downstream; diagnostics from external sources are discarded while `node_types` and `resolved_symbols` are retained). The visitor tracks `current_class`, `current_class_generic_names`, `current_method_generic_names`, `current_method_return_type`, `is_static_method`, `is_inside_destructor`, `loop_depth`, `switch_depth`, `lambda_stack`, and definite-assignment sets (`tracked_locals` and `initialized_locals`).

When checking a `MethodDeclaration`, `TypeCheckingVisitor` verifies that every non-`void` control-flow path returns a value (`BindingError::MissingReturn`, `E0212`), rejects `return` statements outside functions (`E0211`) or with mismatched types (`E0213`), and flags unreachable statements after `return` or `throw` (`E0271`). Inside destructors (`is_inside_destructor = true`), invoking a `virtual` or `override` method on `this` emits `BindingError::VirtualCallInDestructorForbidden` (`E0320`), and direct destructor calls anywhere emit `DestructorInvocationDirect` (`E0284`).

## `::` vs `.` Separation, Overloads, and Control Flow

Pass 3 strictly enforces Solix's syntactic separation between static/namespace scope resolution (`::`) and instance member access (`.`). When evaluating `Expression::MemberAccess { is_scope_resolution, .. }`, accessing a static field via `.` emits `BindingError::StaticAccessViaDot` (`E0226`), whereas accessing an instance field or `.length` property via `::` emits `BindingError::InstanceAccessViaScopeResolution` (`E0227`), and accessing an instance method via `::` emits `InstanceMethodAccessViaStatic` (`E0263`).

> [!WARNING]
> Standalone expression statements are restricted to side-effecting forms. Evaluating a pure expression as a `Statement::Expression` (outside calls, assignments, or increments) emits `BindingError::InvalidExpressionStatement` (`E0324`).

For method, constructor, and operator calls, `TypeCheckingVisitor` evaluates argument types, checks arity (`E0238`) and argument compatibility (`E0239`), and resolves overloads across the inheritance hierarchy, emitting `OverloadAmbiguity` (`E0214`) or `NoMatchingOverload` (`E0215`) when resolution fails. When an unparameterized generic static call (such as `Optional::empty()`) yields unbound type parameters in its return type, `evaluate_expression_with_expected` specializes those parameters via `deduce_template_argument` against the enclosing expected type (for example, a return, assignment, or variable-initializer type) even inside monomorphized generic classes. Binary, unary, bitwise, and subscript (`[]` read/write) operators on classes resolve overloaded `@op_<token>` symbols across the class and superclass hierarchy by argument type (`E0220` / `E0221`), while unoverloaded bitwise operators on non-integers emit `E0288`. Switch statements validate constant case labels (`E0225`), reject duplicate cases (`E0294`), check tuple pattern arity (`E0296`), require `operator==` on class discriminants (`E0292`), and enforce exhaustive enum coverage (`E0322`).

## Post-Pass Whole-Program Checks in `binder.rs`

Immediately after `TypeCheckingVisitor` finishes all local files, `bind_context` runs three whole-program validations. First, `validate_static_field_dependencies` builds a dependency graph of `static` field initializers across all ASTs and runs cycle detection, emitting `BindingError::CyclicStaticFieldDependency` (`E0319`) on cycles. Second, `validate_library_public_api_visibility` executes the `TargetKind::Library` leak audit (`E0328`) documented in [Visibility Audit](visibility_audit.md). Third, `bind_context` collects all top-level and `static` `main` methods, rejecting multiple entry points (`MultipleMainMethodsFound`, `E0244`) and enforcing `void` or `int32` return types with `()`, `string[]`, or `char[][]` parameters (`MainMethodSignatureInvalid`, `E0243`).

---

## References

### Uses / Redirects To
- [Binder Index](README.md) — Parent overview of the semantic binder subsystem.
- [Type Resolver](type_resolver.md) — Lowers local, cast, `instanceof`, and generic `TypeAnnotation`s during Pass 3.
- [Call Normalization](call_normalization.md) — Normalizes call-site defaults and variadics before Pass 3 runs.
- [Class Layout](layout.md) — Updated on demand when Pass 3 monomorphizes generic classes.
- [Visibility Audit](visibility_audit.md) — Specifies the `E0208`/`E0209` access checks enforced in Pass 3 and the `E0328` library audit run immediately after Pass 3.
- [Binder Errors](../../diagnostics/binder_errors.md) — Documents all `E0201`–`E0328` diagnostics emitted during Pass 3.

### Used By / Referenced From
- [Binder Index](README.md) — Executes `TypeCheckingVisitor` as Pass 3 inside `bind_context`.
- [LSP Intelligence](../../../toolchain/services/lsp/intelligence.md) — Consumes `node_types` and `resolved_symbols` populated by Pass 3.
