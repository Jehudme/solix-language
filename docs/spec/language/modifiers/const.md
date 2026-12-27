# Modifier: `const`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass1_symbol_discovery.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass1_symbol_discovery.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/export_api.rs`](../../../../crates/solix-compilation/src/phases/export_api.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `const` modifier establishes compile-time binding immutability for class fields, top-level package fields, and local variable declarations, guaranteeing that the binding is initialized from a compile-time constant expression and never reassigned after declaration. By pairing mandatory constant initialization (`E0287`) with write protection (`E0210`), `const` lets Solix programs express named scalar constants, immutable configuration values, and non-reassignable local bindings whose invariants are verified entirely before bytecode execution.

In Solix, `const` is enforced across lexing, parsing, and Pass 3 of the semantic binder rather than via runtime write-protection hardware traps. The lexer scans `const` as `TokenKind::KeywordConst`, and the [parser](../../compilation/pipeline/parser.md) accepts `const` on class fields, top-level file fields, and local variable statements inside blocks (`[const] Type name [= expr];`), while rejecting it on classes (`E0196`), interfaces (`E0197`), enums (`E0198`), free functions (`E0199`), operators (`E0200`), and destructors (`E0130`). Pass 2 rejects `const` on class methods, interface methods, and constructors (`E0275`), and Pass 3 validates both the initializer expression (`is_constant_expression`) and every assignment target (`symbol_entry.is_const`).

> [!IMPORTANT]
> Every `const` field or local variable **must** declare an initializer whose AST satisfies `is_constant_expression` (literals, identifiers, `sizeof`, `default`, and pure unary, binary, cast, member-access, or ternary combinations thereof, excluding division or modulo by `0`). Omitting the initializer or initializing with a method call, `new` allocation, or array creation triggers `E0287` (`InvalidExpressionInConstantContext`), and reassigning the binding triggers `E0210` (`CannotAssignToConst`).

During compilation and emission, `const` preserves normal storage placement according to scope while encoding immutability metadata for downstream consumers. Local `const` variables occupy ordinary local registers in `CallFrame` with identical [ARC retain/release](../../runtime/memory/arc.md) cleanup at block exit, `static const` class fields (and top-level `const` fields) occupy `StaticLayout` slots initialized once in `@init` via `SetStatic`, and `ExportManifest` records `DeclarationModifier::Const` alongside `extern const` headers in `export_api.rs` so external packages inherit compile-time write protection.

## Syntax and Lexical Grammar

Lexically, `const` is tokenized as `TokenKind::KeywordConst`. In class and top-level declarations, `Parser::parse_modifiers` maps `KeywordConst` to `Modifier::Const`, allowing it to combine with visibility qualifiers and [`static`](static.md) or [`extern`](extern.md). Inside statement blocks, `Parser::parse_statement_in_block` handles `KeywordConst` directly as a variable declaration prefix that supports single or comma-separated local declarators (`is_const: true`).

```ebnf
const_field_decl ::= [ visibility_modifier ] [ "static" | "extern" ] "const" type_annotation ident "=" const_expr ";" ;
const_local_decl ::= "const" type_annotation ident [ "=" const_expr ] { "," ident [ "=" const_expr ] } ";" ;
```

Notice the distinction between syntactic acceptance and semantic enforcement in `parser.rs` and `pass3_type_checking.rs`. At parse time, `parse_statement_in_block` parses `const` local variable declarations (and propagates `is_const: true` to every comma-separated declarator in that statement), while `parse_branch_statement` rejects an unbraced `const` variable declaration directly as the solitary body of an `if`, `else`, `while`, `do`, or `for` branch with `E0120` (`SolitaryDeclarationInBranchOrLoop`). Repeating `const` on a field emits `E0172` (`DuplicateModifierOnDeclaration`). Placing `const` on a `class`, `interface`, `enum`, free function, `operator`, or destructor emits `E0196`, `E0197`, `E0198`, `E0199`, `E0200`, or `E0130` respectively, and placing `const` on `package`, `import`, or `alias` emits `E0185` (`ModifierOnModuleStatement`).

## Contextual Rules, Modifiers, and Type Semantics

Inside [Pass 2](../../compilation/pipeline/binder/type_hierarchy.md) and [Pass 3](../../compilation/pipeline/binder/type_checking.md), `const` imposes strict applicability, initializer, access, and mutability rules:

First, Pass 2 rejects `Modifier::Const` on class methods, interface methods, and constructors with `E0275` (`ModifierNotApplicableToDeclaration`); Solix does not have `const`-qualified methods or `const` parameter modifiers, so `const` is purely a field and local-variable qualifier. On fields, `const` composes cleanly with `public`, `protected`, `private`, `internal`, `static`, and `extern`, though combining `const` with [`extern`](extern.md) forbids an initializer at parse time (`E0154` `ExternWithInitializer`, because an `extern` declaration binds to an external definition). Note also that `enum` variants are registered automatically in Pass 1 with `is_static: true` and `is_const: true`, making enum variants immutable compile-time constants by construction.

Second, Pass 3 enforces compile-time constant initialization in both `visit_field_declaration` (when `node.modifiers.contains(&Modifier::Const)`) and `visit_variable_declaration` (when `node.is_const`). If the initializer is missing (`None`), Pass 3 emits `E0287` (`InvalidExpressionInConstantContext`). If an initializer is present, `is_constant_expression` recursively checks the expression AST: literals, identifiers, `sizeof(...)`, `default(...)`, explicit `cast(...)`, member accesses (`object.member` / `Class::member`), unary operators, ternary expressions, and binary expressions are accepted provided all subexpressions are constant and any `/` or `%` binary expression does not have an integer-constant divisor evaluating to `0`. Any initializer containing a method call, constructor `new ClassName(...)`, array creation `new Type[size]`, array literal, or lambda fails `is_constant_expression` and triggers `E0287`. After passing constant-expression validation, the initializer still undergoes normal type checking and literal coercion against the declared type (`E0240` `FieldInitializerTypeMismatch` on fields, `E0203` `TypeMismatch` on locals).

Third, Pass 3 enforces write immutability whenever an assignment (`=`, `+=`, `-=`, etc.) targets an identifier or member access whose resolved `SymbolEntry` has `is_const == true`, emitting `E0210` (`CannotAssignToConst`). Assigning to non-variable read-only targets such as `this`, `super`, methods, types, enums, or aliases triggers `E0253` (`CannotAssignToReadOnly`). In addition, notice how Pass 3 handles scope resolution for `const` class fields: the `InstanceAccessViaScopeResolution` check (`E0227`) explicitly tests `!is_method && !child_entry.is_static && !child_entry.is_const && *is_scope_resolution`, so `const` class fields (as well as `static const` fields) may be referenced via `ClassName::FIELD_NAME` without triggering `E0227`, while reading a `static const` field via `.` still triggers `E0226` (`StaticAccessViaDot`).

> [!WARNING]
> For `TargetKind::Library` crates, `validate_library_public_api_visibility` in `binder.rs` inspects top-level `const` fields alongside `public` top-level fields (`field_decl.modifiers.contains(&Modifier::Public) || field_decl.modifiers.contains(&Modifier::Const)`), and `export_api.rs` exports top-level `const` fields as `extern const` in API headers. Ensure any type referenced by a top-level `const` field in a library is either built-in, local, or from a `visibility: public` dependency to avoid `E0328`.

## Ownership, Lowering, and Runtime Behavior

The `const` modifier guarantees binding immutability at compile time without introducing a distinct runtime value tag or immutable heap wrapper. A local `const` variable occupies an ordinary register allocated by `RegisterAllocator` inside the active [`CallFrame`](../../runtime/execution/call_frames.md); if its type is a reference type (such as `string`), [ARC insertion](../../compilation/pipeline/emitter/arc_insertion.md) emits standard `IncRef` and `DecRef` instructions at binding and lexical scope exit just as for mutable locals. Crucially, `const` prevents reassigning the variable or field binding itself, rather than imposing deep immutability across fields of an aliased heap object.

For fields, storage lowering depends on whether `static` is present (or implicit at top level). Top-level `const` fields (marked `is_static: true` in Pass 1) and `static const` class fields are assigned slots in [`StaticLayout`](../../compilation/pipeline/emitter/static_layout.md), initialized once in topological order inside `@init` via `OpCode::SetStatic`, and read via `GetStatic` (or `GetStaticGlobal` across dynamic library boundaries). Non-`static` `const` class fields occupy their aligned byte offsets in [`ClassLayout`](../../runtime/memory/object_layout.md) on each heap instance. In `phases/emitter/pipeline.rs`, `to_decl_modifier(Modifier::Const)` records `DeclarationModifier::Const` in `ExportManifest` so external consumers importing a compiled `.slxb` module enforce `E0210` across package boundaries as well.

## Verified Examples and Anti-Patterns

The following `GL-0011`-compliant program illustrates `public static const` class constants, constant arithmetic expressions composed from earlier constants, and local `const` bindings inside `Main::main`.

```solix
package demo.constants;

public class MathLimits {
    public static const int32 max_retries = 3;
    public static const int32 backoff_ms = 250;
    public static const int32 total_budget_ms = MathLimits::max_retries * MathLimits::backoff_ms;
}

public class Main {
    public static int32 main() {
        const int32 base_offset = 16;
        const int32 scaled_limit = MathLimits::total_budget_ms + base_offset;
        return scaled_limit;
    }
}
```

Omitting a `const` initializer, initializing a `const` binding with a runtime method call, or attempting to reassign a `const` variable or field triggers semantic diagnostics during Pass 3:

```solix,compile_fail
package demo.invalid_const;

public class Config {
    public static const int32 retry_cap = 5;

    // Anti-Pattern: missing initializer on 'const' field triggers E0287 (InvalidExpressionInConstantContext)
    public static const int32 uninitialized_port;

    public static int32 compute_seed() {
        return 42;
    }
}

public class Main {
    public static int32 main() {
        // Anti-Pattern: runtime call in 'const' initializer triggers E0287 (InvalidExpressionInConstantContext)
        const int32 dynamic_seed = Config::compute_seed();

        const int32 fixed_threshold = 10;
        // Anti-Pattern: reassigning a 'const' local variable triggers E0210 (CannotAssignToConst)
        fixed_threshold = 20;

        // Anti-Pattern: reassigning a 'const' static field triggers E0210 (CannotAssignToConst)
        Config::retry_cap = 8;

        return dynamic_seed + fixed_threshold;
    }
}
```

In this counter-example, `uninitialized_port` and `dynamic_seed` fail constant-context validation with `E0287`, while both reassignments (`fixed_threshold = 20` and `Config::retry_cap = 8`) fail immutability checking with `E0210`.

---

## References

### Uses / Redirects To
- [Modifiers Index](README.md) — Parent modifiers overview comparing storage and immutability qualifiers.
- [Modifier `static`](static.md) — Commonly paired with `const` (`public static const`) for shared module constants.
- [Local Variable Declaration](../statements/declarations/variable.md) — Documents local `[const] Type name [= expr];` statement syntax and block scope.
- [Field Declaration](../statements/declarations/field.md) — Documents class-level `const` fields and initializers.
- [Assignment Expression](../expressions/assignment.md) — Details L-value assignment validation (`E0210`, `E0253`).
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Explains `is_constant_expression` validation (`E0287`) and immutability enforcement (`E0210`).
- [Static Layout Emitter](../../compilation/pipeline/emitter/static_layout.md) — Explains how `static const` and top-level `const` fields are initialized in `@init`.
- [Binder Diagnostics](../../compilation/diagnostics/binder_errors.md) — Catalogs `E0210`, `E0225`, `E0253`, `E0266`, `E0275`, `E0287`, and `E0328`.

### Used By / Referenced From
- [Modifiers Index](README.md) — Lists `const` in the normative modifier matrix and navigation index.
- [Local Variable Declaration](../statements/declarations/variable.md) — Delegates `const` local immutability rules to this specification.
- [Field Declaration](../statements/declarations/field.md) — Delegates `const` field validation and write-protection rules to this specification.
- [Static Layout Emitter](../../compilation/pipeline/emitter/static_layout.md) — Allocates static slots for top-level and `static const` fields.
