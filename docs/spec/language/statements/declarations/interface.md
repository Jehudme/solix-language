# Interface Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass1_symbol_discovery.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass1_symbol_discovery.rs), [`crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), [`crates/solix-compilation/src/phases/binder/layout.rs`](../../../../../crates/solix-compilation/src/phases/binder/layout.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

An `interface` declaration defines a pure behavioral contract consisting exclusively of method signatures that implementing classes must satisfy. Represented by `InterfaceDeclaration` in [`declarations.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs), an interface specifies no instance fields, no constructors, no destructors, and no method bodies. Instead, it establishes a nominal, ARC-managed reference type that decouples behavioral capabilities from single-parent class inheritance hierarchies and enables polymorphic dispatch across unrelated concrete classes.

Solix enforces single superclass inheritance for classes while allowing classes to implement arbitrarily many interfaces and allowing interfaces themselves to extend multiple super-interfaces. Separating state inheritance (`class ... extends`) from behavioral subtyping (`interface ... extends` and `class ... implements`) prevents multiple-inheritance field-offset conflicts and constructor-chaining ambiguity while preserving full polymorphic expressiveness. Every interface reference value shares the uniform 64-bit reference model at runtime, and method calls through an interface target resolve cleanly through compiled interface dispatch tables (`itable` entries) via `CallInterface`.

> [!NOTE]
> Because interfaces define contracts rather than concrete storage, `new` expressions targeting an interface type are rejected at compile time with `E0217` (`CannotInstantiateAbstractType`), and interface members cannot hold state (`E0126`) or executable implementations (`E0127`).

Through compilation, `ParserState::parse_interface_declaration` checks interface modifiers, parses optional generic parameters and multiple `extends` super-interfaces, and enforces signature-only method syntax (`;`). [Pass 1 Symbol Discovery](../../../compilation/pipeline/binder/symbol_discovery.md) registers top-level and nested interface symbols along with their generic parameter lists, and [Pass 2 Type Hierarchy](../../../compilation/pipeline/binder/type_hierarchy.md) validates super-interface inheritance, detects interface inheritance cycles (`E0323`), assigns `method_slots` in `ClassLayout`, transitively flattens inherited super-interface methods, and checks that every concrete implementing class populates its ITable (`E0206`). During emission and runtime execution, [Object Model Emitter](../../../compilation/pipeline/emitter/object_model.md) compiles per-class ITable entries and [`reachability.rs`](../../../../../crates/solix-compilation/src/phases/emitter/reachability.rs) compacts live interface identifiers so `CallInterface` executes in constant time.

## Syntax and Lexical Grammar

```ebnf
interface_decl       ::= [ interface_modifiers ] "interface" qualified_ident [ generic_params ]
                         [ "extends" interface_list ] "{" { interface_method_sig } "}" ;
interface_modifiers  ::= { "public" | "internal" | "extern" } ;
qualified_ident      ::= ident { "::" ident } ;
interface_list       ::= type_annotation { "," type_annotation } ;
interface_method_sig ::= [ method_modifiers ] type_annotation ident [ generic_params ]
                         "(" [ param_list ] ")" ";" ;
```

In [`parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_interface_declaration` consumes `TokenKind::KeywordInterface` after `parse_modifiers()` collects leading qualifiers. It calls `validate_modifiers` against the three permitted interface modifiers (`public`, `internal`, `extern`), emitting `E0197` (`InvalidInterfaceModifier`) for any disallowed modifier, `E0172` for duplicates, and `E0173` if `public` and `internal` both appear. After parsing a `::`-qualified name via `parse_qualified_name()` and optional generic type parameters via `parse_generic_params()`, the parser checks for `TokenKind::KeywordExtends`; unlike `class` declarations, `interface` declarations accept a comma-separated list of multiple base interfaces (`super_interfaces`), emitting `E0180` (`ExpectedInterfaceList`) if `extends` is not followed by a valid type annotation start.

After consuming `{` (`E0162` if absent), `parse_interface_declaration` sets `self.inside_interface = true` and loops until `}` (`E0161` if absent). Inside the interface body, the parser enforces strict structural rules: encountering `~` parses and rejects a destructor with `E0125` (`InterfaceDestructor`), encountering a type and identifier not followed by `(` or `<` records `E0126` (`InterfaceField`) and skips any optional `= expr;` initializer to recover cleanly, and encountering a method declaration with a `{ ... }` body triggers `E0127` (`InterfaceMethodWithBody`). Only method signatures terminated by `;` are accepted into `InterfaceDeclaration::methods`.

## Contextual Rules, Modifiers, and Type Semantics

Interfaces may be declared at compilation-unit top level (`ProgramAst::declarations`) or nested inside a class body (`ClassMember::Interface`). Declaring an interface inside a function, method, or statement block emits `E0116` (`InterfaceInLocalScope`) during parsing. Top-level interfaces must not collide with package names or package namespace segments (`E0321` `SymbolCollidesWithPackageName`) or duplicate an existing global symbol (`E0202` `DuplicateSymbol`).

At the interface declaration level, only `public`, `internal`, and `extern` are permitted by the parser. During [Pass 2 Type Hierarchy](../../../compilation/pipeline/binder/type_hierarchy.md), the binder additionally rejects `native` (`E0278` `NativeOnNonMethodOrFunction`) and `abstract` (`E0274` `ConflictingModifierCombination` between `abstract` and `interface`), since interfaces are inherently abstract contracts. Every entry in `super_interfaces` must resolve to an `interface` type; referencing a class, primitive, or enum in an interface `extends` clause emits `E0237` (`ImplementedTypeMustBeInterface`). Pass 2 also performs depth-first cycle detection across the `super_interfaces` graph and emits `E0323` (`CyclicInterfaceInheritance`) if any interface inherits from itself directly or transitively.

Inside an interface body, method signatures accept only `public` or `abstract` (or no modifiers, since interface methods are implicitly public and abstract). Pass 2 iterates over every method's modifiers and emits `E0275` (`ModifierNotApplicableToDeclaration`) if `private`, `protected`, `static`, `native`, `inline`, `virtual`, `override`, `const`, or `weak` appears on an interface method. Parameter types are validated against `void` (`E0254` `VoidTypeNotAllowedHere`), and both return and parameter types must resolve to known types or in-scope interface generic parameters (`E0255` `UnknownTypeInDeclaration`). For library targets, `validate_library_public_api_visibility` inspects every `public` interface's super-interfaces and method signatures for types originating from `private` dependencies, emitting `E0328` (`PrivateDependencyTypeLeak`) if any leak occurs.

> [!IMPORTANT]
> When an interface extends one or more super-interfaces, Pass 2 transitively copies all inherited method symbols into the derived interface's `members` list and assigns sequential `method_slots` in its `ClassLayout`. Consequently, any non-abstract class implementing the derived interface must implement methods from the entire super-interface hierarchy or trigger `E0206` (`UnimplementedInterfaceMethod`).

Every concrete (non-`abstract`) class listing an interface in its `implements` clause must provide an instance method matching each required interface method name (`E0206` `UnimplementedInterfaceMethod` otherwise), and any `abstract` base-class implementation satisfies the contract only if concrete subclasses override it. Furthermore, when a subclass uses `override` on a method whose base class implemented that method through an interface rather than marking it `virtual` explicitly, Pass 2 treats the interface-implemented method as polymorphic and permits the override without requiring `virtual` on the intermediate class.

## Ownership, Lowering, and Runtime Behavior

At the type-system level, `Type::Interface` returns `true` for both `is_reference_type()` and `is_gc_managed_reference_type()`. Variables, fields, and parameters typed as an interface hold standard 8-byte ARC-managed heap object references pointing to an instance of some concrete implementing class. Assigning a concrete class instance to an interface-typed variable or passing it as an interface argument requires no wrapper allocation or boxing: the runtime reference remains the exact same `VirtualHeap` pointer, retaining and releasing the underlying concrete object through the exact same [ARC](../../../runtime/memory/arc.md) `IncRef` and `DecRef` instructions and `~ClassName()` destructor chain.

During Pass 2, each interface receives a sequential `vtable_id` and a `ClassLayout` mapping each signature (including transitively inherited super-interface signatures) to a 0-based slot in `method_slots`. For every implementing class, Pass 2 builds `itable_methods`, mapping each implemented interface (and its super-interfaces) to the implementing class's concrete `SymbolId` entries in slot order. During emission, `compile_class_layout` in [Object Model Emitter](../../../compilation/pipeline/emitter/object_model.md) lowers those mappings into `CompiledClass::itable` pairs `(iface_id, method_vtable_slots)`. Because `OpCode::CallInterface` encodes the target interface ID in an 8-bit field, the reachability and compaction pass ([`reachability.rs`](../../../../../crates/solix-compilation/src/phases/emitter/reachability.rs)) renumbers only reachable interfaces into dense IDs starting at `1`, enforcing the 255-interface encoding limit.

At runtime, calling a method on an interface-typed receiver executes `OpCode::CallInterface`, which reads the receiver object's `vtable_id` from its [Object Layout](../../../runtime/memory/object_layout.md) header, locates the matching `(iface_id, method_vtable_slots)` entry in the concrete class's [Objects & VTables](../../../runtime/execution/objects_and_vtables.md) table, and invokes the target method directly. Dynamic type checks (`instanceof`) and checked casts (`cast(value, ITarget)`) against an interface inspect the runtime class's populated `itable` entries, raising runtime trap `R0006` ([Runtime Traps](../../../runtime/errors/runtime_traps.md)) if an explicit downcast targets an interface the concrete object does not implement.

## Verified Examples and Anti-Patterns

The valid example below demonstrates multi-interface inheritance (`ILoggedSerializer extends ISerializable, IIdentifiable`), a concrete class implementing the combined contract, and polymorphic dispatch through an interface-typed variable.

```solix
package app.interface_demo;

import solix.io.Console;

public interface IIdentifiable {
    string identifier();
}

public interface ISerializable {
    string serialize();
}

public interface ILoggedSerializer extends IIdentifiable, ISerializable {
    void log_summary();
}

public class ConfigRecord implements ILoggedSerializer {
    private string record_key;
    private string record_value;

    public ConfigRecord(string initial_key, string initial_value) {
        this.record_key = initial_key;
        this.record_value = initial_value;
    }

    public string identifier() {
        return this.record_key;
    }

    public string serialize() {
        return this.record_key + "=" + this.record_value;
    }

    public void log_summary() {
        Console::println("Record " + this.identifier() + ": " + this.serialize());
    }
}

public class Main {
    public static int32 main() {
        ILoggedSerializer active_record = new ConfigRecord("timeout_ms", "5000");
        active_record.log_summary();
        return 0;
    }
}
```

The anti-pattern below shows common `interface` errors caught by the parser and binder: adding fields (`E0126`), writing a method body (`E0127`), declaring a destructor (`E0125`), attaching disallowed modifiers like `abstract` (`E0274`) or `static` (`E0275`), forming an interface inheritance cycle (`E0323`), and attempting to instantiate an interface with `new` (`E0217`).

```solix
// Anti-Pattern: invalid interface members, modifiers, cycles, and instantiation
package app.interface_invalid;

// public abstract interface RedundantMod {}        // E0274: ConflictingModifierCombination
// public interface CycleAlpha extends CycleBeta {} // E0323: CyclicInterfaceInheritance
// public interface CycleBeta extends CycleAlpha {} // E0323: CyclicInterfaceInheritance

public interface IBrokenContract {
    // int32 forbidden_field;                       // E0126: InterfaceField
    // ~IBrokenContract() {}                        // E0125: InterfaceDestructor
    // static void bad_static();                    // E0275: ModifierNotApplicableToDeclaration
    // void bad_body() { }                          // E0127: InterfaceMethodWithBody
    void valid_signature();
}

public class Main {
    public static int32 main() {
        // IBrokenContract contract = new IBrokenContract(); // E0217: CannotInstantiateAbstractType
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Categorizes `interface` alongside `class` and `enum` as nominal type declarations.
- [Static Type System](../../types.md) — Defines parameter, return, generic, and `extends` type annotations used in interfaces.
- [Modifiers Index](../../modifiers/README.md) — Details `public`, `internal`, and `extern` interface modifiers and method qualifier rules.
- [Class Declaration](class.md) — Specifies how concrete and abstract classes conform to interfaces via `implements`.
- [Method & Function Declaration](method.md) — Specifies method signature syntax, generic method parameters, and variadic parameters.
- [Type Hierarchy Pass](../../../compilation/pipeline/binder/type_hierarchy.md) — Details interface cycle checks (`E0323`), transitive method inheritance, and `E0206` conformance validation.
- [Object Model Emitter](../../../compilation/pipeline/emitter/object_model.md) — Details lowering of `ClassLayout::itable_methods` into compiled `CompiledClass::itable` tables.
- [Objects & VTables](../../../runtime/execution/objects_and_vtables.md) — Specifies runtime `CallInterface` dispatch and dynamic `instanceof` / downcast checks.

### Used By / Referenced From
- [Declarations Index](README.md) — Indexes `interface` as a top-level and nested behavioral contract declaration.
- [Statements Index](../README.md) — Organizes `interface` within the top-level declaration statement hierarchy.
- [Class Declaration](class.md) — Relies on interface contracts for polymorphic `implements` conformance and ITable generation.
- [Objects & VTables](../../../runtime/execution/objects_and_vtables.md) — Documents runtime dispatch for interface signatures compiled from this declaration.
