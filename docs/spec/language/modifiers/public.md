# Modifier: `public`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass1_symbol_discovery.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass1_symbol_discovery.rs), [`crates/solix-compilation/src/phases/binder/binder.rs`](../../../../crates/solix-compilation/src/phases/binder/binder.rs), [`crates/solix-compilation/src/phases/export_api.rs`](../../../../crates/solix-compilation/src/phases/export_api.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `public` modifier designates unrestricted access visibility for Solix declarations, allowing types, free functions, constructors, fields, methods, and overloaded operators to be referenced from any scope inside the declaring package as well as across external package boundaries. It serves as the sole opt-in boundary marker for a library's external surface: while declarations inside a compilation unit share visibility within the compiled package, external consumers importing a compiled `.slxb` module or `.slxp` package can only resolve and bind against declarations explicitly marked `public` (together with `protected` members inherited from `public` classes).

Mechanically, `public` flows through every phase of the Solix compiler before leaving no runtime access-check overhead in the virtual machine. The lexer tokenizes `public` as `TokenKind::KeywordPublic`, the parser records `Modifier::Public` while enforcing mutual exclusion with [`private`](private.md), [`protected`](protected.md), and [`internal`](internal.md) (`E0173`), and Pass 1 of the [semantic binder](../../compilation/pipeline/binder/symbol_discovery.md) inserts `public` symbols into `SymbolTable::source_exports`. When building a library target, the binder additionally executes a transitive dependency-leak audit (`validate_library_public_api_visibility`) to ensure `public` declarations never expose types imported from `private` dependencies (`E0328`).

> [!IMPORTANT]
> Marking a declaration `public` inside a library target (`TargetKind::Library`) commits its signature to the exported `.slxb` API contract. Every parameter type, return type, field type, generic bound, superclass, and implemented interface referenced by a `public` declaration must belong either to the declaring package or to a dependency marked `visibility: public` in `manifest.yaml`; otherwise compilation fails with `E0328` (`PrivateDependencyTypeLeak`).

During bytecode emission and API export, `public` directly controls binary metadata generation. The [API exporter](../../compilation/pipeline/emitter/api_export.md) emits `extern public` stubs into the module's Section-7 exported API text, the emitter sets `CompiledFunction::is_public = true` and records `DeclarationModifier::Public` inside the `ExportManifest` of the `.slxb` binary, and runtime [entry resolution](../../runtime/loader/entry_resolution.md) relies on `public static` `Main::main` signatures for executable startup. At runtime, member access checks are already statically proven during compilation, so `public` executes at zero runtime cost.

## Syntax and Lexical Grammar

In the [lexical grammar](../lexical.md), `public` is a reserved keyword tokenized unconditionally as `TokenKind::KeywordPublic` and mapped by `Parser::parse_modifiers` to `Modifier::Public`. Because `parse_modifiers` consumes all contiguous modifier keywords prior to inspecting the declaration keyword or type annotation, `public` may appear in any position within a declaration's modifier prefix—for example `public static` or `static public`—though idiomatic Solix places visibility modifiers first.

```ebnf
visibility_modifier ::= "public" | "protected" | "private" | "internal" ;
modifier_prefix     ::= { visibility_modifier | storage_modifier | dispatch_modifier | linkage_modifier } ;

public_top_level    ::= modifier_prefix ( class_decl | interface_decl | enum_decl | free_function_decl ) ;
public_class_member ::= modifier_prefix ( field_decl | method_decl | ctor_decl | op_decl | nested_type_decl ) ;
```

The [parser](../../compilation/pipeline/parser.md) enforces strict syntactic placement through `validate_modifiers` and target-specific checks in `parse_top_level_element` and `parse_class_member`. Repeating `public` on a single declaration emits `E0172` (`DuplicateModifierOnDeclaration`), and combining `public` with `private`, `protected`, or `internal` emits `E0173` (`ConflictingVisibilityModifiers`) while recording all parsed tokens and continuing recovery. Placing `public` before `package`, `import`, or `alias` statements emits `E0185` (`ModifierOnModuleStatement`). Placing `public` on a class destructor (`~ClassName()`) triggers `E0130` (`InvalidDestructorModifier`), and placing `public` on a local variable inside a function or block triggers `E0117` (`ModifierOnLocalVariable`).

Standalone top-level fields outside any `class` body are a special parse-time case in `parse_top_level_element`: if `public` (or any other access visibility modifier) precedes a top-level field declaration or standalone statement, the parser records `E0175` (`StandaloneFieldWithAccessModifier`). Top-level package state that needs `public` cross-package visibility should therefore be declared as a `public static` field inside a `public class` (or a `public static const` constant), rather than as a bare file-level field with an access qualifier.

## Contextual Rules, Modifiers, and Type Semantics

Within valid declaration contexts, `public` exhibits subtle differences depending on whether it qualifies a top-level type, a free function, an interface member, or a class member. On top-level [`class`](../statements/declarations/class.md) and [`interface`](../statements/declarations/interface.md) declarations, `public` composes freely with `abstract`, `final` (classes only), and `extern`. On [`enum`](../statements/declarations/enum.md) declarations, `public` is permitted alongside `internal` as the only alternative visibility, and Pass 1 propagates the enum's modifier vector onto each generated enum variant symbol so variants inherit the visibility of their parent enum. On free functions, `public` composes with `inline`, `native`, and `extern`, but cannot combine with `static` (`E0174`) or dispatch modifiers (`E0199`).

Inside a `class` body, `public` is permitted on instance fields, `static` fields, `const` fields, `weak` fields, concrete methods, `static` methods, `virtual` methods, `override` methods, `abstract` methods, `final` methods, `inline` methods, `native` methods, constructors, and operator overloads (`operator +`, `operator []`, etc.). On `operator` declarations in particular, `public` and `inline` are the only modifiers permitted by `parse_operator_declaration`; any other modifier triggers `E0200` (`InvalidOperatorModifier`). Inside an `interface` body, methods are implicitly part of the interface's public contract and are valid without explicit modifiers or with `public`; combining `public` on an interface method with `private`, `protected`, `static`, `native`, `inline`, `virtual`, `override`, `const`, or `weak` is rejected in Pass 2 with `E0275` (`ModifierNotApplicableToDeclaration`).

> [!NOTE]
> Unqualified declarations (declarations with no explicit visibility modifier) remain accessible to translation units within the same compiled package during `resolve_symbol` and Pass 3 member access, because Pass 3 only blocks `child_entry.is_private()` (`E0208`) and `child_entry.is_protected()` (`E0209`). However, unqualified top-level types and free functions are omitted from release library API exports (`export_api.rs`), making explicit `public` mandatory for cross-package library APIs.

In inheritance hierarchies, Pass 2 (`pass2_type_hierarchy.rs`) validates method overrides and signature consistency. A `public` method marked `virtual` or `abstract` in a base class may be overridden in subclasses via `public override`, and must preserve exact parameter and return types (`E0207`). Note that `public` never alters [type system](../types.md) compatibility, implicit numeric widening, or left-to-right operand evaluation order: visibility affects symbol resolution and member-access legality (`E0208`, `E0209`), not runtime type identity.

When compiling a `TargetKind::Library` project, `binder.rs` invokes `validate_library_public_api_visibility` after Pass 3. That pass inspects all `public` top-level functions, `public` or `const` top-level fields, `public` interfaces, and `public` classes—including each `public` class's generic parameter bounds, `extends` superclass, `implements` interfaces, and all `public` or `protected` fields, methods, constructors, and operators. Whenever any inspected [`TypeAnnotation`](../types.md) resolves to a symbol belonging to an external source package whose dependency entry has `is_public_reexport == false` (`visibility: private` in `manifest.yaml`), the compiler emits `E0328` (`PrivateDependencyTypeLeak`).

## Ownership, Lowering, and Runtime Behavior

The `public` modifier has zero direct effect on [ARC reference counting](../../runtime/memory/arc.md) retain/release emission or `VirtualHeap` object layout: a `public` reference field emits identical field offsets, GC reference-field metadata, and `IncRef`/`DecRef` cycles to an identically typed `private` field. However, `public` profoundly shapes how the compiler lowers declarations into the [SLXB binary format](../../compilation/outputs/slxb_format.md) and [`ExportManifest`](../../compilation/outputs/slxb_symbols.md).

In `phases/export_api.rs`, when the compiler synthesizes the Section-7 API header for downstream packages, top-level classes, interfaces, enums, and free functions are emitted in release builds only if they carry `Modifier::Public` (and lack `Modifier::Extern`). Within an exported `public class`, `public` and `protected` methods, constructors, and operators are emitted into the header (`public` generic classes and `inline` functions preserve their source bodies so downstream callers can monomorphize or inline them), whereas `private` methods, `private` constructors, and destructors are stripped. Notably, `public` non-static fields and `private` non-static fields are both emitted in the header—with `private` field types opaque-preserved if needed—to keep downstream subclass instance field offsets aligned with the parent class layout.

In `phases/emitter/pipeline.rs`, `to_decl_modifier(Modifier::Public)` emits `DeclarationModifier::Public` into `ExportedClass`, `ExportedField`, `ExportedFunction`, `ExportedStatic`, and `ExportedEnum` records. For compiled bytecode functions, `CompiledFunction::is_public` is set to `true` when `Modifier::Public` is present (or when none of `Private`, `Internal`, or `Protected` is present), enabling external dynamic linking via `CallGlobal` and `GetStaticGlobal`/`SetStaticGlobal`. At runtime, the [Virtual Machine](../../runtime/execution/objects_and_vtables.md) performs no dynamic visibility checks on field loads, static reads, or VTable dispatches, as all `public` visibility guarantees are finalized statically during compilation.

## Verified Examples and Anti-Patterns

The following `GL-0011`-compliant example demonstrates idiomatic `public` usage across a class, a nested field, a constructor, an overloaded operator, an instance method, and the `public static int32 main()` program entry point.

```solix
package demo.visibility;

public class MeterReading {
    public int32 unit_count;

    public MeterReading(int32 initial_units) {
        this.unit_count = initial_units;
    }

    public int32 read_units() {
        return this.unit_count;
    }

    public MeterReading operator +(MeterReading other_reading) {
        return new MeterReading(this.unit_count + other_reading.unit_count);
    }
}

public class Main {
    public static int32 main() {
        MeterReading first_sample = new MeterReading(12);
        MeterReading second_sample = new MeterReading(30);
        MeterReading combined_sample = first_sample + second_sample;
        return combined_sample.read_units();
    }
}
```

In this valid program, `MeterReading` exports its type, constructor, field, method, and `+` operator across package boundaries via `public`, while `Main::main` uses `public static` so the runtime [entry resolver](../../runtime/loader/entry_resolution.md) can discover and execute it. By contrast, combining visibility modifiers, repeating `public`, or placing `public` on a destructor or local variable fails immediately during parsing:

```solix
package demo.invalid_public;

public class BrokenService {
    // Anti-Pattern: duplicate 'public' triggers E0172 (DuplicateModifierOnDeclaration)
    public public int32 duplicate_port = 8080;

    // Anti-Pattern: combining 'public' and 'private' triggers E0173 (ConflictingVisibilityModifiers)
    public private int32 conflicted_flag = 1;

    // Anti-Pattern: modifiers on destructors trigger E0130 (InvalidDestructorModifier)
    public ~BrokenService() {
    }

    public void check_local() {
        // Anti-Pattern: access modifiers on local variables trigger E0117 (ModifierOnLocalVariable)
        public int32 local_count = 0;
    }
}
```

Each anti-pattern above violates a distinct parser gate in `parser.rs`: `validate_modifiers` catches `duplicate_port` (`E0172`), `conflicted_flag` (`E0173`), and `~BrokenService()` (`E0130`), while `parse_statement_in_block` catches `public` before `local_count` (`E0117`).

---

## References

### Uses / Redirects To
- [Modifiers Index](README.md) — Parent overview comparing all fourteen modifiers and their permitted targets.
- [Modifier `private`](private.md) — Complementary visibility modifier restricting access strictly to the declaring class.
- [Modifier `protected`](protected.md) — Complementary visibility modifier granting access to subclasses via `extends`.
- [Modifier `internal`](internal.md) — Package-local visibility modifier excluded from external library API exports.
- [Binder Visibility Audit](../../compilation/pipeline/binder/visibility_audit.md) — Explains `E0328` private-dependency leak checks on `public` library APIs.
- [API Export Emitter](../../compilation/pipeline/emitter/api_export.md) — Details how `public` declarations are emitted into Section-7 `.slx` API headers.
- [SLXB Symbols & ExportManifest](../../compilation/outputs/slxb_symbols.md) — Documents `DeclarationModifier::Public` and `CompiledFunction::is_public` in compiled binaries.
- [Parser Diagnostics](../../compilation/diagnostics/parser_errors.md) — Catalogs `E0117`, `E0130`, `E0172`, `E0173`, `E0175`, and `E0185`.
- [Binder Diagnostics](../../compilation/diagnostics/binder_errors.md) — Catalogs `E0328` and semantic modifier errors.

### Used By / Referenced From
- [Modifiers Index](README.md) — Lists `public` in the normative modifier matrix and navigation index.
- [Declarations Index](../statements/declarations/README.md) — References modifier specifications from declaration target tables.
- [Class Declaration](../statements/declarations/class.md) — Applies `public` to cross-package nominal class exports.
- [Method & Function Declaration](../statements/declarations/method.md) — Applies `public` to exported methods, free functions, and `Main::main`.
- [Entry Resolution](../../runtime/loader/entry_resolution.md) — Relies on `public static` `Main::main` visibility for binary entrypoint discovery.
