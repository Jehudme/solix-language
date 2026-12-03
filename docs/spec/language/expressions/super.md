# `super` Base Class Reference

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), [`crates/solix-compilation/src/phases/emitter/pipeline.rs`](../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `super` keyword (`TokenKind::KeywordSuper`) refers to the immediate parent `class` inherited via `extends` and serves two distinct compile-time roles in Solix: invoking a parent constructor from a subclass constructor initializer list (`: super(args)`), and dispatching non-virtually to an overridden superclass method inside an instance method or constructor (`super.method(args)`). Unlike `this`, `super` is a reserved keyword in the `58`-entry `KEYWORDS` table, guaranteeing that user code cannot shadow it as a variable or field name.

Solix enforces header-only constructor chaining and non-virtual `super.method(args)` dispatch for initialization safety and call determinism. Requiring `: super(args)` immediately in the constructor signature header—and rejecting mid-body `super(args)` statements with `E0218` (`SuperConstructorMustBeFirst`)—guarantees that every inherited base-class field is initialized before subclass constructor statements execute. Likewise, lowering `super.method(args)` directly to `OpCode::CallDirect` against the parent class's concrete implementation rather than through the runtime vtable prevents an overriding subclass method from infinitely recursing into itself when delegating to base behavior.

Across the compiler pipeline, [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs) parses constructor `: super(args)` clauses inside `parse_constructor_declaration` (`E0168`, `E0194`) and parses expression-position `super` inside `parse_primary` as `Expression::Identifier`. In [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), Pass 3 validates that the enclosing class declares a parent superclass and that the context is non-static (`E0228` `InvalidSuperCall`), resolves constructor overloads (`E0242` `SuperConstructorArgumentMismatch`), and resolves overridden base methods. During bytecode emission in [`pipeline.rs`](../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs) and [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), both forms reuse the active receiver register `r0` (`this`) and emit static `OpCode::CallDirect` (or `CallExtern` for external parent classes).

> [!NOTE]
> Subclass destructors (`~DerivedClass()`) do **not** call `super` explicitly; the compiler automatically chains `CallDirect` to the base class destructor (`~BaseClass()`) at the end of the derived destructor body in [`pipeline.rs`](../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs).

> [!IMPORTANT]
> `super(args)` is valid **only** in a constructor initializer header (`DerivedClass(...) : super(args) { ... }`). Writing `super(args);` inside a constructor or method body fails Pass 3 with `E0218` (`SuperConstructorMustBeFirst`), and omitting `:` before `super(args)` in the constructor header fails parsing with `E0168` (`ExpectedColonAfterSuper`).

## Syntax and Lexical Grammar

The `super` keyword appears in two grammar positions: inside a subclass constructor header initializer clause and as a primary expression base (typically followed by `.method(args)`):

```ebnf
ctor_super_chain ::= ":" "super" "(" [ argument_list ] ")" ;
super_expr       ::= "super" ;
super_call       ::= super_expr "." identifier [ "<" type_list ">" ] "(" [ argument_list ] ")" ;
```

In [`lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), `"super"` matches `TokenKind::KeywordSuper` directly inside `lookup_keyword`. During constructor declaration parsing (`parse_constructor_declaration`), after parsing the parameter list, the parser checks for `:`; if `:` is present, the very next token **must** be `TokenKind::KeywordSuper` followed by `( [ argument_list ] )`—any other token after `:` immediately returns `E0194` (`MalformedConstructorChaining`). Conversely, if `:` is omitted and `TokenKind::KeywordSuper` appears immediately after the parameter list (`DerivedClass() super() { ... }`), the parser returns `E0168` (`ExpectedColonAfterSuper`).

When `super` appears inside an expression, `parse_primary` matches `TokenKind::KeywordSuper` and constructs `Expression::Identifier { span }` (and `is_expression_start` explicitly includes `TokenKind::KeywordSuper`). `parse_postfix` then consumes subsequent `.method(args)` or `<TypeArgs>(args)` suffixes identically to ordinary member-call expressions. Because `super` is an `Expression::Identifier` node in the AST, `super` may also appear in `super.field` expressions, though `super` itself is non-assignable and cannot be used as a call target outside constructor headers.

## Contextual Rules, Modifiers, and Type Semantics

Semantically, `super` is permitted only inside non-static instance contexts of a `class` whose `parent_symbol` points to a declared superclass (`class Derived extends Base`). In Pass 3 (`evaluate_expression_type_internal`), encountering `"super"` when `self.current_class` is `None`, `self.is_static_method` is `true`, or the enclosing class has no `extends` superclass pushes `BindingError::InvalidSuperCall` (`E0228`) and returns `Type::Error`. Notice that `E0228` covers both expression-position `super` (such as `super.run()` in a root class or `static` method) and constructor `: super(...)` chaining on a class with no superclass. Additionally, `BindingError::SuperUsedOutsideSubclass` (`E0261`) is reserved in [`binding.rs`](../../../../crates/solix-compilation/src/diagnostics/binding.rs) for subclass-context errors.

For constructor chaining (`: super(args)`), `visit_constructor_declaration` evaluates every argument expression in `super_call_args` before checking constructor overloads on `base_class_id`. Each candidate constructor (`CTOR_SYMBOL`) on the immediate superclass is checked for matching arity and assignability (`is_assignable_to` or `is_literal_compatible_with_type`, applying contextual literal narrowing via `coerce_literal_node_type`). If no superclass constructor matches the supplied arguments, Pass 3 emits `E0242` (`SuperConstructorArgumentMismatch`). Because `: super(args)` lives in the constructor header, writing `super(args);` inside a constructor or method body parses as a `MethodCall` whose callee is `Identifier("super")` and is rejected in Pass 3 with `E0218` (`SuperConstructorMustBeFirst`).

When `super.method(args)` appears inside an instance method or constructor, evaluating `super` resolves its expression type to `base_entry.symbol_type` (the immediate parent class). Member resolution in Pass 3 then walks upward from that base class's `ClassLayout` and `members` list, enforcing standard `private` (`E0208`) and `protected` (`E0209`) visibility rules (`private` base methods cannot be called via `super`, whereas `protected` and `public` base methods are accessible) and resolving overloaded or generic base signatures. Attempting to assign directly to `super` (`super = ...;`) fails Pass 3 with `E0253` (`CannotAssignToReadOnly`), and using `super;` as a standalone [Expression Statement](../statements/expression_statement.md) fails with `E0324` (`InvalidExpressionStatement`). Note that `super` cannot target an `interface` listed in `implements`; `super` strictly tracks the single-inheritance `extends` chain.

## Ownership, Lowering, and Runtime Behavior

Both constructor chaining and `super.method(args)` bypass virtual dispatch completely so calls execute directly against the parent class's compiled function while operating on the subclass instance in register `r0` (`this`):

In `compile_constructor` ([`pipeline.rs`](../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs)), if `ctor.super_call_args` is `Some(super_args)`, the emitter queries `layout.base_vtable_id` to find the parent class layout and resolves the matching parent constructor `super_func_id` via `resolve_typed_function_id`. Before emitting any statement from the subclass constructor body, it allocates an argument window `arg_base` of size `1 + super_args.len()`, copies `r0` (`this`) into `arg_base` with `OpCode::Mov`, emits each argument left-to-right into `arg_base + 1 + index`, and invokes `OpCode::CallDirect` (Format Call) to `super_func_id`. No `DecRef` is emitted on `r0` because the subclass constructor borrows `this` from the `new SubClass(...)` allocation site.

In `Emitter::emit_expression` ([`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs)), when a `MethodCall`'s callee is `MemberAccess { object, member_span, .. }` and `get_lexeme(object.span()) == "super"`, the emitter branches into a dedicated static-super dispatch path before general virtual call emission. It extracts `super_name` from `query_type(object.span())`, looks up `BaseClass::method` (or `SimpleBase::method`) in `function_ids`, allocates `arg_base` of size `1 + arguments.len()`, places `r0` (`this`) into `arg_base`, evaluates all call arguments left-to-right, and emits `OpCode::CallDirect` (or `OpCode::CallExtern` if the parent class comes from an external package). After the call returns into `dst`, the emitter emits `OpCode::DecRef` for any non-borrowed temporary reference arguments (`is_reference_expr && !is_borrowed_reference`) and frees `arg_base`.

## Verified Examples and Anti-Patterns

The valid example below demonstrates subclass inheritance using `: super(args)` constructor chaining (including contextual literal narrowing on constructor parameters) and `super.describe()` inside an `override` method to extend parent class behavior without infinite virtual recursion:

```solix
package app.super_demo;

import solix.io.Console;

public class ServiceNode {
    protected string node_label;
    protected int32 port_number;

    public ServiceNode(string node_label, int32 port_number) {
        this.node_label = node_label;
        this.port_number = port_number;
    }

    public virtual string describe() {
        return this.node_label;
    }
}

public class SecureNode extends ServiceNode {
    private bool tls_enabled;

    public SecureNode(string node_label, int32 port_number, bool tls_enabled) : super(node_label, port_number) {
        this.tls_enabled = tls_enabled;
    }

    public override string describe() {
        string base_desc = super.describe();
        if (this.tls_enabled) {
            return base_desc + ":tls";
        }
        return base_desc;
    }

    public int32 port_offset() {
        return super.port_number + 1000;
    }
}

public class Main {
    public static int32 main() {
        SecureNode api_node = new SecureNode("gateway", 443, true);
        Console::println(api_node.describe());
        return api_node.port_offset();
    }
}
```

The anti-pattern below illustrates invalid `super` forms rejected across parsing and Pass 3 semantic checking: omitting `:` before `super(...)` (`E0168`), calling `super(...)` inside a constructor body (`E0218`), using `super` in a root class with no `extends` superclass or inside a `static` method (`E0228`), and passing mismatched arguments to `: super(...)` (`E0242`):

```solix
// Anti-Pattern: malformed ': super', mid-body super(), missing superclass, and argument mismatch
package app.super_invalid;

public class RootItem {
    public RootItem() {
    }

    public void try_invalid_super() {
        // super.to_string(); // E0228: InvalidSuperCall (RootItem has no superclass)
    }
}

public class BaseWorker {
    public BaseWorker(int32 worker_id) {
    }

    public virtual int32 compute() {
        return 1;
    }
}

public class ChildWorker extends BaseWorker {
    // public ChildWorker() super(1) { }          // E0168: ExpectedColonAfterSuper
    // public ChildWorker() : super() { }         // E0242: SuperConstructorArgumentMismatch (expects 1 arg)

    public ChildWorker(int32 worker_id) : super(worker_id) {
        // super(worker_id);                      // E0218: SuperConstructorMustBeFirst
    }

    public static int32 static_check() {
        // return super.compute();                // E0228: InvalidSuperCall ('super' invalid in static method)
        return 0;
    }
}

public class Main {
    public static int32 main() {
        return ChildWorker::static_check();
    }
}
```

---

## References

### Uses / Redirects To
- [Expressions Index](README.md) — Places `super` among primary receiver expressions.
- [`this` Receiver Expression](this.md) — Documents `r0` receiver binding reused by constructor chaining and `super.method()` calls.
- [Instance Member Access (`.`)](member_access.md) — Explains member lookup syntax (`super.member`) and inherited visibility checks.
- [Constructor Declaration](../statements/declarations/constructor.md) — Specifies `: super(args)` constructor chaining headers and initialization order.
- [Method Declaration](../statements/declarations/method.md) — Explains `virtual` and `override` methods targeted by `super.method(args)`.
- [Class Declaration](../statements/declarations/class.md) — Defines single-inheritance `extends` hierarchies required for `super`.
- [Bytecode Emitter](../../compilation/pipeline/emitter/bytecode_emitter.md) — Documents `OpCode::CallDirect` emission for static base-class calls.

### Used By / Referenced From
- [Expressions Index](README.md) — Indexes `super` as the base-class reference expression.
- [Constructor Declaration](../statements/declarations/constructor.md) — Delegates `: super(args)` semantics and `E0168`/`E0218`/`E0242` diagnostics here.
- [Identifier Expression](identifier.md) — Notes that `TokenKind::KeywordSuper` lowers initially to `Expression::Identifier`.
