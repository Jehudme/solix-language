# AST Function & Method Inliner (`ast_inliner.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/optimizer/ast_inliner.rs`](../../../../../crates/solix-compilation/src/phases/optimizer/ast_inliner.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`AstInlinerPhase` in `crates/solix-compilation/src/phases/optimizer/ast_inliner.rs` performs pre-emission AST-level inlining of small functions, non-virtual class methods, and local lambda bindings before bytecode emission runs. Expanding compact call sites directly in the typed AST eliminates call-frame setup overhead and exposes larger straight-line expression trees to subsequent emitter constant folding and [`BytecodeOptimizerPhase`](bytecode_optimizer.md) peepholes.

Inlining eligibility is controlled by `CompilationOptions::inline_threshold` alongside the explicit `inline` method modifier. When `inline_threshold` is `0` (such as in `-O0` debug builds), automatic size-based inlining is disabled, though declarations explicitly annotated with `Modifier::Inline` remain eligible provided they satisfy structural safety checks. Every expansion is bounded by `MAX_INLINE_DEPTH` (`4`) to prevent recursive or mutually recursive helpers from causing exponential AST growth.

> [!NOTE]
> The default values of `CompilationOptions::inline_threshold` (`0` at `-O0`, `4` at `-O1`, `8` at `-O2`, and `16` at `-O3`/release) are specified in [Optimization Presets](../../project_config/optimization_presets.md).

## Candidate Collection & Eligibility Rules

At the start of `AstInlinerPhase::run`, the pass scans all non-external `ProgramAst` entries to count free-function name occurrences (`free_func_counts`) and class name occurrences (`class_name_counts`). Ambiguous overloaded free functions or overloaded class methods are excluded so call-site resolution never substitutes the wrong overload. Non-static methods inside generic class declarations are also skipped at the AST stage because their concrete receiver types depend on monomorphization.

Remaining methods are evaluated by `try_register_inlinable_method` and stored in `InlinableFunctionInfo` keyed by qualified and unique simple names. A method is rejected if it carries `Modifier::Virtual`, `Modifier::Override`, `Modifier::Native`, `Modifier::Abstract`, or `Modifier::Extern`, or if it declares `generic_params`. Its body must be non-empty, and unless `Modifier::Inline` is present, `body.statements.len()` must not exceed `inline_threshold` (with `inline_threshold == 0` rejecting all non-explicit candidates). Bodies containing lambda expressions (`statement_has_lambda`) are excluded to avoid corrupting closure capture bindings.

Return-flow normalization enforces strict structural invariants for both void and value-returning candidates. Void methods are eligible only when they contain no `return` statements anywhere in the body (`!statement_has_return`). Value-returning methods must end with a top-level `Statement::Return`; if earlier statements also contain `return` statements, `try_flatten_guard_returns` attempts to rewrite a sequence of `if (cond) return expr;` guards (without `else` branches) followed by a final `return` into a single nested `Expression::Ternary` statement. If flattening fails, the candidate is not registered.

## Call-Site Expansion & Depth Guardrails

During the second pass, `AstInlinerPhase` walks non-external top-level methods, class methods, and class constructors, invoking `transform_statement_list` with an initial inline depth of `0` and a monotonic `call_counter` used to hygienically rename inlined local variables (collecting referenced identifiers across `Switch`, `Try`/`Catch`/`Finally`, `Throw`, `Assert`, `Exit`, and `Lambda` bodies via bounds-checked source slices). Within each scope, the pass also identifies eligible local lambda variables (`try_collect_local_lambda`) whose bodies fall within `inline_threshold` so direct lambda invocations can be expanded alongside named function and method calls.

When an eligible call expression is encountered and `depth < MAX_INLINE_DEPTH` (`4`), arguments are bound to freshly generated local variables (preserving left-to-right evaluation order), the callee's statements are cloned with parameter references substituted, and any trailing `Statement::Return` expression is wired into the call-site expression result. Because expansion occurs prior to `EmitterPhase`, all newly synthesized statements inherit valid spans and semantic metadata without requiring bytecode-level register reallocation.

> [!IMPORTANT]
> `AstInlinerPhase` runs before `EmitterPhase`, so expanding a closure-free helper or local lambda can introduce extra local aliases whose `IncRef`/`DecRef` traffic is subsequently cleaned up by [ARC Escape Analysis](escape_analysis.md) and [`BytecodeOptimizerPhase`](bytecode_optimizer.md).

---

## References

### Uses / Redirects To
- [Optimizer Index](README.md) — Places `AstInlinerPhase` as the pre-emission AST optimization stage.
- [Optimization Presets](../../project_config/optimization_presets.md) — Defines `CompilationOptions::inline_threshold` across optimization levels `0..=3`.
- [Bytecode Peephole Optimizer (`bytecode_optimizer.rs`)](bytecode_optimizer.md) — Documents post-emission leaf inlining and cleanup of AST-inlined code.
- [ARC Escape Analysis (`escape_analysis.rs`)](escape_analysis.md) — Removes redundant `IncRef`/`DecRef` pairs introduced by local alias bindings during AST inlining.

### Used By / Referenced From
- [Optimizer Index](README.md) — Indexes `ast_inliner.rs` as the pre-emission AST inliner.
- [Pipeline Index](../README.md) — Documents `AstInlinerPhase` execution prior to `EmitterPhase`.
