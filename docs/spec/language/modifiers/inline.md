# Modifier: `inline`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/optimizer/ast_inliner.rs`](../../../../crates/solix-compilation/src/phases/optimizer/ast_inliner.rs), [`crates/solix-compilation/src/phases/export_api.rs`](../../../../crates/solix-compilation/src/phases/export_api.rs), [`crates/solix-common/src/project.rs`](../../../../crates/solix-common/src/project.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `inline` modifier marks a free function, non-virtual class method, constructor, or operator overload as an explicit call-site expansion candidate for the compiler optimizer. When a callable declaration carries `inline`, the [AST Function & Method Inliner](../../compilation/pipeline/optimizer/ast_inliner.md) prioritizes substituting the callee's body directly into eligible call sites prior to bytecode emission, even when the body exceeds the active `inline_threshold` statement budget or when `inline_threshold` is configured to `0`.

Solix treats `inline` as an optimizer hint bounded by strict semantic safety invariants rather than a blind macro preprocessor. Every argument expression is evaluated once in strict left-to-right order into hygiene-renamed local bindings before the inlined body executes, preventing duplicate side effects and variable capture. At the same time, declarations whose runtime target cannot be known statically—such as `virtual`, `override`, `abstract`, `native`, `extern`, generic, or overloaded methods—are excluded from AST inlining so dynamic dispatch and FFI boundaries remain exact.

End-to-end processing of `inline` spans parsing, semantic export, AST transformation, and bytecode emission. The parser validates placement on callable declarations, [`export_api.rs`](../../../../crates/solix-compilation/src/phases/export_api.rs) preserves full AST bodies of exported `inline` declarations for cross-package callers, [`ast_inliner.rs`](../../../../crates/solix-compilation/src/phases/optimizer/ast_inliner.rs) rewrites eligible call expressions into scoped `Expression::Block` nodes up to `MAX_INLINE_DEPTH = 4`, and the downstream [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md) and register-allocation passes treat the expanded block identically to inline caller statements without call-frame push/pop overhead.

> [!NOTE]
> Even without the `inline` keyword, the compiler automatically inlines small non-virtual functions and methods whose statement count does not exceed `CompilationOptions::inline_threshold` (default `8`, or preset values `0`/`4`/`8`/`16` across optimization levels `0..=3` in [Optimization Presets](../../compilation/project_config/optimization_presets.md)).

---

## Syntax and Lexical Grammar

```ebnf
inline_free_fn     ::= { fn_visibility } "inline" return_type qualified_name
                       [ generic_params ] "(" [ parameter_list ] ")" block_statement ;

inline_method      ::= { method_modifier } "inline" { method_modifier }
                       return_type identifier [ generic_params ]
                       "(" [ parameter_list ] ")" block_statement ;

inline_ctor        ::= { member_visibility } "inline" identifier
                       "(" [ parameter_list ] ")" [ ":" "super" "(" [ argument_list ] ")" ]
                       block_statement ;

inline_operator    ::= [ "public" ] "inline" [ return_type ] "operator" overloadable_op
                       "(" [ parameter_list ] ")" block_statement ;

fn_visibility      ::= "public" | "internal" ;
member_visibility  ::= "public" | "protected" | "private" | "internal" ;
method_modifier    ::= member_visibility | "static" | "final" ;
```

The lexer produces `TokenKind::KeywordInline`, mapped by `parse_modifiers` in [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs) to `Modifier::Inline`. In `validate_modifiers`, the parser permits `Modifier::Inline` on `"free_function"`, `"method"`, `"constructor"`, and `"operator"` declarations. Repeating `inline` on a single declaration emits `E0172` (`DuplicateModifierOnDeclaration`), and pairing multiple access modifiers emits `E0173` (`ConflictingVisibilityModifiers`).

Applying `inline` to non-callable or container declarations triggers immediate parser diagnostics: `E0196` (`InvalidClassModifier`) on a `class`, `E0197` (`InvalidInterfaceModifier`) on an `interface`, `E0198` (`InvalidEnumModifier`) on an `enum`, and `E0130` (`InvalidDestructorModifier`) on a destructor (`~ClassName()`). Placing `inline` on `package`, `import`, or `alias` emits `E0185` (`ModifierOnModuleStatement`), and placing it before a local variable inside a function emits `E0117` (`ModifierOnLocalVariable`).

On `extern` declarations or inside an `extern class`, combining `inline` with `extern` on a free function, field, or method emits `E0156` (`InvalidExternModifier`). Note that on constructors, `validate_modifiers` accepts both `Inline` and `Extern` without emitting `E0156`, and the parser specifically withholds `E0137` (`ExternWithBody`) when `inline` is present on an `extern` constructor header.

---

## Contextual Rules, Modifiers, and Type Semantics

During semantic binding in [`pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), `inline` is rejected with `E0275` (`ModifierNotApplicableToDeclaration`) if it appears on a field declaration or an interface method declaration. Within a class method, `inline` conflicts with `native` and `abstract`, emitting `E0274` (`ConflictingModifierCombination`) because neither `native` FFI stubs nor bodyless `abstract` slots have a Solix AST body to expand.

In [`ast_inliner.rs`](../../../../crates/solix-compilation/src/phases/optimizer/ast_inliner.rs), explicit `inline` interacts with several structural rules that govern whether a call site is actually expanded. The inliner unconditionally excludes methods marked `virtual`, `override`, `native`, `abstract`, or `extern`, as well as generic methods (`!method.generic_params.is_empty()`), non-static methods inside generic classes, overloaded methods in the same class, and duplicate free-function names across the project. Furthermore, an empty body (`statement_count == 0`), a body containing lambda closures (`statement_has_lambda`), or a directly self-recursive body (`statement_calls_symbol`) is never registered for inlining.

Return-flow rules also constrain expansion: a `void` function or method is eligible only when its body contains zero `return` statements anywhere (`!body.statements.iter().any(statement_has_return)`), whereas a value-returning function or method must end with a top-level `Statement::Return(_)`. Multiple early returns in a value-returning body are eligible only if `try_flatten_guard_returns` can rewrite leading single-return `if (...) return expr;` statements into a nested ternary expression. For non-static instance methods, `ast_inliner.rs` inlines the method only when its return type is a non-`void` primitive and its body references `this`, binding the receiver expression as synthetic parameter `0`.

> [!IMPORTANT]
> Explicit `inline` bypasses the `statement_count > inline_threshold` size cap and `inline_threshold == 0` guard in `try_register_inlinable_method`. However, if an entire compilation unit has zero explicit `inline` candidates and `inline_threshold == 0`, the optimizer pass exits early.

---

## Ownership, Lowering, and Runtime Behavior

Because [`ast_inliner.rs`](../../../../crates/solix-compilation/src/phases/optimizer/ast_inliner.rs) executes after semantic binding and before bytecode emission, its output feeds directly into register allocation, ARC insertion, and instruction selection. When a call site matches a registered `InlinableFunctionInfo`, `inline_call_into_block` increments `call_counter` and expands the callee up to `MAX_INLINE_DEPTH = 4` nested levels, preventing unbounded code growth from mutually calling helpers.

Expansion synthesizes an `Expression::Block` containing one `VariableDeclarationStatement` per parameter (`let __inl_{call_id}_{param} = arg;`) followed by cloned and alpha-renamed local declarations and body statements (`__inl_{call_id}_{local}`). Each synthetic identifier is allocated in the `<inliner_synthetic>` source buffer with its semantic `Type` recorded in `binding_artifacts.node_types`, preserving type queries for downstream emission. Evaluating every argument into its `__inl_` binding in strict parameter order guarantees left-to-right operand evaluation and avoids re-evaluating side-effectful argument expressions.

For cross-module callers, [`export_api.rs`](../../../../crates/solix-compilation/src/phases/export_api.rs) includes the AST body of `inline` functions and methods in exported package API metadata, and [`pipeline.rs`](../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs) records `DeclarationModifier::Inline` on the compiled declaration. At runtime in the [Register VM Interpreter](../../runtime/execution/interpreter.md), inlined call sites execute directly within the caller's register window without allocating or tearing down a `32`-byte `CallFrame`, eliminating `CallDirect` dispatch overhead and enabling [Bytecode Optimizer](../../compilation/pipeline/optimizer/bytecode_optimizer.md) constant folding and dead-code pruning across the expanded expressions. Any reference-typed `__inl_` temporaries remain governed by [Deterministic ARC](../../runtime/memory/arc.md) within the enclosing block scope.

> [!TIP]
> Use `inline` on small arithmetic helpers, clamping utilities, and primitive property accessors in hot loops where eliminating `CallFrame` setup lets the bytecode optimizer fold constants and eliminate redundant register moves.

---

## Verified Examples and Anti-Patterns

The valid example below uses `inline` on both a free helper function (`clamp_bounded`) and a non-virtual static class helper (`clamp_non_negative`), along with a constructor marked `inline`.

```solix
package spec.modifiers.inline_demo;

import solix.io.Console;

public inline int32 clamp_bounded(int32 candidate, int32 minimum_value, int32 maximum_value) {
    if (candidate < minimum_value) {
        return minimum_value;
    }
    if (candidate > maximum_value) {
        return maximum_value;
    }
    return candidate;
}

public class Meter {
    public int32 reading;

    public inline Meter(int32 initial_reading) {
        this.reading = clamp_bounded(initial_reading, 0, 100);
    }

    public static inline int32 clamp_non_negative(int32 sample_value) {
        return sample_value < 0 ? 0 : sample_value;
    }
}

public class Main {
    public static int32 main() {
        Meter gauge = new Meter(140);
        int32 normalized = Meter::clamp_non_negative(-12);
        Console::println(gauge.reading.to_string() + ":" + normalized.to_string());
        return 0;
    }
}
```

In `clamp_bounded`, the two leading `if (...) return ...;` guards followed by a trailing `return candidate;` satisfy `try_flatten_guard_returns`, allowing `ast_inliner.rs` to flatten and inline `clamp_bounded` directly inside `Meter`'s constructor.

The anti-pattern below shows compile-time violations involving `inline`: applying `inline` to a `class` (`E0196`), applying `inline` to a destructor (`E0130`), combining `inline` with `abstract` (`E0274`) or `native` (`E0274`), and placing `inline` on a local variable (`E0117`).

```solix
// Anti-Pattern: invalid placement and conflicting modifier combinations with inline
package spec.modifiers.inline_anti_pattern;

public inline class BadContainer {              // E0196: InvalidClassModifier
    inline ~BadContainer() { }                  // E0130: InvalidDestructorModifier
}

public abstract class AbstractHost {
    public inline abstract int32 compute();     // E0274: ConflictingModifierCombination ('abstract' with 'inline')
    public static inline native void flush();   // E0274: ConflictingModifierCombination ('native' with 'inline')
}

public class Main {
    public static int32 main() {
        inline int32 local_count = 4;           // E0117: ModifierOnLocalVariable
        return local_count;
    }
}
```

Each invalid `inline` placement is rejected during parsing or type hierarchy validation prior to optimization.

---

## References

### Uses / Redirects To
- [Modifiers Index](README.md) — Parent overview of all 14 declaration and member modifiers in Solix.
- [AST Inliner Optimizer](../../compilation/pipeline/optimizer/ast_inliner.md) — Heuristic thresholds, `MAX_INLINE_DEPTH`, guard-return flattening, and synthetic variable renaming.
- [Optimization Presets](../../compilation/project_config/optimization_presets.md) — Mapping from optimization levels `0..=3` to default `inline_threshold` values.
- [Parser Errors](../../compilation/diagnostics/parser_errors.md) — Diagnostic reference for `E0117`, `E0130`, `E0156`, `E0172`, `E0173`, `E0185`, and `E0196`–`E0198`.
- [Binder Errors](../../compilation/diagnostics/binder_errors.md) — Diagnostic reference for `E0274` and `E0275`.
- [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md) — Explains how `__inl_` block temporaries receive retain/release instrumentation after inlining.

### Used By / Referenced From
- [Modifiers Index](README.md) — Indexes `inline` as the Optimizer Hint modifier for callable declarations.
- [Method Declaration](../statements/declarations/method.md) — Documents `inline` on free functions and class methods.
- [Constructor Declaration](../statements/declarations/constructor.md) — Lists `inline` among permitted constructor modifiers.
- [Operator Declaration](../statements/declarations/operator.md) — Lists `inline` as a permitted modifier on operator overloads.
