# Modifier: `override`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `override` modifier explicitly declares that a concrete class instance method replaces an inherited [`virtual`](virtual.md) method, fulfills an inherited [`abstract`](abstract.md) method, or implements a method declared by an [`interface`](../statements/declarations/interface.md) in the class hierarchy. By requiring `override` on every overriding declaration, Solix ensures that method replacement is always intentional and verified by the compiler rather than occurring silently through matching names.

Requiring an explicit `override` keyword eliminates two classic object-oriented maintenance hazards: accidentally creating a new unrelated method when a base signature changes (for example changing a parameter type in a superclass), and accidentally shadowing a non-virtual base method without realizing it. During semantic binding, the compiler walks the superclass chain and implemented interfaces, refusing compilation whenever the base method does not exist, is non-virtual, is sealed with [`final`](final.md), or differs in parameter or return types.

In the compiler and runtime pipeline, `override` acts on the exact vtable and interface-table slot indices computed in [Binder Type Hierarchy](../../compilation/pipeline/binder/type_hierarchy.md). Rather than allocating a new dispatch slot, an `override` method overwrites the existing inherited slot in `ClassLayout::vtable_methods` and updates every matching entry in `ClassLayout::itable_methods`, while [AST Inliner](../../compilation/pipeline/optimizer/ast_inliner.md) excludes `override` methods from static call-site inlining so dynamic dispatch semantics remain intact.

> [!NOTE]
> Once a base method is overridden, the overriding slot remains dynamically overridable by further subclasses unless sealed with `final override`. See [Final Modifier](final.md) for sealing rules.

---

## Syntax and Lexical Grammar

```ebnf
override_method_decl ::= { method_modifier } "override" { method_modifier }
                         return_type identifier [ generic_params ]
                         "(" [ parameter_list ] ")" block_statement ;

method_modifier      ::= "public" | "protected" | "internal" | "final" | "extern" ;
```

During lexical analysis, the keyword `override` maps to `TokenKind::KeywordOverride`, which `parse_modifiers` in [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs) lowers into `Modifier::Override`. Access modifiers (`public`, `protected`, `internal`) and `final` may precede or follow `override`, though canonical Solix style writes `public override` or `public final override`. Repeating `override` on one declaration emits `E0172` (`DuplicateModifierOnDeclaration`), and specifying conflicting visibility keywords emits `E0173` (`ConflictingVisibilityModifiers`).

Parser `validate_modifiers` restricts `Modifier::Override` exclusively to `"method"` declarations. Placing `override` on a `class` emits `E0196` (`InvalidClassModifier`), on an `interface` emits `E0197` (`InvalidInterfaceModifier`), on an `enum` emits `E0198` (`InvalidEnumModifier`), on a free function emits `E0199` (`InvalidFreeFunctionModifier`), on an operator overload emits `E0200` (`InvalidOperatorModifier`), and on a destructor (`~ClassName()`) emits `E0130` (`InvalidDestructorModifier`). Using `override` on module-level statements (`package`, `import`, `alias`) triggers `E0185` (`ModifierOnModuleStatement`), and placing it before a local variable inside a function triggers `E0117` (`ModifierOnLocalVariable`).

---

## Contextual Rules, Modifiers, and Type Semantics

In [`pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), `override` undergoes strict modifier-compatibility and base-signature verification. If `override` appears on a non-method declaration such as a class or free function, the binder emits `E0277` (`OverrideOnNonMethod`); on a field, constructor, or interface method declaration, it emits `E0275` (`ModifierNotApplicableToDeclaration`).

Within a class method, `override` cannot combine with `static`, `private`, or `native`—each combination triggers `E0274` (`ConflictingModifierCombination`). Static methods do not participate in instance vtable dispatch, `private` methods cannot serve polymorphic base contracts, and `native` stubs bind directly to host symbols in `NativeRegistry` rather than virtual method slots. Combining `override` with `final` is valid and locks that vtable slot against any deeper subclass overrides.

When `method_declaration.modifiers.contains(&Modifier::Override)`, `pass2_type_hierarchy.rs` invokes `find_base_method` along the superclass chain. If no ancestor class declares a method with the same name, the binder emits `E0282` (`OverrideWithoutBaseMethod`). If an ancestor method exists and carries `Modifier::Final`, the binder emits `E0267` (`FinalMethodOverridden`). Next, the binder checks whether the base method is marked `virtual` or `abstract`, or matches a method signature from any interface declared in the base class's `implements` list; if none of those conditions hold, the binder emits `E0283` (`OverrideNonVirtualMethod`).

Signature compatibility is enforced strictly against the base method's `Type::FunctionPointer { return_type, parameter_types }`. Both the parameter type list (in order and arity) and the return type must match identically (`base_params == &parameter_types && **base_ret == return_type`); any discrepancy emits `E0207` (`MethodOverrideMismatch`) formatting the expected and found signatures. Furthermore, inside [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), invoking an `override` method on `this` inside a class destructor (`~ClassName()`) is forbidden with `E0320` (`VirtualCallInDestructorForbidden`) for the same object-teardown safety reason as `virtual` methods.

> [!IMPORTANT]
> When implementing an interface method directly on a class (`class User implements IGreeter`), `override` is accepted on the implementing method (`public override void greet()`), and `pass2_type_hierarchy.rs` maps the method into both `vtable_methods` and `itable_methods`. When extending a base class that declared a `virtual` or `abstract` method, `override` is mandatory (`E0207` if omitted on a `virtual` method, `E0206` if an `abstract` method remains unimplemented).

---

## Ownership, Lowering, and Runtime Behavior

During layout construction in [`pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), each subclass begins with a clone of its superclass's `vtable_methods`, `method_slots`, and `itable_methods`. When an instance `override` method is registered, the binder scans `class_layout.vtable_methods` for an existing entry matching both `name` and `symbol_type` (`Type::FunctionPointer`). Upon finding that slot, it overwrites `*slot = method_id` in place rather than appending a new vtable slot, updates `method_slots` mappings (`mangled_slot`, `arity_slot`, and `method_name`), and updates every matching `old_id` slot in `class_layout.itable_methods` so interface calls (`OpCode::CallInterface`) also resolve directly to the overriding implementation.

Like `virtual`, `override` methods are excluded from pre-emission inlining in [`ast_inliner.rs`](../../../../crates/solix-compilation/src/phases/optimizer/ast_inliner.rs) because calls made through a base reference must preserve dynamic dispatch. In [`pipeline.rs`](../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs), `Modifier::Override` is exported as `DeclarationModifier::Override` for cross-package symbol metadata. Inside an `override` body, calls to `super.method_name(...)` resolve statically to the immediate parent class's `SymbolId` rather than looping back through the receiver's runtime vtable.

At runtime in [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs), invoking an overridden method via a base class reference executes `OpCode::CallVirtual` (reading `vtable_id` from the heap object header word) and quickens monomorphic sites to `OpCode::CallVirtualDirect`. Invoking it through an interface-typed reference executes `OpCode::CallInterface`, indexing the concrete class's `itable` populated during hierarchy binding. Receiver ownership follows standard [Deterministic ARC](../../runtime/memory/arc.md): `this` is passed in register `r0` without altering the object's reference count across the call boundary unless copied into a persistent location.

---

## Verified Examples and Anti-Patterns

The valid example below illustrates `override` fulfilling an `abstract` method, replacing a `virtual` method while delegating to `super`, and sealing a further override with `final override`.

```solix
package spec.modifiers.override_demo;

import solix.io.Console;

public abstract class Transport {
    public abstract int32 max_speed();

    public virtual string describe() {
        return "Transport(speed=" + this.max_speed().to_string() + ")";
    }
}

public class ElectricTrain extends Transport {
    public override int32 max_speed() {
        return 300;
    }

    public final override string describe() {
        return "ElectricTrain -> " + super.describe();
    }
}

public class Main {
    public static int32 main() {
        Transport carrier = new ElectricTrain();
        Console::println(carrier.describe());
        return 0;
    }
}
```

In `ElectricTrain`, `max_speed()` fulfills the `abstract` contract from `Transport`, while `final override` on `describe()` replaces `Transport::describe()` in the vtable, calls the inherited implementation via `super.describe()`, and prevents any subclass of `ElectricTrain` from overriding `describe()` again.

The anti-pattern below shows four compile-time failures enforced by `pass2_type_hierarchy.rs`: overriding a method that does not exist in any base class (`E0282`), overriding a non-virtual concrete base method (`E0283`), mismatching the base method's return or parameter types (`E0207`), and combining `override` with `private` (`E0274`).

```solix
// Anti-Pattern: invalid override targets, signature mismatch, and conflicting visibility
package spec.modifiers.override_anti_pattern;

public class BaseLogger {
    public void write_non_virtual(string text) { }

    public virtual int32 compute_level(int32 priority) {
        return priority;
    }
}

public class BrokenLogger extends BaseLogger {
    public override void write_non_virtual(string text) { }     // E0283: OverrideNonVirtualMethod
    public override void nonexistent_hook() { }                 // E0282: OverrideWithoutBaseMethod
    public override string compute_level(int32 priority) {      // E0207: MethodOverrideMismatch (return type mismatch)
        return "high";
    }
    private override int32 extra_conflict() { return 0; }       // E0274: ConflictingModifierCombination ('private' with 'override')
}
```

Each invalid `override` declaration is rejected during type hierarchy binding with an exact source span and diagnostic code.

---

## References

### Uses / Redirects To
- [Modifiers Index](README.md) — Parent overview of all 14 declaration and member modifiers in Solix.
- [Virtual Modifier](virtual.md) — Base method modifier enabling dynamic vtable dispatch.
- [Abstract Modifier](abstract.md) — Bodyless base contract modifier fulfilled by concrete `override` methods.
- [Final Modifier](final.md) — Seals an `override` method (`final override`) against further subclass replacement.
- [Binder Errors](../../compilation/diagnostics/binder_errors.md) — Diagnostic reference for `E0207`, `E0267`, `E0274`, `E0275`, `E0277`, `E0282`, `E0283`, and `E0320`.
- [Binder Type Hierarchy](../../compilation/pipeline/binder/type_hierarchy.md) — Vtable slot replacement and `itable` propagation rules.
- [Objects & Vtables](../../runtime/execution/objects_and_vtables.md) — Runtime `CallVirtual` and `CallInterface` table indexing.

### Used By / Referenced From
- [Modifiers Index](README.md) — Indexes `override` under Dynamic Dispatch for instance methods.
- [Method Declaration](../statements/declarations/method.md) — Documents `override` on class methods replacing inherited slots.
- [Classes & OOP Guide](../../../guide/06_classes_and_oop.md) — Shows idiomatic `override` implementation syntax on subclasses and interfaces.
