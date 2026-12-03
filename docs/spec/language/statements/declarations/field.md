# Field Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/binder/layout.rs`](../../../../../crates/solix-compilation/src/phases/binder/layout.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

A `field` declaration binds a typed storage location either as per-instance or class-wide (`static`) state inside a `class` body, or as a module-level global variable at the top level of a compilation unit. Represented by `FieldDeclaration` in [`declarations.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs), fields enforce explicit static typing and compile-time visibility rules while adapting their storage strategy and [ARC](../../../runtime/memory/arc.md) ownership semantics to their modifiers (`static`, `const`, `weak`, `extern`).

Solix separates per-object instance fields from program-wide `static` fields at both the syntax and memory-partition levels. Instance fields are packed into fixed byte offsets inside each heap-allocated class object, automatically tracked for strong or `weak` reference management during deallocation and cycle collection, and accessed through `.` expressions (`this.total`). By contrast, `static` class fields and top-level module fields occupy indexed slots in the `VirtualHeap` static partition, initialize in topological dependency order inside the synthesized `@init` function before `main()` runs, and resolve through `::` scope resolution (`Counter::instance_count`).

> [!IMPORTANT]
> Fields declared with `weak` store non-owning references that do not increment the target object's ARC reference count and automatically read back as `null` once the target object is deallocated; see [Weak Modifier](../../modifiers/weak.md) for cycle-breaking ownership rules.

Across compilation, `ParserState` parses class fields inside `parse_class_member` and standalone global fields inside `parse_top_level_element`, immediately rejecting access modifiers on standalone fields (`E0175`) and any fields inside interfaces (`E0126`). During binding, [Pass 2 Type Hierarchy](../../../compilation/pipeline/binder/type_hierarchy.md) validates field types (`E0254` for `void`, `E0255` for unknown types), computes `ClassLayout` byte offsets and ARC reference-offset lists, and verifies `weak` applicability (`E0229`), while `BinderPhase` detects circular dependencies across static field initializers (`E0319`). [Pass 3 Type Checking](../../../compilation/pipeline/binder/type_checking.md) verifies initializer assignability (`E0240`), `const` initializer expressions (`E0287`), and access discipline (`E0226`, `E0227`, `E0208`, `E0209`, `E0210`) before [Static Layout](../../../compilation/pipeline/emitter/static_layout.md) and the bytecode emitter emit `GetField`/`SetField` or `GetStatic`/`SetStatic` instructions.

## Syntax and Lexical Grammar

```ebnf
class_field_decl ::= [ field_modifiers ] type_annotation ident [ "=" expression ] ";" ;
global_field_decl::= [ global_modifiers ] type_annotation qualified_ident [ "=" expression ] ";" ;
field_modifiers  ::= { "public" | "protected" | "private" | "internal"
                     | "static" | "const" | "weak" | "extern" } ;
global_modifiers ::= { "static" | "const" | "extern" } ;
qualified_ident  ::= ident { "::" ident } ;
```

Inside a class body, `parse_class_member` in [`parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs) collects leading modifiers via `parse_modifiers()`, parses `type_annotation` and the field identifier (`name_span`), and—whenever no `(`, `<`, or `{` follows the identifier—commits to parsing a field declaration. It calls `validate_modifiers` with the eight permitted field modifiers (`public`, `protected`, `private`, `internal`, `static`, `const`, `weak`, `extern`), checking for duplicate modifiers (`E0172`) and conflicting visibility qualifiers (`E0173`). It then parses an optional `= expression` initializer and requires a trailing `;` (`E0101` `ExpectedSemicolon` or `E0193` `MissingOperatorInExpression` if absent). Unlike local variable declarations, field declarations do not support comma-separated multi-declarator lists; each field requires its own type annotation and terminating semicolon.

At compilation-unit top level, `parse_top_level_element` parses a `FieldDeclaration` when leading modifiers or a type annotation followed by a `::`-qualified name is not followed by `(` or `<`. Top-level global fields forbid access visibility modifiers (`public`, `protected`, `private`, `internal`), emitting `E0175` (`StandaloneFieldWithAccessModifier`) if any appears, and enforce `E0156` (`InvalidExternModifier`) if `extern` is combined with `native`, `inline`, or `abstract`. In both class and top-level contexts, if a field is marked `extern` or lies inside an `extern class` (`inside_extern_class`), providing an `= expression` initializer triggers `E0154` (`ExternWithInitializer`).

## Contextual Rules, Modifiers, and Type Semantics

Fields are valid strictly inside a `class` body (`ClassMember::Field`) or at the top level of a compilation unit (`Declaration::Field`). Attempting to declare a field inside an `interface` emits `E0126` (`InterfaceField`), and placing `public`, `private`, `static`, or `weak` qualifiers before a variable inside a function or method block emits `E0117` (`ModifierOnLocalVariable`). Within a class hierarchy, a derived class cannot declare an instance field with the same identifier as an inherited field from any superclass; [Pass 2 Type Hierarchy](../../../compilation/pipeline/binder/type_hierarchy.md) checks `class_layout.field_offsets.contains_key(field_name)` and emits `E0202` (`DuplicateSymbol`).

Modifier compatibility is enforced across Pass 2 and Pass 3. Pass 2 rejects `virtual`, `override`, `abstract`, and `inline` on both class fields and top-level fields with `E0275` (`ModifierNotApplicableToDeclaration`), and rejects `native` with `E0278` (`NativeOnNonMethodOrFunction`); top-level fields additionally reject `weak` with `E0275`. A field's type cannot be `void` (`E0254` `VoidTypeNotAllowedHere`) and must resolve to a known type or an in-scope enclosing class generic parameter (`E0255` `UnknownTypeInDeclaration`). When `weak` is applied to a class field, Pass 2 checks `unwrapped_field_type.is_reference_type()` and emits `E0229` (`InvalidWeakModifier`) if the field has a primitive or enum type. For library targets, `validate_library_public_api_visibility` flags `public` or `const` top-level fields and `public`/`protected` class fields that expose types from `private` dependencies (`E0328` `PrivateDependencyTypeLeak`).

Initializer expressions and mutability obey strict static validation in [Pass 3 Type Checking](../../../compilation/pipeline/binder/type_checking.md). Any field marked [`const`](../../modifiers/const.md) must have an initializer (`= expr`) whose right-hand side passes `is_constant_expression` (`E0287` `InvalidExpressionInConstantContext` if the initializer is missing or non-constant), and any attempt to reassign a `const` field emits `E0210` (`CannotAssignToConst`). Non-constant field initializers are evaluated with `field_type` as the expected target type—allowing compatible numeric literal coercions—and any type incompatibility emits `E0240` (`FieldInitializerTypeMismatch`). For `static` fields, `BinderPhase` builds a cross-field reference graph and emits `E0319` (`CyclicStaticFieldDependency`) if static field initializers depend on each other in a cycle.

> [!WARNING]
> Solix enforces distinct member-access operators for `static` versus instance fields: reading or writing a `static` field through `.` (`instance.static_field`) emits `E0226` (`StaticAccessViaDot`), while accessing a non-`static`, non-`const` instance field through `::` (`ClassName::instance_field`) emits `E0227` (`InstanceAccessViaScopeResolution`). Accessing `private` or `protected` fields outside permitted scopes emits `E0208` (`PrivateAccessViolation`) or `E0209` (`ProtectedAccessViolation`).

## Ownership, Lowering, and Runtime Behavior

Instance fields and `static` fields lower to completely separate storage partitions on the [VirtualHeap](../../../runtime/memory/virtual_heap.md). For instance fields, Pass 2 appends each field sequentially after the 8-byte object header (and after any inherited superclass fields), stepping `current_field_offset` by `field_size.max(4)` bytes (`1`-byte, `2`-byte, and `4`-byte primitives as well as `4`-byte enums advance by `4` bytes; `8`-byte integers, `float64`, and reference types advance by `8` bytes). Pass 2 records each offset's type tag in `ClassLayout::field_types`, appends GC-managed reference fields (excluding `std.string`, which uses an internal `BlockTag::String` byte-buffer allocator) to `reference_field_offsets`, and appends `weak` fields to `weak_field_offsets`.

At runtime, instance field reads and writes compile to `OpCode::GetField` and `OpCode::SetField` instructions carrying `(field_tag << 1) | weak_flag` in their instruction flags (eligible for VM quickening to `GetFieldI32`, `GetFieldF64`, `SetFieldI32`, and `SetFieldF64`). During object instantiation, the synthesized or explicit constructor `@ctor` chains `: super(...)` first and then evaluates all instance field initializers in declaration order using `OpCode::SetField` on `this` before executing the constructor body. Writing a strong reference field updates ARC counts cleanly, whereas reading a `weak` field checks the target `BlockHeader` generation counter and yields `null` if the referent has already been reclaimed by [ARC](../../../runtime/memory/arc.md) or the [Cycle Collector](../../../runtime/memory/cycle_collector.md).

Static class fields and top-level global fields are assigned sequential 0-based indices in [Static Layout](../../../compilation/pipeline/emitter/static_layout.md) (`StaticLayout::assign_static`), sorted topologically via `topologically_sort_static_variables`, and initialized inside the synthesized `@init` function (Function ID `0`) using `OpCode::SetStatic` before `main()` begins executing ([Static Initialization](../../../runtime/loader/static_initialization.md)). Subsequent reads and writes within the same module lower to `OpCode::GetStatic` and `OpCode::SetStatic`, whereas references to `extern` static fields across package boundaries emit `OpCode::GetStaticGlobal` and `OpCode::SetStaticGlobal` with symbols mangled by [External Mangler](../../../compilation/pipeline/emitter/external_mangler.md).

## Verified Examples and Anti-Patterns

The valid example below demonstrates `static`, `const`, `private`, `public`, and `weak` class fields alongside a top-level `static const` module field, showing both `::` static resolution and `.` instance access.

```solix
package app.field_demo;

import solix.io.Console;

static const int32 DEFAULT_CAPACITY = 16;

public class Node {
    public static int32 created_count = 0;
    public const int32 version_tag = 1;
    private string node_label;
    public weak Node parent_link;

    public Node(string initial_label) {
        this.node_label = initial_label;
        this.parent_link = null;
        Node::created_count = Node::created_count + 1;
    }

    public string label() {
        return this.node_label;
    }
}

public class Main {
    public static int32 main() {
        Node root_node = new Node("root");
        Node child_node = new Node("child");
        child_node.parent_link = root_node;
        Console::println(child_node.label() + " count=" + Node::created_count + " cap=" + DEFAULT_CAPACITY);
        return 0;
    }
}
```

The anti-pattern below illustrates invalid field declarations and usages: applying access modifiers to standalone top-level fields (`E0175`), initializing `extern` fields (`E0154`), applying `weak` to a primitive field (`E0229`), creating cyclic static field initializers (`E0319`), violating `const` immutability (`E0210`), and mixing up `.` and `::` access (`E0226`, `E0227`).

```solix
// Anti-Pattern: invalid field modifiers, cyclic static init, and access errors
package app.field_invalid;

// public int32 bad_global = 10;                    // E0175: StandaloneFieldWithAccessModifier
// extern int32 bad_extern = 5;                     // E0154: ExternWithInitializer

public class BrokenFields {
    // public weak int32 bad_weak = 0;              // E0229: InvalidWeakModifier
    // public static int32 cycle_a = BrokenFields::cycle_b + 1; // E0319: CyclicStaticFieldDependency
    // public static int32 cycle_b = BrokenFields::cycle_a + 1; // E0319: CyclicStaticFieldDependency
    public const int32 fixed_limit = 10;
    public static int32 total_items = 0;
    public int32 instance_value = 42;
}

public class Main {
    public static int32 main() {
        BrokenFields holder = new BrokenFields();
        // holder.fixed_limit = 20;                 // E0210: CannotAssignToConst
        // int32 wrong_dot = holder.total_items;    // E0226: StaticAccessViaDot
        // int32 wrong_scope = BrokenFields::instance_value; // E0227: InstanceAccessViaScopeResolution
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Categorizes `field` as both a class member and a top-level global storage declaration.
- [Static Type System](../../types.md) — Defines valid field type annotations and assignability rules.
- [Modifiers Index](../../modifiers/README.md) — Details visibility, `static`, `const`, `weak`, and `extern` field qualifiers.
- [Weak Modifier](../../modifiers/weak.md) — Specifies non-owning reference fields and generation-checked `null` behavior on deallocation.
- [Class Declaration](class.md) — Specifies the enclosing object layout into which instance fields are packed.
- [Constructor Declaration](constructor.md) — Explains how instance field initializers execute inside `@ctor` after `: super(...)`.
- [Scope Resolution](../../expressions/scope_resolution.md) — Details `::` access for `static` class fields and module-qualified globals.
- [Member Access](../../expressions/member_access.md) — Details `.` access for instance fields (`GetField` / `SetField`).
- [Static Layout Emitter](../../../compilation/pipeline/emitter/static_layout.md) — Specifies static partition slot assignment and topological `@init` synthesis.
- [Static Initialization](../../../runtime/loader/static_initialization.md) — Details runtime execution of `@init` before the program entry point.

### Used By / Referenced From
- [Declarations Index](README.md) — Indexes `field` as a primary state-storage declaration form.
- [Statements Index](../README.md) — Organizes `field` within the declaration statement hierarchy.
- [Class Declaration](class.md) — Incorporates class fields into `ClassLayout` byte offsets and reference tracing tables.
- [Modifiers Index](../../modifiers/README.md) — References `field` as a target for visibility, storage, immutability, ARC, and linkage modifiers.
