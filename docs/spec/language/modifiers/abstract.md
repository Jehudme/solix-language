# Modifier: `abstract`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `abstract` modifier defines incomplete inheritance contracts on classes and class methods. When applied to a [class declaration](../statements/declarations/class.md), `abstract` marks the type as a base blueprint that cannot be instantiated directly with `new`, allowing it to declare both concrete shared members and bodyless `abstract` methods that concrete subclasses must implement. When applied to a [method declaration](../statements/declarations/method.md) inside an `abstract` class, `abstract` establishes a required virtual dispatch slot without supplying a method body, forcing every concrete derived class to provide an explicit `override` implementation.

Solix enforces `abstract` as an explicit structural boundary between reusable partial implementations and pure behavioral contracts (`interface`). While an [interface declaration](../statements/declarations/interface.md) defines only method signatures with no instance fields or constructors, an `abstract` class may hold instance state, static members, constructors invoked via `: super(...)`, destructors (`~ClassName()`), and concrete helper methods alongside its `abstract` slots. Separating these roles keeps multiple-interface dispatch tables (`itable`) distinct from single-inheritance class layouts and virtual method tables (`vtable`).

Across the compiler pipeline, `abstract` flows cleanly from lexical tokenization (`TokenKind::KeywordAbstract`) through parser structural validation (`Modifier::Abstract`), hierarchical layout and slot checking in [Binder Type Hierarchy](../../compilation/pipeline/binder/type_hierarchy.md), instantiation enforcement in [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md), and metadata export into `.slxb` binaries. By checking completeness and signature conformance before bytecode emission, the compiler guarantees that no runtime `CallVirtual` dispatch can ever land on an unimplemented abstract slot.

> [!NOTE]
> For how `abstract` slots map into concrete subclass dispatch tables and polymorphic calls, inspect [Override Modifier](override.md), [Virtual Modifier](virtual.md), and [Objects & Vtables](../../runtime/execution/objects_and_vtables.md).

---

## Syntax and Lexical Grammar

```ebnf
abstract_class_decl   ::= { class_visibility } "abstract" [ "final" ] "class" qualified_name
                          [ generic_params ] [ "extends" type_annotation ]
                          [ "implements" type_annotation { "," type_annotation } ]
                          "{" { class_member } "}" ;

abstract_method_decl  ::= { method_visibility } "abstract" [ "final" ]
                          return_type identifier [ generic_params ]
                          "(" [ parameter_list ] ")" ";" ;

class_visibility      ::= "public" | "internal" ;
method_visibility     ::= "public" | "protected" | "internal" ;
```

During parsing in [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_modifiers` collects any leading sequence of modifier keywords into a `Vec<Modifier>` before dispatching on the declaration head (`class`, `interface`, `enum`, field, or method). Modifiers may appear in any order relative to visibility modifiers, though idiomatic Solix places visibility first (`public abstract class` or `protected abstract void`). Repeating `abstract` on the same declaration triggers `E0172` (`DuplicateModifierOnDeclaration`), and combining more than one visibility modifier triggers `E0173` (`ConflictingVisibilityModifiers`).

Parser-level `validate_modifiers` accepts `Modifier::Abstract` strictly on `"class"` and `"method"` declarations. Placing `abstract` on an `interface` emits `E0197` (`InvalidInterfaceModifier`), on an `enum` emits `E0198` (`InvalidEnumModifier`), on a free function emits `E0199` (`InvalidFreeFunctionModifier`), on an operator overload emits `E0200` (`InvalidOperatorModifier`), and on a destructor (`~ClassName()`) emits `E0130` (`InvalidDestructorModifier`). Placing `abstract` before a `package`, `import`, or `alias` statement triggers `E0185` (`ModifierOnModuleStatement`), and placing it inside a function body on a local variable triggers `E0117` (`ModifierOnLocalVariable`).

For `abstract` methods, the parser checks `is_abstract_or_native` immediately after parsing the parameter list. If an opening brace `{` follows instead of a terminating semicolon `;`, the parser records `E0138` (`AbstractOrNativeMethodWithBody`) and recovers by parsing the unexpected block so downstream passes can still inspect the signature. Combining `abstract` with `extern` on a declaration or placing an `abstract` method inside an `extern class` emits `E0156` (`InvalidExternModifier`).

> [!WARNING]
> An `abstract` method declaration must end with `;` rather than `{ ... }`. Supplying a body on an `abstract` method always triggers parser diagnostic `E0138` (`AbstractOrNativeMethodWithBody`) documented in [Parser Errors](../../compilation/diagnostics/parser_errors.md).

---

## Contextual Rules, Modifiers, and Type Semantics

Semantic validation in [`pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs) and [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs) enforces the structural invariants of `abstract` across the inheritance graph. Declaring an `abstract` method inside a non-abstract class is rejected with `E0264` (`AbstractMethodInNonAbstractClass`), because any class with unimplemented slots cannot safely be instantiated. Applying `abstract` to an interface declaration redundantly triggers `E0274` (`ConflictingModifierCombination`), while applying `abstract` to a field or constructor triggers `E0275` (`ModifierNotApplicableToDeclaration`).

Within a method declaration, `abstract` conflicts with `static`, `private`, `inline`, `native`, `extern`, and `virtual`, each emitting `E0274` (`ConflictingModifierCombination`). Static methods have no receiver `this` for dynamic dispatch, `private` methods cannot be overridden by subclasses, `inline` and `native` require concrete or host-bound implementations, `extern` links to pre-compiled external signatures, and `virtual` is rejected alongside `abstract` because an `abstract` method already introduces a virtual dispatch slot without a default body. Conversely, `abstract` methods compose naturally with `public`, `protected`, and `internal` visibility.

When a subclass extends an `abstract` base class, `pass2_type_hierarchy.rs` copies the parent `ClassLayout` in topological inheritance order (base classes before derived classes). A derived class that itself carries `abstract` may leave inherited `abstract` methods unimplemented and may omit methods from declared `implements` interfaces, deferring completion to further subclasses. However, if a concrete (non-`abstract`) class inherits any `abstract` method slot that has not been replaced by an `override` implementation—or fails to implement a method required by an `implements` interface—the binder emits `E0206` (`UnimplementedInterfaceMethod`).

Every overriding implementation in a derived class must explicitly declare `override` and match the exact parameter types and return type of the `abstract` base declaration (`Type::FunctionPointer` equality). Omitting `override` or mismatching parameter or return types triggers `E0207` (`MethodOverrideMismatch`), while attempting to override a method sealed with `final` in an intermediate ancestor emits `E0267` (`FinalMethodOverridden`). During type checking in `pass3_type_checking.rs`, bodyless `abstract` methods skip the `MissingReturn` (`E0212`) check, and any `new AbstractClass(...)` allocation expression—including interfaces—is rejected with `E0217` (`CannotInstantiateAbstractType`).

> [!IMPORTANT]
> Variables, parameters, and return types may still have the static type of an `abstract` class (`Shape item = new Circle();`). Only direct object construction via `new` is prohibited (`E0217`), allowing polymorphic references to concrete subclasses under standard subtype widening.

---

## Ownership, Lowering, and Runtime Behavior

An `abstract` class defines a real `ClassLayout` in [`pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs) even though it is never allocated on the VM heap directly. Its instance fields, `reference_field_offsets`, `weak_field_offsets`, `field_types`, `vtable_methods`, and `itable_methods` form the prefix layout inherited verbatim by every concrete subclass. Because field offsets and vtable slot indices are preserved at identical positions across the inheritance chain, bytecode instructions emitted against an `abstract` base type (`GetField`, `SetField`, `CallVirtual`) operate safely on any concrete subclass instance without offset adjustment.

During AST optimization, [`ast_inliner.rs`](../../../../crates/solix-compilation/src/phases/optimizer/ast_inliner.rs) explicitly skips `abstract` methods during candidate collection because they carry no body and require dynamic dispatch. During bytecode emission in [Bytecode Emitter](../../compilation/pipeline/emitter/bytecode_emitter.md), non-`extern` `abstract` classes emit their constructor, concrete methods, and metadata into the `.slxb` container with `DeclarationModifier::Abstract` preserved in `CompiledClass` flags for downstream package verification. Any bodyless `abstract` method receives a minimal placeholder `CompiledFunction` containing a single `OpCode::Return` instruction and occupies its assigned slot index in the `abstract` class's `vtable_methods`.

When a concrete subclass overrides the `abstract` method, `pass2_type_hierarchy.rs` overwrites that inherited slot in the subclass's `vtable_methods` and updates any matching interface dispatch slot in `itable_methods` to point to the concrete `SymbolId`. At runtime inside the [Register VM Interpreter](../../runtime/execution/interpreter.md), calling an `abstract` method on a polymorphic receiver executes `OpCode::CallVirtual` (reading the concrete instance's `vtable_id` from bytes `0..4` of its heap payload) and quickens monomorphic sites in-place to `OpCode::CallVirtualDirect`. Object ownership and [Deterministic ARC](../../runtime/memory/arc.md) apply uniformly to concrete instances held through `abstract`-typed variables: assignments retain (`inc_ref`) and scope exits release (`dec_ref`), invoking the concrete subclass destructor chain when the strong reference count drops to zero.

---

## Verified Examples and Anti-Patterns

The idiomatic example below declares an `abstract` base class `Shape` with a constructor, a concrete helper method, and an `abstract` method `compute_area()`, then implements it in a concrete subclass `Rectangle` invoked polymorphically from `Main::main`.

```solix
package spec.modifiers.abstract_demo;

import solix.io.Console;

public abstract class Shape {
    protected string label;

    protected Shape(string shape_label) {
        this.label = shape_label;
    }

    public abstract float64 compute_area();

    public void print_summary() {
        float64 area_value = this.compute_area();
        Console::println(this.label + ": " + area_value.to_string());
    }
}

public class Rectangle extends Shape {
    private float64 width;
    private float64 height;

    public Rectangle(string rect_label, float64 rect_width, float64 rect_height) : super(rect_label) {
        this.width = rect_width;
        this.height = rect_height;
    }

    public override float64 compute_area() {
        return this.width * this.height;
    }
}

public class Main {
    public static int32 main() {
        Shape figure = new Rectangle("Panel", 4.0, 5.5);
        figure.print_summary();
        return 0;
    }
}
```

In `Shape`, `compute_area()` uses `;` with no body and pairs `public` with `abstract`, while `Rectangle` chains to the protected `Shape` constructor via `: super(rect_label)` and fulfills the slot using `public override float64 compute_area()`. Calling `figure.print_summary()` executes the inherited concrete method, which dispatches `this.compute_area()` through `Rectangle`'s populated vtable slot.

The anti-pattern below demonstrates four compile-time failures enforced by the parser and binder: an `abstract` method inside a non-abstract class (`E0264`), an `abstract` method given a body (`E0138`), an illegal `abstract virtual` combination (`E0274`), and direct instantiation of an `abstract` class (`E0217`).

```solix
// Anti-Pattern: violates abstract parser and semantic invariants
package spec.modifiers.abstract_anti_pattern;

public abstract class BaseWidget {
    public abstract virtual void draw_conflict(); // E0274: ConflictingModifierCombination ('abstract' with 'virtual')
    public abstract void body_present() { }       // E0138: AbstractOrNativeMethodWithBody
}

public class ConcreteWidget {
    public abstract void invalid_owner();         // E0264: AbstractMethodInNonAbstractClass
}

public class Main {
    public static int32 main() {
        BaseWidget widget = new BaseWidget();     // E0217: CannotInstantiateAbstractType
        return 0;
    }
}
```

Each violation fails deterministically before bytecode generation, ensuring abstract contracts cannot bypass concrete subclass implementation or produce unimplemented vtable entries.

---

## References

### Uses / Redirects To
- [Modifiers Index](README.md) — Parent overview of all 14 declaration and member modifiers in Solix.
- [Virtual Modifier](virtual.md) — Companion dispatch modifier for base methods that provide a default overridable body.
- [Override Modifier](override.md) — Subclass implementation modifier required to fulfill inherited `abstract` methods.
- [Final Modifier](final.md) — Inheritance lock modifier that prevents further subclassing or overriding.
- [Parser Errors](../../compilation/diagnostics/parser_errors.md) — Formal diagnostic definitions for `E0138`, `E0156`, `E0172`, `E0173`, `E0197`–`E0200`, and `E0130`.
- [Binder Errors](../../compilation/diagnostics/binder_errors.md) — Formal diagnostic definitions for `E0206`, `E0207`, `E0217`, `E0264`, `E0267`, `E0274`, and `E0275`.
- [Binder Type Hierarchy](../../compilation/pipeline/binder/type_hierarchy.md) — Topological class layout, vtable slot construction, and abstract completeness verification.
- [Objects & Vtables](../../runtime/execution/objects_and_vtables.md) — Runtime vtable indexing and polymorphic call dispatch mechanics.

### Used By / Referenced From
- [Modifiers Index](README.md) — Indexes `abstract` as the Inheritance Contract modifier across classes and class methods.
- [Class Declaration](../statements/declarations/class.md) — References `abstract` as an allowed class declaration modifier.
- [Method Declaration](../statements/declarations/method.md) — References `abstract` for bodyless abstract class method signatures.
- [Classes & OOP Guide](../../../guide/06_classes_and_oop.md) — Introduces Solix inheritance and polymorphism patterns built on base classes and interfaces.
