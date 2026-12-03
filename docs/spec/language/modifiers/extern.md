# Modifier: `extern`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), [`crates/solix-compilation/src/phases/emitter/pipeline.rs`](../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs), [`crates/solix-compilation/src/phases/emitter/reachability.rs`](../../../../crates/solix-compilation/src/phases/emitter/reachability.rs), [`crates/solix-runtime/src/vm/fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `extern` modifier declares external module imports and externally defined symbols whose bytecode implementations reside outside the current compilation unit. It serves two complementary roles in Solix: at module header scope via [`extern import`](../statements/declarations/extern_import.md) to bind an external package or pre-compiled dependency without bundling its source AST as local definitions, and on declarations (`class`, `interface`, fields, free functions, methods, and constructors) to supply type-checked signatures for symbols supplied by linked `.slxb` or `.slxp` dependencies.

Solix uses `extern` to preserve strict single-unit compilation boundaries while supporting both static whole-program linking (`--link static`) and dynamic cross-module linking (`--link dynamic`). Marking imported declarations `extern` prevents the emitter from generating duplicate `CompiledClass` entries, duplicate `CompiledFunction` bodies, or duplicate static storage allocations in the local binary, while giving the binder complete type, visibility, layout, and vtable signatures for static type checking.

Across the compiler and runtime, `extern` behaves consistently from parsing through linking. The parser tracks an `inside_extern_class` state so every member inside an `extern class` inherits external constraints automatically; [Binder Type Hierarchy](../../compilation/pipeline/binder/type_hierarchy.md) marks `ClassLayout::is_extern = true`; [Bytecode Emitter](../../compilation/pipeline/emitter/bytecode_emitter.md) skips emitting local bodies for `extern` declarations and lowers external calls and allocations to `OpCode::CallExtern` and `OpCode::AllocObjectExtern`; and [Static Linker](../../compilation/pipeline/emitter/static_linker.md) either relocates reachable targets into `CallDirect`/`AllocObject` or leaves dynamic resolution to [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs) at runtime.

> [!NOTE]
> `extern` describes external **Solix bytecode** linkage between compiled packages and pre-bound declarations. To bind host Rust or C shared-library FFI symbols, use [`native`](native.md) instead.

---

## Syntax and Lexical Grammar

```ebnf
extern_import_stmt ::= "extern" "import" qualified_path [ ".*" ] [ "as" identifier ] ";" ;

extern_class_decl  ::= [ visibility ] "extern" [ "abstract" | "final" ] "class"
                       qualified_name [ generic_params ]
                       [ "extends" type_annotation ]
                       [ "implements" type_annotation { "," type_annotation } ]
                       "{" { extern_class_member } "}" ;

extern_iface_decl  ::= [ visibility ] "extern" "interface" qualified_name
                       [ generic_params ] [ "extends" type_annotation { "," type_annotation } ]
                       "{" { interface_method_sig } "}" ;

extern_field_decl  ::= { field_visibility | "static" | "const" | "weak" } "extern"
                       type_annotation identifier ";" ;

extern_method_decl ::= { method_visibility | "static" | "virtual" | "override" | "final" }
                       "extern" return_type qualified_name [ generic_params ]
                       "(" [ parameter_list ] ")" ( ";" | generic_or_variadic_block ) ;

extern_ctor_decl   ::= [ member_visibility ] "extern" identifier
                       "(" [ parameter_list ] ")" ( ";" | generic_or_inline_block ) ;
```

In [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), `TokenKind::KeywordExtern` maps to `Modifier::Extern`. At file top level, `parse_top_level_element` makes `extern import ...;` the sole module-level statement permitted to carry a modifier (`modifiers.len() == 1 && modifiers[0] == Modifier::Extern`); attaching `extern` to `package` or `alias`, or pairing another modifier with `extern import`, triggers `E0185` (`ModifierOnModuleStatement`). On declarations, `validate_modifiers` permits `extern` on `"class"`, `"interface"`, `"field"`, `"free_function"`, `"method"`, and `"constructor"`.

Placing `extern` on an `enum` emits `E0198` (`InvalidEnumModifier`), on an operator overload emits `E0200` (`InvalidOperatorModifier`), and on a destructor (`~ClassName()`) emits `E0130` (`InvalidDestructorModifier`). Placing `extern` inside a function or method body emits `E0155` (`ExternInsideFunction`), repeating `extern` on one declaration emits `E0172` (`DuplicateModifierOnDeclaration`), and pairing multiple visibility modifiers emits `E0173` (`ConflictingVisibilityModifiers`).

The parser enforces strict body and initializer rules whenever `Modifier::Extern` is present on a declaration or inherited from `self.inside_extern_class`. Any `extern` field (whether top-level or a class member) carrying an `= initializer` triggers `E0154` (`ExternWithInitializer`), and combining `extern` with `native`, `inline`, or `abstract` on free functions, fields, methods, or members of an `extern class` triggers `E0156` (`InvalidExternModifier`). Supplying a `{ ... }` body on an `extern` method or constructor triggers `E0137` (`ExternWithBody`) **unless** the declaration carries generic type parameters (`!generic_params.is_empty()`), a variadic parameter, or resides inside a generic `extern class` (where AST bodies are preserved for downstream monomorphization), or carries `inline` on a constructor.

> [!WARNING]
> Inside an `extern class { ... }` block, `parser.rs` sets `inside_extern_class = true` for all enclosed fields, methods, and constructors, so every member inside an `extern class` obeys `E0154`, `E0156`, and `E0137` even if `extern` is not repeated on each member.

---

## Contextual Rules, Modifiers, and Type Semantics

Semantic binding in [`pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs) reinforces parser rules and integrates `extern` types into the project's symbol table and `ClassLayout` map. If `extern` reaches pass 2 on an `enum` or `operator` declaration, the binder emits `E0275` (`ModifierNotApplicableToDeclaration`). On class methods, pairing `extern` with `native` or `abstract` emits `E0274` (`ConflictingModifierCombination`), while `extern` composes normally with visibility modifiers (`public`, `protected`, `private`, `internal`) and dispatch modifiers (`static`, `virtual`, `override`, `final`).

For an `extern class`, `pass2_type_hierarchy.rs` constructs a full `ClassLayout` with `class_layout.is_extern = true` so local subclasses can `extends` an `extern` superclass, local classes can `implements` an `extern` interface, and field offsets, `weak_field_offsets`, `reference_field_offsets`, and `vtable_methods` align with the external module's binary layout. In [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), bodyless `extern` methods bypass the `MissingReturn` (`E0212`) check, and [`ast_inliner.rs`](../../../../crates/solix-compilation/src/phases/optimizer/ast_inliner.rs) excludes external sources (`context.is_external_source`) and `extern` methods from AST inlining.

When `extern import` resolves a dependency package, [Dependency Resolution](../../compilation/pipeline/dependency_resolution.md) verifies package existence (`E0290` `ExternalPackageNotFound`), version compatibility (`E0289`), and SHA-256 checksums (`E0291`), while [Binder Visibility Audit](../../compilation/pipeline/binder/visibility_audit.md) enforces `private` versus `public` dependency visibility boundaries (`E0326`–`E0328`) and requires exported AST availability when referencing generic dependency types (`E0325` `DependencyMissingExportedAst`).

---

## Ownership, Lowering, and Runtime Behavior

During emission in [`pipeline.rs`](../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs), `extern` declarations are omitted from local code generation (`!cls.modifiers.contains(&Modifier::Extern)` and similarly for interfaces, enums, methods, and fields) while retaining `DeclarationModifier::Extern` in API metadata. Calls to `extern` free functions, static methods, or non-virtual constructors emit `OpCode::CallExtern` referencing the mangled symbol string in the constant pool (`ExternalMangler`), and `new ExternClass(...)` emits `OpCode::AllocObjectExtern`.

How `CallExtern` and `AllocObjectExtern` execute depends on the build's linking mode configured in [`reachability.rs`](../../../../crates/solix-compilation/src/phases/emitter/reachability.rs):
Under **static linking** (`--link static`), `StaticLinker` (`apply_reachability_and_static_linking`) traces reachable symbols from the binary entrypoint into loaded `dependency_programs`, relocates reachable dependency functions, classes, constant-pool entries, and static slots into the output `.slxb` container, rewrites `OpCode::CallExtern` into `OpCode::CallDirect` and `OpCode::AllocObjectExtern` into `OpCode::AllocObject`, compacts interface IDs, and prunes dead code.
Under **dynamic linking** (`--link dynamic`), `CallExtern` and `AllocObjectExtern` remain in the `.slxb` bytecode and execute at runtime via `execute_call_extern` and `execute_alloc_object_extern` in [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs). On first invocation, `execute_call_extern` checks `NativeRegistry::resolve_symbol(&sym_str, false)` and then `context.resolve_function_symbol(&sym_str)`; for resolved bytecode functions, it quickens the call site in-place to `OpCode::CallDirect` via [Bytecode Quickening](../../runtime/execution/quickening.md). If the external symbol is missing at runtime, the VM traps with `R0007` (`RuntimeError::FunctionNotFound`) documented in [Runtime Traps](../../runtime/errors/runtime_traps.md).

Objects instantiated from `extern` classes carry normal heap headers (`BlockTag::Object` or `BlockTag::ObjectPod`), obey [Deterministic ARC](../../runtime/memory/arc.md) across `CallExtern` and `CallDirect` calls, and execute their external destructors when their strong reference count reaches zero.

---

## Verified Examples and Anti-Patterns

The valid example below uses `extern import` alongside an `extern class` header declaration (`ExternalMetrics`) with an `extern` static method and `extern` field, invoked from `Main::main`.

```solix
package spec.modifiers.extern_demo;

extern import solix.io.Console;

public extern class ExternalMetrics {
    public static extern int64 total_events;

    public ExternalMetrics();
    public static extern void record_event(string event_name);
    public int64 read_counter();
}

public class Main {
    public static int32 main() {
        ExternalMetrics::record_event("startup");
        Console::println("Recorded external event");
        return 0;
    }
}
```

Here `extern import solix.io.Console;` imports the external package declaration, and `ExternalMetrics` declares external layout and method signatures without emitting duplicate definitions in the local `.slxb` container.

The anti-pattern below shows four compile-time errors triggered by `extern`: giving an `extern` field an initializer (`E0154`), giving a non-generic `extern` method a body (`E0137`), combining `extern` with `native` (`E0156`), and using `extern` inside a function body (`E0155`).

```solix
// Anti-Pattern: invalid extern initializers, bodies, combinations, and local scope
package spec.modifiers.extern_anti_pattern;

public extern class BrokenExternal {
    public int32 bad_field = 10;                // E0154: ExternWithInitializer (inside extern class)
    public void bad_body() { }                  // E0137: ExternWithBody (inside extern class)
    public native void conflict_native();       // E0156: InvalidExternModifier ('native' inside extern class)
}

public class Main {
    public static int32 main() {
        extern int32 local_external;            // E0155: ExternInsideFunction
        return 0;
    }
}
```

Each invalid `extern` construct is caught immediately during parsing before binder passes execute.

---

## References

### Uses / Redirects To
- [Modifiers Index](README.md) — Parent overview of all 14 declaration and member modifiers in Solix.
- [Extern Import Declaration](../statements/declarations/extern_import.md) — Grammar and resolution rules for `extern import` statements.
- [Native Modifier](native.md) — Distinct modifier for binding host Rust/C FFI functions rather than external Solix bytecode.
- [Parser Errors](../../compilation/diagnostics/parser_errors.md) — Diagnostic reference for `E0130`, `E0137`, `E0154`–`E0156`, `E0172`, `E0173`, `E0185`, `E0198`, and `E0200`.
- [Binder Errors](../../compilation/diagnostics/binder_errors.md) — Diagnostic reference for `E0274`, `E0275`, `E0289`–`E0291`, and `E0325`–`E0328`.
- [Static Linker](../../compilation/pipeline/emitter/static_linker.md) — Whole-program reachability relocation rewriting `CallExtern` and `AllocObjectExtern` under `--link static`.
- [External Mangler](../../compilation/pipeline/emitter/external_mangler.md) — Symbol mangling format for `CallExtern` constant-pool targets.
- [Runtime Traps](../../runtime/errors/runtime_traps.md) — Documents trap `R0007` (`FunctionNotFound`) when dynamic external symbol lookup fails.

### Used By / Referenced From
- [Modifiers Index](README.md) — Indexes `extern` under External Linkage across imports, types, fields, methods, and constructors.
- [Extern Import Declaration](../statements/declarations/extern_import.md) — Delegates `extern` modifier constraints to this specification.
- [Class Declaration](../statements/declarations/class.md) — Documents `extern class` external type declarations.
- [Method Declaration](../statements/declarations/method.md) — Documents `extern` method signature declarations.
