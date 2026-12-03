# `this` Receiver Expression

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), [`crates/solix-compilation/src/phases/emitter/pipeline.rs`](../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `this` expression evaluates to a non-null, read-only reference to the active receiver instance inside instance methods, constructors, destructors (`~ClassName()`), and operator overloads of a `class` declaration. Unlike `super`, `this` is **not** reserved in the lexical `KEYWORDS` table; [`lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs) scans it as a standard `TokenKind::Identifier`, and [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs) builds an `Expression::Identifier { span }` node whose special receiver meaning is enforced during semantic binding and bytecode emission.

Solix enforces strict immutability and non-null guarantees on `this` to keep instance dispatch fast, deterministic, and memory-safe. Every instance callable prologue in [`pipeline.rs`](../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs) allocates register `r0` as the implicit `"this"` parameter (`allocator.alloc_param("this")`) before user-declared parameters. Because `this` can never be reassigned (`E0253`) and can never hold `null` in any valid instance method invocation, [`Emitter::is_guaranteed_non_null`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) treats `this` as provably non-null, enabling direct devirtualization (`OpCode::CallDirect`) of monomorphic instance calls on `this` and zero-overhead `enclosing_class` layout lookups.

In Pass 3 semantic type checking ([`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs)), `TypeCheckingVisitor` checks `"this"` against `self.is_static_method` and `self.current_class`, rejecting any occurrence inside `static` methods or package-level free functions with `E0260` (`ThisUsedOutsideInstanceMethod`). Inside destructors (`is_inside_destructor == true`), Pass 3 additionally inspects every `this.method(...)` call and emits `E0320` (`VirtualCallInDestructorForbidden`) whenever the target method carries `virtual` or `override`, protecting object teardown from dispatching into partially destroyed subclass state.

> [!NOTE]
> For invoking superclass constructors or overridden base implementations rather than the current object, see [`super` Base Class Reference](super.md); for member lookup mechanics on `this.field` or `this.method()`, see [Instance Member Access (`.`)](member_access.md).

> [!IMPORTANT]
> Inside a destructor `~ClassName()`, invoking any `virtual` or `override` method on `this` fails compilation with `E0320` (`VirtualCallInDestructorForbidden`), and assigning to `this` anywhere triggers `E0253` (`CannotAssignToReadOnly`).

## Syntax and Lexical Grammar

Syntactically, `this` is a primary identifier expression that may stand alone (for example in `return this;` or `helper(this)`) or act as the receiver base of postfix `.` member access, method invocation, and explicit lambda capture lists (`[this]`):

```ebnf
this_expr       ::= "this" ;
```

Because `"this"` is absent from the `58`-entry `KEYWORDS` table in [`tokens.rs`](../../../../crates/solix-common/src/tokens.rs), `LexerState::handle_identifier` emits `TokenKind::Identifier`. Inside `ParserState::parse_primary`, `"this"` falls through to the standard `Expression::Identifier { span }` arm, allowing `parse_postfix` to chain `this.member`, `this.method(args)`, or `this.method<TypeArg>(args)` identically to any other object expression. In `parse_lambda_with_captures`, `[this]` is parsed into `Expression::Lambda { captures, ... }` via `consume_identifier()` so a closure defined inside an instance method can capture the enclosing receiver explicitly. Note that `this::member` parses syntactically as `Expression::MemberAccess { is_scope_resolution: true }` and is subsequently rejected by semantic binding whenever the target member is an instance field or method (`E0227` or `E0263`).

## Contextual Rules, Modifiers, and Type Semantics

`this` is semantically valid exclusively inside non-static members of a `class` declaration: instance methods (including `public`, `private`, `protected`, `internal`, `virtual`, `override`, `abstract` subclass implementations, `final`, and `inline` methods), constructors, parameterless `~ClassName()` destructors, and `operator` overloads. Within `TypeCheckingVisitor::evaluate_expression_type_internal`, encountering `"this"` while `self.is_static_method` is `true`—or while `self.current_class` is `None` (inside a top-level free function or global initializer)—immediately pushes `BindingError::ThisUsedOutsideInstanceMethod` (`E0260`) and returns `Type::Error`.

When valid, `this` resolves to `class_entry.symbol_type` of `self.current_class`, preserving any active generic type parameters on generic classes (for example `Box<ItemType>` inside `Box`'s own instance methods). Because `this` is a keyword-like read-only receiver handle rather than a mutable variable, attempting to assign to `this` (`this = other;` or compound assignments) triggers `E0253` (`CannotAssignToReadOnly`) in `pass3_type_checking.rs`, and attempting `++this` or `--this` fails Pass 3 type/increment validation because class references are neither numeric nor writable l-values. Standalone `this;` as an [Expression Statement](../statements/expression_statement.md) is likewise rejected with `E0324` (`InvalidExpressionStatement`) since evaluating `this` without a call or assignment has no side effects.

Member resolution through `this.` honors full class visibility and inheritance rules. Inside the declaring class (`self.current_class == Some(current_class_id)`), `this.private_field` and `this.private_method()` access `private`, `protected`, `internal`, and `public` members cleanly, and `this` may access `protected` members inherited from base classes (`is_subclass_or_same`). Accessing a `static` field through `this.static_field` triggers `E0226` (`StaticAccessViaDot`), as static fields belong to the class type (`ClassName::static_field`) rather than an instance. Inside `~ClassName()` destructors (`is_inside_destructor == true`), calling a `virtual` or `override` method through `this.method()` is explicitly forbidden (`E0320` `VirtualCallInDestructorForbidden`) so destructors execute only statically known non-virtual cleanup paths while subclass fields have already begun unwinding.

## Ownership, Lowering, and Runtime Behavior

In [`pipeline.rs`](../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs), every instance callable—`compile_method` (when `!is_static`), `compile_constructor`, `compile_default_constructor`, `compile_destructor`, and `compile_operator`—reserves parameter register `r0` via `allocator.alloc_param("this")` and emits a `LocalVariableDebugInfo` record spanning `0..u32::MAX` so debuggers ([DAP Evaluator](../../toolchain/services/dap/evaluator.md)) can inspect `this` across the entire frame lifetime. Consequently, whenever an expression references `this`, `Emitter::emit_expression` finds `"this"` in `allocator.lookup_local("this")` at register `0` (`r0`), reusing `r0` directly with zero memory loads or emitting `OpCode::Mov` only when an explicit target register other than `r0` is requested.

Because `this` is known statically to reside in `r0` and refer to `self.enclosing_class`, the emitter applies two key optimizations. First, `resolve_field_offset`, `is_weak_field`, and `resolve_field_type_tag` match `obj_name == "this"` directly against `self.enclosing_class` in `class_layouts`, resolving exact field byte offsets and `weak` flags even across generic instantiations without ambiguity. Second, `is_guaranteed_non_null` returns `true` for `this`, which allows virtual method calls of the form `this.helper(args)` to devirtualize into `OpCode::CallDirect` whenever `direct_method_targets` proves the `(vtable_id, slot)` target has a single concrete implementation—avoiding vtable indirection and runtime null checks (`R0005` `NullReferenceAccess`).

With respect to Automatic Reference Counting ([ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md)), `this` is a **borrowed receiver parameter** (`is_borrowed_reference` returns `true` for `Expression::Identifier`). Reading `this` or loading `this.field` emits zero `IncRef` or `DecRef` instructions on `r0`, and `RegisterAllocator` does **not** register `r0` for frame-exit `DecRef` cleanup because the caller owns its reference to the receiver across the call boundary. Conversely, if a method returns `this` (`return this;`), stores `this` into a field or array, or captures `[this]` in a lambda closure, the emitter emits `OpCode::IncRef` on `r0` (or packs it into `BlockTag::Closure` via `PackClosure`) so the target owns an independent strong reference count increment on `VirtualHeap`.

## Verified Examples and Anti-Patterns

The valid example below demonstrates `this` across every supported instance context: disambiguating constructor parameters from fields, returning `this` for fluent chaining, reading `this` inside an operator overload, and calling a non-virtual helper on `this` inside a destructor:

```solix
package app.this_demo;

import solix.io.Console;

public class AccountCounter {
    private int32 balance_cents;

    public AccountCounter(int32 balance_cents) {
        this.balance_cents = balance_cents;
    }

    public AccountCounter add_cents(int32 delta_cents) {
        this.balance_cents += delta_cents;
        return this;
    }

    private void audit_close() {
        Console::println("closing counter");
    }

    public int32 operator+(AccountCounter other_counter) {
        return this.balance_cents + other_counter.balance_cents;
    }

    public int32 current_balance() {
        return this.balance_cents;
    }

    ~AccountCounter() {
        this.audit_close();
    }
}

public class Main {
    public static int32 main() {
        AccountCounter primary_counter = new AccountCounter(100);
        AccountCounter chained_ref = primary_counter.add_cents(50);
        AccountCounter second_counter = new AccountCounter(25);
        return chained_ref + second_counter;
    }
}
```

The anti-pattern below shows the compile-time diagnostics triggered when `this` appears inside a `static` method (`E0260`), is reassigned (`E0253`), or invokes a `virtual` method inside `~ClassName()` (`E0320`):

```solix
// Anti-Pattern: 'this' in static method, reassignment of 'this', and virtual call in destructor
package app.this_invalid;

public class BadReceiver {
    public int32 active_id;

    public BadReceiver(int32 initial_id) {
        this.active_id = initial_id;
    }

    public virtual void reset_state() {
        this.active_id = 0;
    }

    public static int32 read_invalid() {
        // return this.active_id; // E0260: ThisUsedOutsideInstanceMethod
        return 0;
    }

    public void try_overwrite(BadReceiver replacement_obj) {
        // this = replacement_obj; // E0253: CannotAssignToReadOnly
        this.active_id = replacement_obj.active_id;
    }

    ~BadReceiver() {
        // this.reset_state();     // E0320: VirtualCallInDestructorForbidden
    }
}

public class Main {
    public static int32 main() {
        return BadReceiver::read_invalid();
    }
}
```

---

## References

### Uses / Redirects To
- [Expressions Index](README.md) — Places `this` among primary receiver expressions.
- [Identifier Expression](identifier.md) — Explains why `"this"` parses as `Expression::Identifier` before specialized Pass 3 handling.
- [Instance Member Access (`.`)](member_access.md) — Specifies field and method resolution on `this.member` expressions.
- [`super` Base Class Reference](super.md) — Contrasts active-instance `this` access with base-class constructor chaining and non-virtual `super` calls.
- [Destructor Declaration](../statements/declarations/destructor.md) — Explains `~ClassName()` teardown order and the `E0320` restriction against virtual calls on `this`.
- [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md) — Explains borrowed parameter semantics (`r0`) and `IncRef` emission when returning or storing `this`.

### Used By / Referenced From
- [Expressions Index](README.md) — Indexes `this` as the active instance receiver expression.
- [Constructor Declaration](../statements/declarations/constructor.md) — Relies on `this` in `r0` to initialize instance fields after base constructor chaining.
- [Method Declaration](../statements/declarations/method.md) — Binds `this` to `r0` for all non-static class methods.
- [Operator Declaration](../statements/declarations/operator.md) — Binds `this` to `r0` as the left-hand receiver operand of overloaded operators.
