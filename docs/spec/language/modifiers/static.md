# Modifier: `static`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/binder/binder.rs`](../../../../crates/solix-compilation/src/phases/binder/binder.rs), [`crates/solix-compilation/src/phases/emitter/static_layout.rs`](../../../../crates/solix-compilation/src/phases/emitter/static_layout.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `static` modifier detaches a class member from per-instance heap objects and binds it to the enclosing class namespace for the lifetime of the loaded program. A `static` field has a single shared storage slot across all executions within a `VirtualMachine` instance rather than one copy per `new ClassName(...)` allocation, and a `static` method executes without an implicit `this` instance parameter, serving as a factory method, namespace utility, or program entry point (`public static int32 main()`).

Solix enforces a strict syntactic and semantic boundary between static namespace access and instance member access. The lexer scans `static` as `TokenKind::KeywordStatic`, the [parser](../../compilation/pipeline/parser.md) allows `static` on fields and class methods while rejecting it on free functions (`E0174`), classes (`E0196`), interfaces (`E0197`), enums (`E0198`), operators (`E0200`), destructors (`E0130`), and local variables (`E0117`). In Pass 2 of the [semantic binder](../../compilation/pipeline/binder/type_hierarchy.md), `static` is rejected on constructors (`E0275`), interface methods (`E0275`), and combined with dynamic dispatch modifiers (`E0274`), while Pass 3 enforces scope-resolution (`::`) access for `static` members (`E0226`, `E0262`) and forbids `this` inside `static` method bodies (`E0260`).

> [!IMPORTANT]
> Solix separates static namespace access (`::`) from instance access (`.`) at compile time. Accessing a `static` field via `.` emits `E0226` (`StaticAccessViaDot`), calling a `static` method on an instance variable triggers `E0262` (`StaticMethodAccessViaInstance`), and referencing `this` inside a `static` method emits `E0260` (`ThisUsedOutsideInstanceMethod`).

At code generation and runtime, `static` lowers to two distinct mechanisms depending on whether it qualifies a field or a method. As documented in the [Static Layout Emitter](../../compilation/pipeline/emitter/static_layout.md), `static` fields are assigned 0-based indices in `StaticLayout`, dependency-checked for initializer cycles (`E0319`), and initialized in topological order inside the synthesized `@init` function via `SetStatic` before `main()` runs. Conversely, `static` methods are excluded from `ClassLayout::vtable_methods`, compile without a hidden `this` register in `RegisterAllocator`, and execute via direct `Call` or `CallGlobal` instructions.

## Syntax and Lexical Grammar

The lexer produces `TokenKind::KeywordStatic`, which `Parser::parse_modifiers` converts into `Modifier::Static`. Within a class body, `static` may combine with visibility qualifiers (`public`, `protected`, `private`, `internal`) and with [`const`](const.md) (on fields) or [`inline`](inline.md) / [`native`](native.md) / [`extern`](extern.md) / [`final`](final.md) (on methods).

```ebnf
static_field_decl  ::= [ visibility_modifier ] "static" [ "const" | "extern" ] type_annotation ident [ "=" expression ] ";" ;
static_method_decl ::= [ visibility_modifier ] "static" [ "final" | "inline" | "native" | "extern" ] type_annotation ident [ generic_params ] "(" [ param_list ] ")" ( block | ";" ) ;
```

`Parser::validate_modifiers` strictly restricts where `static` may appear. Repeating `static` on a single declaration triggers `E0172` (`DuplicateModifierOnDeclaration`). Placing `static` on a package-level free function emits `E0174` (`StaticOnFreeFunction`) because top-level package functions are already static module symbols in Pass 1 (`is_static: true`). Placing `static` on a `class`, `interface`, `enum`, `operator`, or destructor (`~ClassName()`) emits `E0196`, `E0197`, `E0198`, `E0200`, or `E0130` respectively; placing it on `package`, `import`, or `alias` emits `E0185`; and placing it inside a local block triggers `E0117` (`ModifierOnLocalVariable`). On top-level file-scope fields outside any class, Pass 1 automatically registers `is_static: true` whether or not `static` is written.

## Contextual Rules, Modifiers, and Type Semantics

During [Pass 2 type hierarchy construction](../../compilation/pipeline/binder/type_hierarchy.md), `static` triggers several critical validation checks across class, constructor, and interface declarations. Constructors exist solely to initialize newly allocated instances and interface methods define instance dispatch contracts, so Pass 2 rejects `Modifier::Static` on both constructors and interface methods with `E0275` (`ModifierNotApplicableToDeclaration`, alongside `E0280` `StaticOnConstructorOrDestructor` for constructor/destructor checks). On class methods, `static` cannot coexist with `virtual`, `override`, or `abstract` (`E0274` `ConflictingModifierCombination`), because static methods bind directly to the declaring class without VTable indirection or polymorphic overriding. Furthermore, `static` fields cannot carry the [`weak`](weak.md) qualifier in semantic design—`weak` applies to instance reference fields tracked in `ClassLayout::weak_field_offsets` rather than `StaticLayout` slots.

In [Pass 3 type checking](../../compilation/pipeline/binder/type_checking.md), `static` governs both member-resolution syntax and receiver availability. Whenever `TypeCheckingVisitor` evaluates a class `MemberAccess` expression, it inspects `child_entry.is_static` and the `is_scope_resolution` flag (`::` vs `.`). Reading or writing a `static` field through an instance dot expression (`instance.static_field`) emits `E0226` (`StaticAccessViaDot`), while accessing a non-`static`, non-`const` field via scope resolution (`ClassName::instance_field`) emits `E0227` (`InstanceAccessViaScopeResolution`). Similarly, invoking an instance method via `ClassName::instance_method(...)` emits `E0263` (`InstanceMethodAccessViaStatic`), while invoking a `static` method through an instance receiver triggers `E0262` (`StaticMethodAccessViaInstance`).

Inside a `static` method body, `TypeCheckingVisitor::visit_method_declaration` sets `self.is_static_method = true` for the duration of the body and restores the prior flag on exit. Any occurrence of `this` inside a `static` method (or free function) triggers `E0260` (`ThisUsedOutsideInstanceMethod`), and capturing `this` in a lambda capture list `[this]` inside a `static` method emits `E0201` (`UndefinedSymbol`). Similarly, `super` cannot be used to reference instance superclass state outside instance methods (`E0261` when no superclass exists, and `is_static_method` suppresses `this`-backed `super` access).

Program entry point discovery in `binder.rs` depends directly on `static`: `bind_context` collects top-level free functions and `static` class methods named `main` (typically `public static int32 main()` or `public static void main(string[] args)`). Multiple `main` functions emit `E0244` (`MultipleMainMethodsFound`), and invalid return types (anything other than `void` or `int32`) or invalid parameter lists (anything other than `()` or `(string[])`) emit `E0243` (`MainMethodSignatureInvalid`). Finally, `validate_static_field_dependencies` inspects the initializer expressions of all `static` class fields, builds a directed reference graph, and emits `E0319` (`CyclicStaticFieldDependency`) if two or more `static` field initializers reference each other cyclically.

## Ownership, Lowering, and Runtime Behavior

In the [emitter pipeline](../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs) and [`static_layout.rs`](../../compilation/pipeline/emitter/static_layout.md), `static` fields and `static` methods lower into distinct runtime representations. For fields, `StaticLayout::assign_static` allocates a sequential 0-based `u32` slot index for every `static` class field (keyed by `<package>::<Class>::<field>`) and top-level variable. `topologically_sort_static_variables` orders all `static` field initializers so dependencies precede dependents, and `synthesize_module_init_with_options` emits bytecode for `@init` (`<pkg>::@init` when packaged) executing each initializer expression and storing its result via `OpCode::SetStatic`. If a `static` field holds a reference type, `@init` manages reference ownership when storing into the static partition, and the [VirtualHeap](../../runtime/memory/virtual_heap.md) retains static-partition values for the lifetime of the `VirtualMachine` until shutdown cleanup.

Within the declaring `.slxb` module, expressions reading or writing a `static` field emit `OpCode::GetStatic` and `OpCode::SetStatic` referencing the module-local slot index. When referencing an exported `static` field from an `extern` dependency module, `Emitter` emits `OpCode::GetStaticGlobal` and `OpCode::SetStaticGlobal` keyed by mangled symbol entries in the constant pool (`<pkg>#<sha256_16>::<Symbol>`), and `ExportManifest` records the field under `exported_statics` with `DeclarationModifier::Static`.

For methods, Pass 2 guards VTable insertion with `if !is_static`, so `static` methods do not allocate VTable slots in `ClassLayout::vtable_methods`. In `pipeline.rs`, `emit_method_bytecode` sets `param_offset = 0` (`is_instance == false`), omitting the implicit `this` register at slot `r0`. Callers compile `ClassName::method(...)` to direct `OpCode::Call` (intra-module) or `OpCode::CallGlobal` (cross-module) instructions. Finally, when loading a compiled program, `VirtualMachine::new_initialized` executes [topological `@init` initialization](../../runtime/loader/static_initialization.md) strictly post-order across `secondary_programs` before `primary` and sets `statics_initialized = true` prior to resolving and invoking `main`.

## Verified Examples and Anti-Patterns

The following `GL-0011`-compliant example demonstrates `static` class fields initialized with topological ordering, a `private static` state counter, a `public static` factory/helper method invoked with `::`, and the `public static int32 main()` entrypoint.

```solix
package demo.static_members;

public class SequenceCounter {
    private static int32 current_ticket = 100;
    public static int32 step_increment = 5;
    public static int32 next_preview = SequenceCounter::current_ticket + SequenceCounter::step_increment;

    public static int32 issue_ticket() {
        SequenceCounter::current_ticket = SequenceCounter::current_ticket + SequenceCounter::step_increment;
        return SequenceCounter::current_ticket;
    }
}

public class Main {
    public static int32 main() {
        int32 first_ticket = SequenceCounter::issue_ticket();
        int32 second_ticket = SequenceCounter::issue_ticket();
        return first_ticket + second_ticket;
    }
}
```

Attempting to place `static` on free functions or constructors, combine `static` with `virtual`, reference `this` inside a `static` method, or access a `static` field via `.` triggers distinct compile-time errors:

```solix
package demo.invalid_static;

// Anti-Pattern: 'static' on a free function triggers E0174 (StaticOnFreeFunction)
public static void free_helper() {
}

public class BrokenCounter {
    public static int32 global_total = 0;
    private int32 instance_value = 1;

    // Anti-Pattern: 'static' on a constructor triggers E0275 (ModifierNotApplicableToDeclaration)
    public static BrokenCounter() {
    }

    // Anti-Pattern: combining 'static' and 'virtual' triggers E0274 (ConflictingModifierCombination)
    public static virtual void bad_dispatch() {
    }

    public static int32 read_instance_badly() {
        // Anti-Pattern: 'this' inside a static method triggers E0260 (ThisUsedOutsideInstanceMethod)
        return this.instance_value;
    }
}

public class Main {
    public static int32 main() {
        BrokenCounter counter_obj = new BrokenCounter();
        // Anti-Pattern: accessing a static field via '.' triggers E0226 (StaticAccessViaDot)
        return counter_obj.global_total;
    }
}
```

Each invalid construct above fails deterministically before bytecode emission: `E0174` in the parser, `E0275` and `E0274` in Pass 2, and `E0260` and `E0226` in Pass 3.

---

## References

### Uses / Redirects To
- [Modifiers Index](README.md) — Parent modifiers overview comparing storage and dispatch modifiers.
- [Modifier `const`](const.md) — Frequently combined with `static` (`public static const`) for immutable class constants.
- [Modifier `virtual`](virtual.md) — Mutually exclusive with `static` (`E0274`) because `static` methods do not use VTables.
- [Scope Resolution Expression](../expressions/scope_resolution.md) — Documents `::` syntax required to access `static` fields and methods.
- [This Expression](../expressions/this.md) — Explains why `this` is restricted to non-`static` instance methods (`E0260`).
- [Static Layout Emitter](../../compilation/pipeline/emitter/static_layout.md) — Details `StaticLayout` slot assignment and topological `@init` code generation.
- [Static Initialization Loader](../../runtime/loader/static_initialization.md) — Explains post-order `@init` execution inside `VirtualMachine::new_initialized`.
- [Entry Resolution](../../runtime/loader/entry_resolution.md) — Documents `static main()` entrypoint discovery and signature checks (`E0243`, `E0244`).
- [Binder Diagnostics](../../compilation/diagnostics/binder_errors.md) — Catalogs `E0226`, `E0227`, `E0260`, `E0262`, `E0263`, `E0274`, `E0275`, and `E0319`.

### Used By / Referenced From
- [Modifiers Index](README.md) — Lists `static` in the normative modifier matrix and navigation index.
- [Field Declaration](../statements/declarations/field.md) — Explains how `static` relocates field storage from heap instances to the VM static partition.
- [Method & Function Declaration](../statements/declarations/method.md) — Explains `static` class methods and program entry points.
- [Virtual Machine ISA](../../runtime/execution/isa.md) — Executes `GetStatic`, `SetStatic`, `GetStaticGlobal`, and `SetStaticGlobal` instructions lowered from `static` fields.
