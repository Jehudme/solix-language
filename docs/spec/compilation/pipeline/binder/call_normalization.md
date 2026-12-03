# Overload & Operator Call Normalization (`call_normalizer.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/binder/call_normalizer.rs`](../../../../../crates/solix-compilation/src/phases/binder/call_normalizer.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The Call Normalization pass (`normalize_call_sites_with_symbols`, and its symbol-table-free wrapper `normalize_call_sites`) rewrites AST call sites between Pass 2 and Pass 3 so that every function call, method call, and constructor invocation (`Expression::MethodCall` and `Expression::NewInstance`) presents its full normalized argument list to [Type Checking](type_checking.md) and downstream code generation.

Specifically, Solix supports trailing default parameter values and trailing variadic parameter packs (`...`). Rather than forcing Pass 3, the optimizer, and the bytecode emitter to repeatedly synthesize missing defaults or pack variadic arguments, `call_normalizer.rs` resolves the target `CallableMetadata` once against a `CallableCatalog` and mutates each call site's `arguments: Vec<Expression>` in place. Trailing omitted arguments are filled by cloning each parameter's `default_value` expression, and variadic trailing arguments are drained and bundled into an `Expression::TupleCreation` node.

> [!IMPORTANT]
> Call normalization runs after [Type Hierarchy](type_hierarchy.md) (Pass 2) and immediately before [Type Checking](type_checking.md) (Pass 3) inside `bind_context`. Running it with `Some(&symbol_table)` seeds `CallableCatalog` with cross-file class inheritance edges from `SymbolTable` in addition to AST declarations.

## `CallableCatalog` Construction and Receiver Inference

Normalization begins in `collect_callable_catalog`, which scans `SymbolTable` (when provided) and every `ProgramAst` in `ast_forest` to populate `CallableCatalog`. The catalog records `callables: Vec<CallableMetadata>` (for free functions, class methods, interface methods, and constructors under both `"constructor"` and the class name), `known_classes`, `class_parents` (inheritance and interface edges), and `field_types` keyed by `(class_name, field_name)`. Each `CallableMetadata` stores the callable's `name`, `class_name`, `qualified_class_name`, `return_class_name`, and `parameters: Vec<ParameterMetadata>` (`default_value` and `is_variadic`).

During AST traversal, `normalize_declaration` and `normalize_statement` maintain a lexical `NormalizerScopes` stack mapping local variable names, parameters, and catch variables to their optional class names. When `resolve_call_candidate` encounters an unqualified `Expression::Identifier` callee inside a class, it checks enclosing class/ancestor methods first via `find_matching_callable` before falling back to free functions (`target_class = None`). When it encounters an `Expression::MemberAccess` callee, `infer_receiver_class` determines the receiver's class from `this`, local scope bindings, `lookup_field_type_in_hierarchy`, `NewInstance`, `Cast`, qualified package paths, or chained `MethodCall` return types. Crucially, `find_matching_callable` never matches free functions when `target_class` is `Some(...)`, and prioritizes `direct_class_matches` over `class_or_ancestor_matches`.

## Arity Matching, Default Injection, and Variadic Bundling

Candidate compatibility is evaluated by `is_candidate_compatible_with_arity`. For non-variadic callables, `call_normalizer.rs` counts trailing parameters that define `default_value.is_some()` to compute `min_required = declared_count - default_count`, accepting any call with `argument_count` in `min_required..=declared_count`. For variadic callables (where `parameters.last().is_variadic` is true), `fixed_count` is `declared_count.saturating_sub(1)`, and any call with `argument_count >= fixed_count` is compatible.

> [!NOTE]
> `call_normalizer.rs` performs arity-based normalization and does not emit `BindingError` diagnostics directly. Type compatibility, overload disambiguation (`E0214`), and missing overload diagnostics (`E0215`) are enforced subsequently in [Type Checking](type_checking.md) against the normalized argument lists.

Once a candidate is matched, `normalize_arguments_list` mutates the call site's `arguments` vector. For variadic candidates, it drains `arguments[fixed_count..]` and appends a single `Expression::TupleCreation { span: bundle_span, elements: trailing_arguments }`, where `bundle_span` spans from the first to last trailing argument (or falls back to `call_span` when zero variadic arguments are supplied). For non-variadic candidates with `arguments.len() < declared_count`, it appends `default_expression.clone()` for each omitted trailing parameter from `arguments.len()..declared_count`.

---

## References

### Uses / Redirects To
- [Binder Index](README.md) — Parent overview showing call normalization's position between Pass 2 and Pass 3.
- [Type Hierarchy](type_hierarchy.md) — Populates `SymbolTable` parent links used by `collect_callable_catalog`.
- [Type Checking](type_checking.md) — Type-checks normalized call expressions and emits `E0214`/`E0215` on ambiguous or unmatched calls.
- [Binder Errors](../../diagnostics/binder_errors.md) — Documents `E0214`, `E0215`, `E0238`, and `E0239` call-site diagnostics.

### Used By / Referenced From
- [Binder Index](README.md) — Invokes `normalize_call_sites_with_symbols` inside `bind_context` prior to Pass 3.
- [Emitter Index](../emitter/README.md) — Consumes normalized call argument lists with defaults already materialized and variadics packed as tuples.
