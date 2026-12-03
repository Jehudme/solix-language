# Class Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass1_symbol_discovery.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass1_symbol_discovery.rs), [`crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), [`crates/solix-compilation/src/phases/binder/layout.rs`](../../../../../crates/solix-compilation/src/phases/binder/layout.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

A `class` declaration defines a nominal, heap-allocated reference type that encapsulates typed state, deterministic initialization and cleanup, polymorphic virtual dispatch, and overloaded operators. Modeled as `ClassDeclaration` in [`declarations.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs), a class acts as Solix's primary object-oriented abstraction: every concrete instance resides on the `VirtualHeap`, carries an 8-byte object header linking it to its runtime dispatch table, and participates in deterministic Automatic Reference Counting ([ARC](../../../runtime/memory/arc.md)). Classes support single superclass inheritance via `extends`, multi-interface conformance via `implements`, compile-time generic parameterization, and nested `class`, `interface`, and `enum` declarations.

Solix enforces single inheritance for classes alongside multiple interface implementation to guarantee predictable prefix-compatible field layouts and single-table virtual method dispatch without diamond-inheritance ambiguity. Because every subclass extends its base class's byte offsets directly, field reads and writes compile to constant-offset instructions regardless of runtime polymorphism, while virtual and overridden methods occupy fixed slot indices inside the class's compiled dispatch vector.

> [!NOTE]
> For detailed contracts on individual class members, see [Field Declaration](field.md), [Method & Function Declaration](method.md), [Constructor Declaration](constructor.md), [Destructor Declaration](destructor.md), and [Operator Overload Declaration](operator.md).

Across the compiler pipeline, class declarations progress through four tightly coupled stages. First, `ParserState::parse_class_declaration` validates class-level modifiers, parses optional namespace qualification and generic parameters, and collects `ClassMember` nodes while rejecting loose executable statements inside the class body (`E0128`). Next, [Pass 1 Symbol Discovery](../../../compilation/pipeline/binder/symbol_discovery.md) registers each class's `SymbolEntry` and captures generic declarations into `GenericBlueprintRegistry` for on-demand monomorphization. [Pass 2 Type Hierarchy](../../../compilation/pipeline/binder/type_hierarchy.md) then validates `extends` and `implements` targets, detects inheritance cycles (`E0204`), computes `ClassLayout` field offsets and reference bitmasks, and constructs VTables and ITables before [Pass 3 Type Checking](../../../compilation/pipeline/binder/type_checking.md) verifies member bodies and instantiation rules. Finally, the [Object Model Emitter](../../../compilation/pipeline/emitter/object_model.md) translates `ClassLayout` into `CompiledClass` runtime metadata paired with `AllocObject` and `@ctor` initialization sequences.

## Syntax and Lexical Grammar

```ebnf
class_decl      ::= [ class_modifiers ] "class" qualified_ident [ generic_params ]
                    [ "extends" type_annotation ] [ "implements" type_list ]
                    "{" { class_member } "}" ;
class_modifiers ::= { "public" | "internal" | "abstract" | "final" | "extern" } ;
qualified_ident ::= ident { "::" ident } ;
type_list       ::= type_annotation { "," type_annotation } ;
class_member    ::= field_decl | method_decl | constructor_decl | destructor_decl
                  | operator_decl | class_decl | interface_decl | enum_decl ;
```

In [`parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_top_level_element` and `parse_class_member` greedily collect leading modifier keywords via `parse_modifiers()` before dispatching on `TokenKind::KeywordClass`. Inside `parse_class_declaration`, the parser immediately calls `validate_modifiers` against the five permitted class modifiers (`public`, `internal`, `abstract`, `final`, `extern`), then invokes `parse_qualified_name()` to split any `::`-delimited namespace segments into `namespace_path` and the final class identifier into `name_span`. When `<` follows the class name, `parse_generic_params()` parses comma-separated [Generic Type & Method Parameters](generic.md) with optional `: BoundOne + BoundTwo` constraints and trailing `...` variadic markers, emitting `E0165` (`ExpectedCloseAngle`) if the closing `>` is missing, `E0188` (`MalformedTypeBound`) on an empty bound after `:`, or `E0136` (`VariadicParameterNotLast`) if a variadic type parameter precedes another parameter.

The optional inheritance clauses follow strict syntactic ordering: `extends` must precede `implements`, and each expects a valid [Static Type System](../../types.md) annotation (`E0181` `ExpectedSuperclassList` if `extends` is not followed by a type start, and `E0180` `ExpectedInterfaceList` if `implements` is not followed by one or more comma-separated types). Opening and closing braces are required (`E0162` `ExpectedOpenBrace` and `E0161` `ExpectedCloseBrace`), and while parsing members, `parse_class_declaration` temporarily sets `enclosing_class_name`, `inside_class`, `inside_extern_class`, `inside_generic_class`, and resets `destructors_in_class` to zero. If any member fails to parse, the parser records the error and advances with `synchronize_after` so subsequent members still produce diagnostics.

Inside the class body, `parse_class_member` immediately rejects control-flow keywords, block braces, or literal tokens (`break`, `continue`, `return`, `throw`, `if`, `while`, `do`, `for`, `switch`, `try`, `{`, numbers, strings, characters) with `E0128` (`StatementDirectlyInClass`). A leading `~` dispatches to destructor parsing while verifying zero modifiers (`E0130`), at most one destructor per class (`E0129`), and exact name matching against the enclosing class (`E0131`). An un-typed `ClassName(...)` matching `enclosing_class_name` dispatches to constructor parsing, whereas any mismatched bare `Identifier(...)` constructor triggers `E0133` (`ConstructorNameMismatch`), and a constructor prefixed with a return type triggers `E0134` (`ConstructorReturnType`). Nested `enum`, `class`, and `interface` declarations and `operator` overloads dispatch on their respective keywords before general `type_annotation ident` lookahead distinguishes methods from fields.

## Contextual Rules, Modifiers, and Type Semantics

Class declarations are valid at the top level of a compilation unit (`ProgramAst::declarations`) and nested directly inside another class body (`ClassMember::Class`). Attempting to declare a `class` inside any function, method, constructor, or executable block triggers `E0114` (`ClassInLocalScope`) during parsing, and declaring a class inside an `interface` body is invalid because interfaces permit only method signatures. When a top-level class omits an explicit `::` namespace prefix and is declared in the default empty package, [Pass 1 Symbol Discovery](../../../compilation/pipeline/binder/symbol_discovery.md) verifies that its identifier does not collide with any known package name or package namespace segment (`E0321` `SymbolCollidesWithPackageName`), and rejects duplicate fully qualified class names with `E0202` (`DuplicateSymbol`).

Modifier validation spans both parsing and semantic binding. At parse time, `validate_modifiers` rejects duplicate modifiers (`E0172`), forbids combining `public` and `internal` (`E0173` `ConflictingVisibilityModifiers`), and rejects class-incompatible keywords such as `private`, `protected`, `static`, `inline`, `virtual`, `override`, `const`, `weak`, or `native` with `E0196` (`InvalidClassModifier`). During [Pass 2 Type Hierarchy](../../../compilation/pipeline/binder/type_hierarchy.md), the binder additionally guards AST-level modifier invariants by emitting `E0278` (`NativeOnNonMethodOrFunction`) for `native`, `E0275` (`ModifierNotApplicableToDeclaration`) for `const` or `weak`, `E0276` (`VirtualOnNonMethod`) for `virtual`, and `E0277` (`OverrideOnNonMethod`) for `override`. A class marked [`abstract`](../../modifiers/abstract.md) may contain bodyless `abstract` methods (`E0264` `AbstractMethodInNonAbstractClass` if an `abstract` method appears in a concrete class) and cannot be instantiated directly with `new` (`E0217` `CannotInstantiateAbstractType`). Conversely, a class marked [`final`](../../modifiers/final.md) prohibits any subclass from inheriting from it (`E0235` `CannotInheritFromFinalClass`), and a class marked [`extern`](../../modifiers/extern.md) represents an externally linked type whose fields cannot carry inline initializers (`E0154` `ExternWithInitializer`).

> [!IMPORTANT]
> For library targets (`target_kind == TargetKind::Library`), `validate_library_public_api_visibility` inspects every `public` class's superclass, implemented interfaces, `public`/`protected` fields, and `public`/`protected` method signatures. Exposing a type imported from a `private` dependency emits `E0328` (`PrivateDependencyTypeLeak`); see [Visibility & Package Leak Audit](../../../compilation/pipeline/binder/visibility_audit.md).

Pass 2 resolves inheritance and builds layouts in topological depth order so every base class's `ClassLayout` is complete before any derived class is processed. If an `extends` annotation resolves to an `interface`, an `enum`, or a non-class primitive, Pass 2 emits `E0205` (`InvalidBaseClass`), or `E0201` (`UndefinedSymbol`) if the name cannot be resolved. Walking the `class_inheritance_edges` graph detects self-referential or multi-hop inheritance loops and emits `E0204` (`CyclicInheritance`), breaking the cyclic edge so layout generation can continue safely. Every type listed in `implements` must resolve to an `interface` (`E0237` `ImplementedTypeMustBeInterface`), and any concrete (non-`abstract`) class that omits an implementation for a method required by its implemented interfaces—or fails to implement an inherited `abstract` base method—triggers `E0206` (`UnimplementedInterfaceMethod`).

## Ownership, Lowering, and Runtime Behavior

Every Solix class is an ARC-managed reference type (`Type::is_reference_type() == true` and `Type::is_gc_managed_reference_type() == true`). Variables, parameters, and fields of class type hold 8-byte managed references pointing into the `VirtualHeap`, and `null` is assignable to any class-typed variable. Unlike value-typed primitives and enums, class assignments copy the reference handle and retain ownership, while assignments to `weak` class fields store non-owning references tracked via generation counters (`weak_field_offsets`) so cyclic parent-child object graphs do not leak.

During Pass 2, `ClassLayout` in [`layout.rs`](../../../../../crates/solix-compilation/src/phases/binder/layout.rs) reserves an initial 8-byte header (`instance_size_bytes = 8`) for runtime object metadata and `vtable_id`, then inherits the superclass's `field_offsets`, `reference_field_offsets`, `weak_field_offsets`, `vtable_methods`, `method_slots`, `itable_methods`, and `field_types` before laying out newly declared instance fields sequentially with a minimum slot step of `field_size.max(4)` bytes (`4` bytes for enums and 32-bit primitives, `8` bytes for 64-bit primitives and object references). During bytecode emission, `compile_class_layout` in [`object_model.rs`](../../../../../crates/solix-compilation/src/phases/emitter/object_model.rs) converts `ClassLayout` into a runtime `CompiledClass` descriptor recording `vtable`, compacted `(iface_id, method_vtable_slots)` `itable` entries, `destructor_id`, and the sorted `reference_field_offsets` and `weak_field_offsets` lists used by the runtime deallocator and [Cycle Collector](../../../runtime/memory/cycle_collector.md).

Instantiating a concrete class via `new ClassName(args)` lowers in [`emitter.rs`](../../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) to `OpCode::AllocObject` (passing `vtable_id` and `instance_size_bytes`, or `OpCode::AllocObjectExtern` when `is_extern` is true), followed by `OpCode::CallDirect` (or `OpCode::CallExtern`) invoking the resolved constructor `@ctor` with `this` in the first window register. Inside `@ctor`, the compiler emits `: super(...)` chaining first and then evaluates instance field initializers into `OpCode::SetField` instructions before executing the constructor body. At runtime, objects live in 8-byte aligned `VirtualHeap` blocks headed by an 8-byte [Object Layout](../../../runtime/memory/object_layout.md) `BlockHeader` encoding the 26-bit ARC reference count, cycle-collector `GcColor`, `BlockTag::Object`, and generation metadata. Virtual method calls (`CallVirtual`, quickened to `CallVirtualDirect`) and interface calls (`CallInterface`) dispatch through the class's compiled [Objects & VTables](../../../runtime/execution/objects_and_vtables.md), and when the reference count drops to zero, the runtime executes `destructor_id` (`~ClassName()`) and cascades `DecRef` across `reference_field_offsets`.

## Verified Examples and Anti-Patterns

The valid example below declares an `abstract` base class implementing a `public` interface, a `final` concrete subclass with an instance field, constructor chaining, and an overridden virtual method, and a `Main` entry point that exercises polymorphic dispatch.

```solix
package app.class_demo;

import solix.io.Console;

public interface IDescribable {
    string describe();
}

public abstract class Entity implements IDescribable {
    protected string entity_label;

    protected Entity(string initial_label) {
        this.entity_label = initial_label;
    }

    public abstract int32 priority();

    public virtual string describe() {
        return this.entity_label;
    }
}

public final class TaskItem extends Entity {
    private int32 task_priority;

    public TaskItem(string title, int32 initial_priority) : super(title) {
        this.task_priority = initial_priority;
    }

    public override int32 priority() {
        return this.task_priority;
    }

    public override string describe() {
        return super.describe() + " [priority=" + this.task_priority + "]";
    }
}

public class Main {
    public static int32 main() {
        Entity active_item = new TaskItem("Compile spec", 1);
        Console::println(active_item.describe());
        return 0;
    }
}
```

The anti-pattern below illustrates invalid class constructs caught across parsing and semantic binding: applying disallowed class modifiers (`E0196`), inheriting from a `final` class (`E0235`), omitting a required interface method (`E0206`), placing executable statements directly in a class body (`E0128`), and instantiating an `abstract` class (`E0217`).

```solix
// Anti-Pattern: invalid class modifiers, inheritance rules, and instantiation
package app.class_invalid;

public interface IRunnable {
    void execute();
}

public final class SealedBase {
}

public abstract class AbstractNode {
}

// static class BadModifier {}                      // E0196: InvalidClassModifier
// public class DerivedSealed extends SealedBase {} // E0235: CannotInheritFromFinalClass
// public class IncompleteTask implements IRunnable {} // E0206: UnimplementedInterfaceMethod

public class BadBody {
    // Console::println("not allowed here");        // E0128: StatementDirectlyInClass
}

public class Main {
    public static int32 main() {
        // AbstractNode node = new AbstractNode();  // E0217: CannotInstantiateAbstractType
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Categorizes `class` among Solix's fourteen top-level, member, and local declaration forms.
- [Static Type System](../../types.md) — Defines type annotations accepted in `extends`, `implements`, generic bounds, and member signatures.
- [Modifiers Index](../../modifiers/README.md) — Details `public`, `internal`, `abstract`, `final`, and `extern` class modifier semantics.
- [Field Declaration](field.md) — Specifies instance and `static` fields laid out inside `ClassLayout`.
- [Method & Function Declaration](method.md) — Specifies instance and `static` methods, `virtual`/`override` dispatch, and `abstract` signatures.
- [Constructor Declaration](constructor.md) — Specifies `@ctor` initialization, `: super(...)` chaining, and default field initializer emission.
- [Destructor Declaration](destructor.md) — Specifies deterministic `~ClassName()` cleanup invoked before memory deallocation.
- [Operator Overload Declaration](operator.md) — Specifies class operator overloads allocated in VTable slots.
- [Generic Type & Method Parameters](generic.md) — Specifies `<Param : Bound>` parameterization and `GenericBlueprintRegistry` specialization.
- [Type Hierarchy Pass](../../../compilation/pipeline/binder/type_hierarchy.md) — Details cycle detection (`E0204`), VTable/ITable generation, and `ClassLayout` calculation.
- [Object Layout](../../../runtime/memory/object_layout.md) — Specifies the 8-byte `BlockHeader` and `VirtualHeap` field offsets at runtime.
- [Objects & VTables](../../../runtime/execution/objects_and_vtables.md) — Details runtime `CompiledClass` vtable/itable dispatch and `instanceof` checks.

### Used By / Referenced From
- [Declarations Index](README.md) — Indexes `class` as a core nominal type declaration at file top level and nested class scope.
- [Statements Index](../README.md) — Organizes `class` within the top-level declaration statement hierarchy.
- [Interface Declaration](interface.md) — Relies on classes implementing interface contracts via `implements`.
- [Field Declaration](field.md) — Relies on enclosing class layouts for instance field offsets and ARC reference tracking.
