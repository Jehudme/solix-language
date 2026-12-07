# Constructor Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/pipeline.rs`](../../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Constructor declarations define deterministic initialization routines executed immediately after a class instance is allocated on the `VirtualHeap` via [Instantiation Expression](../../expressions/instantiation.md) (`new ClassName(args)`). Modeled by `ConstructorDeclaration` in [`declarations.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs), a constructor carries no explicit return type, shares the exact unqualified identifier of its enclosing class, and optionally chains arguments to a direct superclass constructor through `: super(args)` before executing its own initialization block.

Solix enforces constructor-specific structural constraints so every object reaches a consistent initial state before any user reference escapes. Separating constructors syntactically from ordinary methods—by forbidding any return type annotation (`E0134`) and enforcing class-name identity (`E0133`)—prevents accidental method/constructor ambiguity, while constructor chaining (`: super(...)`) guarantees that base-class invariants and inherited fields are initialized prior to subclass body statements. When a class omits explicit constructors altogether, the emitter synthesizes a zero-argument default constructor (`@ctor`) that automatically invokes the superclass's zero-argument constructor (if any) and evaluates non-static field initializers in declaration order.

> [!NOTE]
> Constructors may be overloaded by parameter arity and parameter types within the same class, and also support trailing default expressions and variadic parameter packs normalized during [Call Normalization](../../../compilation/pipeline/binder/call_normalization.md).

Across the compiler pipeline, `ParserState::parse_constructor_declaration` validates visibility and `inline`/`extern` modifiers while recording optional `super_call_args`, Pass 2 inserts `@ctor` entries into the owning class's `SymbolEntry::members` list, Pass 3 resolves `new ClassName(...)` and `: super(...)` overloads (`E0242`, `E0215`, `E0228`, `E0218`), and [`pipeline.rs`](../../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs) lowers each constructor into a void-returning `CompiledFunction` named `<Class>::@ctor` (or `<Class>::@ctor(<ParamSig>)`) with `this` bound to `r0`.

## Syntax and Lexical Grammar

```ebnf
ctor_decl ::= { modifier } ClassIdent "(" [ param_list ] ")"
              [ ":" ( "super" | "this" ) "(" [ arg_list ] ")" ] ( block | ";" ) ;
```

In [`parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_class_member` recognizes a constructor before attempting `parse_type_annotation()` whenever an identifier is followed immediately by `(` (excluding function-pointer syntax `RetType(*)(...)`). If the identifier matches `self.enclosing_class_name`, the parser consumes it and calls `parse_constructor_declaration`; otherwise it emits `E0133` (`ConstructorNameMismatch`). Writing a return type such as `void ClassName()` falls through to typed member parsing, where the parser detects that the parsed member name equals `self.enclosing_class_name` before `(` and records `E0134` (`ConstructorReturnType`). Declaring constructor syntax at file top level or inside a function body triggers `E0119` (`ConstructorOutsideClass`), and interface bodies cannot declare constructors because `parse_interface_declaration` parses only typed method signatures (`E0105`).

After `parse_parameter_list()`, `parse_constructor_declaration` checks for `: super(...)` or `: this(...)`. If `:` (`TokenKind::PunctuationColon`) is present, the next token must be `super` (`TokenKind::KeywordSuper`) or `this`, otherwise emitting `E0194` (`MalformedConstructorChaining`); if `super` appears immediately after `)` without `:`, the parser emits `E0168` (`ExpectedColonAfterSuper`). The body must be a `{ ... }` block for concrete constructors, or `;` when `extern` (from either the constructor or an enclosing `extern class`) is present; providing a `{ ... }` body on a non-`inline`, non-variadic `extern` constructor inside a non-generic class emits `E0137` (`ExternWithBody`).

## Contextual Rules, Modifiers, and Type Semantics

Constructors are valid exclusively as direct members of a `class` declaration (`ClassMember::Constructor`). They accept only the six modifiers checked in `parse_constructor_declaration`: `public`, `protected`, `private`, `internal`, `inline`, and `extern`. Duplicate modifiers trigger `E0172` (`DuplicateModifierOnDeclaration`), conflicting visibility qualifiers trigger `E0173` (`ConflictingVisibilityModifiers`), and any inapplicable modifier triggers semantic errors in Pass 2 (`E0275` `ModifierNotApplicableToDeclaration` for `static`, `virtual`, `override`, `abstract`, `const`, `weak`; `E0278` `NativeOnNonMethodOrFunction` for `native`). Visibility governs instantiation from outside the class or package: for example, a `protected` constructor permits subclass `: super(...)` chaining while blocking unrelated `new Base(...)` calls (`E0209`), and a `private` constructor restricts instantiation to members of the declaring class (`E0208`).

During Pass 2 in [`pass2_type_hierarchy.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), each constructor parameter is resolved against active imports and enclosing class generic type parameters (`UnknownTypeInDeclaration` `E0255` on unknown types, `VoidTypeNotAllowedHere` `E0254` on `void` parameters), and registered in `SymbolTable` under `CTOR_SYMBOL` (`"@ctor"`) with `symbol_type` equal to `Type::FunctionPointer { parameter_types, return_type: void }`. Constructors are never inserted into `ClassLayout::vtable_methods` because instantiation always dispatches statically to the concrete allocated class. Within a `public` class, `public` and `protected` constructors also undergo `E0328` (`PrivateDependencyTypeLeak`) checks in `BinderPhase` so parameter lists cannot leak `private` dependency types.

During Pass 3 in [`pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), `visit_constructor_declaration` binds each parameter to a local parameter slot (`E0202` on duplicate parameter names) and resolves `: super(...)` arguments against the direct parent class's `@ctor` members (allowing `: super()` when the parent class has only an implicit default zero-arg constructor). Calling `: super(...)` inside a class with no parent class emits `E0228` (`InvalidSuperCall`), and failing to match any parent constructor's arity and assignable parameter types (including literal coercion, or omitting `: super(...)` when the parent class defines only constructors requiring arguments) emits `E0242` (`SuperConstructorArgumentMismatch`). Writing an explicit `super(...)` call as a statement inside a constructor body rather than in the `: super(...)` header clause triggers `E0218` (`SuperConstructorMustBeFirst`). At instantiation sites (`new ClassName(args)`), Pass 3 rejects `interface` and `abstract class` targets (`E0217` `CannotInstantiateAbstractType`), rejects non-empty argument lists when the class has no explicit constructors (`E0215` `NoMatchingOverload`), and selects the matching constructor overload using subtype assignability, numeric compatibility, and literal coercion (`E0215` on mismatch).

## Ownership, Lowering, and Runtime Behavior

At runtime, evaluating `new ClassName(args)` proceeds in two distinct bytecode steps emitted by [`emitter.rs`](../../../../../crates/solix-compilation/src/phases/emitter/emitter.rs): first `AllocObject` (annotated with `FLAG_POD` for plain-old-data classes lacking reference fields and destructors, or `AllocObjectExtern` for `extern` classes) allocates the instance on the [Virtual Heap](../../../runtime/memory/virtual_heap.md) with initial `ref_count = 1`; second, the emitter moves the newly allocated reference into `arg_base` (`r0` of the callee frame), evaluates constructor arguments left-to-right into `arg_base + 1 .. arg_base + N`, and invokes `<Class>::@ctor` via `CallDirect` (or `CallExtern` when external). After the constructor returns, the caller emits `DecRef` for any non-borrowed temporary reference arguments passed into the constructor window.

Inside [`pipeline.rs`](../../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs), `compile_constructor` compiles explicit constructors with `param_count = 1 + ctor.parameters.len()`, allocating `r0` for `this` and `r1..rN` for parameters. If `super_call_args` is present, the emitter emits a `CallDirect` to the superclass's matching `@ctor` passing `this` (`r0`) and evaluated `super(...)` arguments; otherwise, if the class extends a base class with a zero-argument `@ctor/0`, `compile_constructor` implicitly chains `CallDirect` to `base::@ctor/0`. After superclass chaining, both `compile_constructor` and `compile_default_constructor` invoke `emit_instance_field_initializers` to emit `SetField` initializers for every non-static instance field carrying an initializer expression (followed by `DecRef` on non-identifier reference temporaries stored into fields) before emitting the constructor body statements. Every constructor exits via `emit_return_arc_cleanup(None)` and `OpCode::Return`, releasing local reference variables allocated inside the constructor body while leaving the allocated `this` reference in the caller's destination register with its ownership intact.

> [!IMPORTANT]
> If an exception is thrown inside a superclass or subclass constructor body after `AllocObject` succeeds, stack unwinding releases local references inside the constructor frame and drops the partially constructed instance when its reference count drops to zero; see [Exception Unwinding](../../../runtime/memory/unwinding.md).

## Verified Examples and Anti-Patterns

The valid example below defines an abstract/base-style class with a `protected` constructor, a subclass overloading constructors with different arities while chaining via `: super(...)`, and a `Main::main` entry point instantiating both variants.

```solix
package app.constructors_demo;

import solix.io.Console;

public class AccountRecord {
    public string owner_name;

    protected AccountRecord(string owner_name) {
        this.owner_name = owner_name;
    }
}

public class LedgerAccount extends AccountRecord {
    public int32 balance_cents;

    public LedgerAccount(string owner_name) : super(owner_name) {
        this.balance_cents = 0;
    }

    public LedgerAccount(string owner_name, int32 initial_cents) : super(owner_name) {
        this.balance_cents = initial_cents;
    }
}

public class Main {
    public static int32 main() {
        LedgerAccount empty_account = new LedgerAccount("Alice");
        LedgerAccount funded_account = new LedgerAccount("Bob", 2500);
        Console::println(empty_account.owner_name);
        if (empty_account.balance_cents == 0 && funded_account.balance_cents == 2500) {
            return 0;
        }
        return 1;
    }
}
```

The anti-pattern below demonstrates forbidden constructor patterns: misnaming a constructor (`E0133`), giving a constructor an explicit `void` return type (`E0134`), calling `super()` as a regular body statement (`E0218`), invoking `: super(...)` on a root class without a superclass (`E0228`), and declaring a constructor at file top level (`E0119`).

```solix
// Anti-Pattern: constructor naming, return type, chaining, and scope violations
package app.constructors_invalid;

// OrphanCtor() {}                                    // E0119: ConstructorOutsideClass

public class BaseItem {
    public BaseItem() {}
}

public class BrokenItem extends BaseItem {
    public int32 item_code;

    // WrongName() {}                                 // E0133: ConstructorNameMismatch
    // public void BrokenItem() {}                    // E0134: ConstructorReturnType

    public BrokenItem() {
        this.item_code = 10;
        // super();                                   // E0218: SuperConstructorMustBeFirst
    }
}

public class RootWithSuper {
    // public RootWithSuper() : super() {}            // E0228: InvalidSuperCall
}

public class Main {
    public static int32 main() {
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Lists constructors among Solix's class-member declaration forms.
- [Static Type System](../../types.md) — Specifies parameter type annotations and subtype assignability during overload selection.
- [Class Declaration](class.md) — Defines the enclosing class layout, inheritance hierarchy, and instance field storage initialized by constructors.
- [Instantiation Expression](../../expressions/instantiation.md) — Specifies `new ClassName(args)` heap allocation and `@ctor` invocation.
- [Super Expression](../../expressions/super.md) — Specifies `super` receiver and constructor-chaining rules (`E0218`, `E0228`, `E0242`).
- [Call Normalization](../../../compilation/pipeline/binder/call_normalization.md) — Details default parameter expansion and variadic pack bundling on constructor calls.
- [Virtual Heap](../../../runtime/memory/virtual_heap.md) — Details `AllocObject` / `FLAG_POD` allocation before `@ctor` execution.
- [Exception Unwinding](../../../runtime/memory/unwinding.md) — Explains deterministic frame and reference cleanup when construction throws.

### Used By / Referenced From
- [Declarations Index](README.md) — Indexes constructor declarations within the language declaration taxonomy.
- [Statements Index](../README.md) — Places declarations in Solix's top-level statement hierarchy.
- [Class Declaration](class.md) — Embeds `ConstructorDeclaration` nodes inside `ClassMember::Constructor` and synthesizes default constructors when absent.
- [Instantiation Expression](../../expressions/instantiation.md) — Relies on `@ctor` resolution and parameter checking for `new` expressions.
