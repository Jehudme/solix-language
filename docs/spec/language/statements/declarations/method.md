# Method & Function Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/pipeline.rs`](../../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Method and free-function declarations define Solix's primary named executable units, modeled uniformly in [`declarations.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs) by `MethodDeclaration`. A single AST representation spans top-level package functions, static class routines, instance methods, polymorphic `virtual`/`override` overrides, bodyless `abstract`/`native`/`extern` signatures, and interface contracts, allowing the compiler to apply consistent parameter-list parsing, overload resolution, and register-window lowering across every callable boundary.

Solix enforces strict lexical scoping and explicit dispatch semantics so callers can distinguish free functions, static class members, and virtual instance methods without ambiguity. Free functions execute with no implicit receiver (`this` is invalid) and forbid `static`, `virtual`, and `override` qualifiers, whereas class methods require `static` for receiverless `ClassName::method(...)` invocation and `virtual` (or `abstract`) on any base method intended for subclass overriding. Parameter lists support trailing default expressions and a terminal variadic pack (`...`) lowered during [Call Normalization](../../../compilation/pipeline/binder/call_normalization.md), while return-path exhaustiveness guarantees that every non-`void` concrete body returns along all control-flow paths.

> [!NOTE]
> For standalone programs, either a top-level free `main` function or a `static` `Main::main` method acts as the runtime entry point; see [Entry Resolution](../../../runtime/loader/entry_resolution.md) for loader discovery and `R0008`/`R0020` validation rules.

Across compilation, `ParserState::parse_method_declaration` validates syntax and per-context modifier allowlists, Pass 1 registers top-level function symbols, Pass 2 populates class `vtable_methods` and `itable_methods` slots while auditing `override` and `native`/`abstract` constraints, Pass 3 resolves calls (`E0214`/`E0215`), validates default expressions (`E0286`), and checks return completeness (`E0212`), and the [Bytecode Emitter](../../../compilation/pipeline/emitter/bytecode_emitter.md) lowers bodies into register-based `CompiledFunction` frames guarded by deterministic [ARC](../../../runtime/memory/arc.md) cleanup.

## Syntax and Lexical Grammar

```ebnf
method_decl    ::= { modifier } type_annotation qualified_ident [ generic_params ]
                   "(" [ param_list ] ")" ( block | ";" ) ;
param_list     ::= param_decl { "," param_decl } ;
param_decl     ::= type_annotation [ "..." ] [ ident ] [ "=" expression ] ;
```

In [`parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), method and function parsing splits by declaration context before converging on `parse_method_declaration`. At the top level of a compilation unit, `parse_top_level_element` parses a return `type_annotation` via the [Static Type System](../../types.md) rules and a `::`-qualified name via `parse_qualified_name()`, then enters `parse_method_declaration` whenever `(` or `<` follows. Inside a `class` body, `parse_class_member` accepts an unqualified identifier followed by `(`, `<`, or `{`; inside an `interface` body, `parse_interface_declaration` parses only signature-form methods (`;`) and emits `E0127` (`InterfaceMethodWithBody`) if a `{ ... }` block is provided. Placing a method declaration inside any executable block triggers `E0123` (`MethodInsideMethod`), though the parser recovers by parsing and returning the inner block so downstream diagnostics remain clean.

Inside `parse_method_declaration`, optional [Generic Parameters](generic.md) (`<ItemType>`) precede the formal parameter list parsed by `parse_parameter_list`. Each parameter requires a `type_annotation` and an identifier (`E0178` `ExpectedIdentifierInParameter` if missing, unless a trailing variadic pack omits a separate name token and binds the preceding identifier as its pack name). When a parameter carries an `= expression` default value, `has_encountered_default_parameter` flips to `true`, causing any subsequent non-variadic parameter lacking a default to emit `E0149` (`RequiredParameterAfterDefaultParameter`). Similarly, a `...` variadic pack followed by `,` emits `E0136` (`VariadicParameterNotLast`). Missing parentheses emit `E0179` (`ExpectedParameterList`) or `E0104`, and missing a trailing `;` on a bodyless declaration emits `E0101` (`ExpectedSemicolon`).

Method bodies terminate with either a [Block Statement](../control_flow/block.md) (`{ ... }`) or `;`. If `abstract` or `native` is present alongside a `{ ... }` block, the parser records `E0138` (`AbstractOrNativeMethodWithBody`). If `extern` is active (either directly on the method or inherited from an `extern class`) and the method carries a `{ ... }` body without being `inline`, generic, or variadic, the parser records `E0137` (`ExternWithBody`). The parser also tracks `has_syntax_errors` across `parse_block()` so that malformed bodies with syntax errors do not produce spurious `E0212` (`MissingReturn`) diagnostics during Pass 3.

## Contextual Rules, Modifiers, and Type Semantics

Solix restricts modifier usage rigorously by declaration context through `ParserState::validate_modifiers` and Pass 2 in [`pass2_type_hierarchy.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs). Duplicate modifiers emit `E0172` (`DuplicateModifierOnDeclaration`), and multiple visibility modifiers (`public`, `protected`, `private`, `internal`) emit `E0173` (`ConflictingVisibilityModifiers`). On top-level free functions, only `public`, `internal`, `native`, `inline`, and `extern` are valid; applying `static` emits `E0174` (`StaticOnFreeFunction`), applying `virtual` or `override` emits `E0276`/`E0277`, and applying any other class-member modifier emits `E0199` (`InvalidFreeFunctionModifier`) or `E0275` (`ModifierNotApplicableToDeclaration`). Inside `class` declarations, methods accept `public`, `protected`, `private`, `internal`, `static`, `virtual`, `override`, `abstract`, `final`, `inline`, `native`, and `extern`, rejecting `const` and `weak` (`E0275`). Inside `interface` declarations, methods accept only `public`, `abstract`, and `extern`, rejecting `private`, `protected`, `static`, `native`, `inline`, `virtual`, `override`, `const`, and `weak` (`E0275`).

Behavioral and inheritance modifiers interact according to strict compatibility invariants checked in Pass 2. An `extern` method cannot combine with `native`, `inline`, or `abstract` (`E0156` `InvalidExternModifier`), while `native` methods cannot combine with `abstract`, `virtual`, `override`, `inline`, `extern`, or generic `<...>` parameters (`E0274` `ConflictingModifierCombination`). An `abstract` method is legal only inside an `abstract class` (`E0264` `AbstractMethodInNonAbstractClass`) and conflicts with `static`, `private`, `inline`, `native`, `extern`, and `virtual` (`E0274`), while concrete subclasses must implement every inherited abstract method or trigger `E0265` (`NonAbstractClassMissingAbstractImpl`). Likewise, `static` methods cannot be `virtual`, `override`, or `abstract` (`E0274`), and `private` methods cannot be `virtual` or `override` (`E0274`). Overriding requires a matching `virtual`, `abstract`, or interface-declared ancestor method (`E0282` `OverrideWithoutBaseMethod`, `E0283` `OverrideNonVirtualMethod`), cannot target a `final` base method (`E0267` `FinalMethodOverridden`), cannot narrow visibility (`E0268` `NarrowingVisibilityInOverride`), and must match parameter and return types identically (`E0207` `MethodOverrideMismatch`, which also fires when a subclass redeclares a virtual base method signature without `override`).

> [!IMPORTANT]
> Within a `public` class or interface, every `public` or `protected` method signature (return type, parameter types, and generic bounds) is audited by `BinderPhase` so it cannot expose types originating from a `private` package dependency; violations emit `E0328` (`PrivateDependencyTypeLeak`).

Parameter types may not be `void` (`E0254` `VoidTypeNotAllowedHere`), and unknown parameter or return type names outside active generic scopes emit `E0255` (`UnknownTypeInDeclaration`). Duplicate parameter identifiers within the same signature emit `E0202` (`DuplicateSymbol`). When a parameter specifies a default expression, Pass 3 evaluates the default expression against the declared parameter type, allowing literal coercion and assignability checks and emitting `E0286` (`ParameterDefaultValueMismatch`) on incompatibility. During [Call Normalization](../../../compilation/pipeline/binder/call_normalization.md), omitted trailing arguments with defaults are injected into the AST call site in left-to-right order, and trailing arguments matching a `...` variadic parameter are bundled into a `TupleCreation` (`TuplePrimitive`) value.

Call sites resolve in Pass 3 by matching receiver kind and overload signatures. Instance methods require `.` receiver dispatch (`E0227`/`E0263` if accessed via `::`, `E0260` if `this` is referenced inside a `static` method or free function), while static methods require `ClassName::method(...)` scope resolution (`E0226`/`E0262` if accessed via `.`). Overload selection evaluates arguments left to right, permits subtype widening and literal coercion, and emits `E0215` (`NoMatchingOverload`), `E0214` (`OverloadAmbiguity`), `E0238` (`ArgumentCountMismatch`), or `E0239` (`ArgumentTypeMismatch`) when resolution fails. For any non-`void` method with a concrete body (excluding `abstract`, `native`, `extern`, and syntax-broken methods), `block_definitely_returns` verifies that all execution paths terminate via a [Return Statement](../control_flow/return.md) or `throw`, emitting `E0212` (`MissingReturn`) otherwise.

Finally, the entry-point validator in [`binder.rs`](../../../../../crates/solix-compilation/src/phases/binder/binder.rs) enforces that a program defines at most one `main` entry point across top-level free functions and `static` class methods (`E0244` `MultipleMainMethodsFound`), and that `main` returns either `void` or `int32` and accepts either `()` or a single `string[]` / `char[][]` parameter (`E0243` `MainMethodSignatureInvalid`).

## Ownership, Lowering, and Runtime Behavior

In the [Bytecode Emitter](../../../compilation/pipeline/emitter/bytecode_emitter.md), each concrete function or method lowers to a `CompiledFunction` frame managed by `RegisterAllocator`. Instance methods reserve `r0` as the implicit `this` reference followed sequentially by formal parameters `r1..rN`, whereas free functions and `static` methods bind formal parameters starting at `r0`. The emitter and register allocator enforce a hard ceiling of `255` arguments per windowed call (`MAX_ARGUMENTS_PER_CALL`, `u8::MAX`, emitting `E0303` `ArgumentCountOverflow`) and `65,535` virtual registers per frame (`MAX_REGISTERS_PER_FRAME`, `u16::MAX`, emitting `E0302` `RegisterOverflow`). Non-static class methods occupy sequential slots in the owner's `ClassLayout::vtable_methods` and `itable_methods`, enabling polymorphic `CallVirtual` dispatch at runtime, while static methods, free functions, and non-virtual/devirtualized calls emit `CallDirect` (or `CallExtern` for `extern` declarations).

Bodyless `native` methods lower to a stub frame that issues `CallSymbol` against the clean symbol name into the runtime's [Native Registry](../../../runtime/execution/native_registry.md), returning either `Return` (`void`) or `ReturnValue`. At every block exit and prior to every `Return` / `ReturnValue` instruction (including implicit trailing `Return` instructions on `void` functions), `Emitter::emit_block_exit_arc_cleanup` and `Emitter::emit_return_arc_cleanup` emit `DecRef` instructions for all reference-typed local registers while preserving the active return register so returned heap references stay alive across frame teardown. During [JIT Eligibility](../../../runtime/execution/jit/eligibility.md), the Cranelift JIT compiler fast-paths pure functions with `<= 4` parameters, unambiguous `VarTable` register types, and zero exception handlers under `JitMode::{Tiered, Eager}`, falling back transparently to the register interpreter for wider arities or exception-handling frames.

> [!TIP]
> Marking small, hot helper functions or methods `inline` allows [AST Inliner](../../../compilation/pipeline/optimizer/ast_inliner.md) to eliminate `CallFrame` allocation overhead at call sites without changing language-level semantics or ARC lifetimes.

## Verified Examples and Anti-Patterns

The valid example below illustrates a top-level free helper function, a base class declaring a `virtual` method, a subclass overriding it with `override`, a `static` utility method with a default parameter, and an overloaded `static` method dispatched by argument type inside `Main::main`.

```solix
package app.methods_demo;

import solix.io.Console;

public int32 scale_value(int32 base_amount, int32 factor = 2) {
    return base_amount * factor;
}

public class Formatter {
    public virtual string format_label(int32 code) {
        return "base";
    }
}

public class DetailedFormatter extends Formatter {
    public override string format_label(int32 code) {
        return "detailed";
    }

    public static int32 normalize(int32 raw_value) {
        return raw_value + 1;
    }

    public static float64 normalize(float64 raw_value) {
        return raw_value + 0.5;
    }
}

public class Main {
    public static int32 main() {
        Formatter active_formatter = new DetailedFormatter();
        string label_text = active_formatter.format_label(10);
        int32 scaled_amount = scale_value(21);
        int32 adjusted_int = DetailedFormatter::normalize(scaled_amount);
        float64 adjusted_float = DetailedFormatter::normalize(1.5);
        Console::println(label_text);
        if (adjusted_int == 43 && adjusted_float == 2.0) {
            return 0;
        }
        return 1;
    }
}
```

The anti-pattern below demonstrates invalid method declarations that the parser and semantic binder reject: applying `static` to a free function (`E0174`), providing a body on an `abstract` method (`E0138`), returning a mismatched type when overriding a `virtual` base method (`E0207`), nesting a function inside another function (`E0123`), and omitting a return path in a non-`void` method (`E0212`).

```solix
// Anti-Pattern: invalid free-function modifiers, abstract bodies, bad overrides, nested methods, and missing returns
package app.methods_invalid;

// static int32 free_static() { return 1; }          // E0174: StaticOnFreeFunction

public abstract class BaseWorker {
    public virtual int32 compute(int32 input_val) { return input_val; }
    // public abstract void execute() {}              // E0138: AbstractOrNativeMethodWithBody
}

public class BrokenWorker extends BaseWorker {
    // public override string compute(int32 input_val) { return "bad"; } // E0207: MethodOverrideMismatch
}

public class Main {
    public static int32 incomplete_path(bool flag_active) {
        if (flag_active) {
            return 1;
        }
        // Missing fallback return                     // E0212: MissingReturn
        return 0;
    }

    public static int32 main() {
        // void nested_helper() {}                    // E0123: MethodInsideMethod
        return incomplete_path(true) == 1 ? 0 : 1;
    }
}
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Lists methods and free functions among Solix's callable member and module declaration constructs.
- [Static Type System](../../types.md) — Specifies parameter and return `type_annotation` parsing, assignability, and function-pointer types.
- [Generic Declaration](generic.md) — Specifies `<ParamType>` method type parameters, bounds, and call-site template argument deduction.
- [Modifiers Index](../../modifiers/README.md) — Defines the full compatibility matrix for `public`, `protected`, `private`, `internal`, `static`, `virtual`, `override`, `abstract`, `final`, `inline`, `native`, and `extern`.
- [Return Statement](../control_flow/return.md) — Specifies `return` value checking and path-exhaustiveness analysis (`E0212`, `E0213`).
- [Call Normalization](../../../compilation/pipeline/binder/call_normalization.md) — Details default argument injection and variadic tuple-pack bundling at call sites.
- [Entry Resolution](../../../runtime/loader/entry_resolution.md) — Specifies runtime discovery and signature checks for `Main::main` and free `main` entry points.
- [Bytecode Emitter](../../../compilation/pipeline/emitter/bytecode_emitter.md) — Details `CompiledFunction` lowering, register allocation (`E0302`/`E0303`), and ARC return cleanup.
- [JIT Eligibility](../../../runtime/execution/jit/eligibility.md) — Specifies Cranelift JIT parameter (`<= 4`), exception-free, and call-threshold criteria.

### Used By / Referenced From
- [Declarations Index](README.md) — Indexes method and free-function declarations within the language declaration taxonomy.
- [Statements Index](../README.md) — Places declarations at the root of Solix's statement grammar hierarchy.
- [Class Declaration](class.md) — Embeds `MethodDeclaration` nodes as `ClassMember::Method` entries inside class bodies.
- [Interface Declaration](interface.md) — Embeds bodyless `MethodDeclaration` signatures inside interface contracts.
- [Entry Resolution](../../../runtime/loader/entry_resolution.md) — References method and free-function declarations as valid program entry points.
