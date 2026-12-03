# Modifier: `internal`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/binder.rs`](../../../../crates/solix-compilation/src/phases/binder/binder.rs), [`crates/solix-compilation/src/phases/export_api.rs`](../../../../crates/solix-compilation/src/phases/export_api.rs), [`crates/solix-compilation/src/phases/emitter/pipeline.rs`](../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `internal` modifier specifies package-scoped access visibility across Solix translation units, allowing all source files compiled within the same package to reference a type, function, or class member freely while withholding that declaration from downstream consumers outside the package boundary. Where [`private`](private.md) locks members inside a single declaring class and [`public`](public.md) exports symbols to external callers, `internal` provides the module-encapsulation boundary needed to share internal helper classes, interfaces, enums, and utilities across multiple `.slx` source files inside one package.

Unlike `private` and [`protected`](protected.md)—which are restricted exclusively to class members—`internal` is valid on both top-level declarations (`class`, `interface`, `enum`, and free functions) and class members (fields, methods, and constructors). The lexer scans `internal` as `TokenKind::KeywordInternal`, `Parser::parse_modifiers` records `Modifier::Internal`, and `validate_modifiers` rejects duplicate `internal` (`E0172`) or combinations with any other visibility modifier (`E0173`). During [Pass 3 type checking](../../compilation/pipeline/binder/type_checking.md), `internal` declarations resolve uniformly across translation units within the compiled package without triggering member-level encapsulation traps (`E0208` or `E0209`).

> [!NOTE]
> Inside `validate_library_public_api_visibility`, `internal` classes, interfaces, enums, free functions, and `internal` members of `public` classes are excluded from the `E0328` (`PrivateDependencyTypeLeak`) audit, enabling package-internal code to use types from `private` dependencies freely.

When emitting compiled library artifacts, the compiler actively enforces the package boundary of `internal` symbols. In `phases/export_api.rs`, `internal` top-level declarations and `internal` class members are excluded from release Section-7 exported API headers, and in `phases/emitter/pipeline.rs`, `to_decl_modifier` lowers `Modifier::Internal` to `DeclarationModifier::Private` while clearing `CompiledFunction::is_public` (`false`). External packages therefore cannot resolve `internal` types or invoke `internal` functions against a compiled `.slxb` dependency.

## Syntax and Lexical Grammar

Lexically, `internal` is a reserved keyword recognized as `TokenKind::KeywordInternal` and converted to `Modifier::Internal` inside `Parser::parse_modifiers`. It occupies the visibility slot of a declaration's modifier prefix and is mutually exclusive with `public`, `protected`, and `private`.

```ebnf
internal_top_level    ::= "internal" [ "abstract" | "final" | "extern" ] ( class_decl | interface_decl | enum_decl ) ;
internal_free_func    ::= "internal" [ "native" | "inline" | "extern" ] type_annotation ident [ generic_params ] "(" [ param_list ] ")" ( block | ";" ) ;
internal_class_member ::= "internal" [ "static" | "const" | "weak" | "virtual" | "override" | "abstract" | "final" | "inline" | "native" | "extern" ] member_tail ;
```

In `parser.rs`, `validate_modifiers` accepts `Modifier::Internal` on top-level and nested `class`, `interface`, and `enum` declarations, top-level free functions, and class-level fields, methods, and constructors. Repeating `internal` on one declaration emits `E0172` (`DuplicateModifierOnDeclaration`), and pairing `internal` with `public`, `protected`, or `private` emits `E0173` (`ConflictingVisibilityModifiers`). Placing `internal` on an `operator` overload emits `E0200` (`InvalidOperatorModifier`), placing it on a destructor `~ClassName()` emits `E0130` (`InvalidDestructorModifier`), placing it on a standalone top-level field emits `E0175` (`StandaloneFieldWithAccessModifier`), placing it on `package`, `import`, or `alias` emits `E0185` (`ModifierOnModuleStatement`), and placing it on a local variable inside a block emits `E0117` (`ModifierOnLocalVariable`).

## Contextual Rules, Modifiers, and Type Semantics

Within a package compilation unit, `internal` declarations participate in full static type checking, inheritance, and generic monomorphization alongside `public` declarations. An `internal class` can extend a `public` or `internal` base class, implement `public` or `internal` interfaces, and declare `internal virtual` or `internal abstract` methods overridden by subclasses in the same package. Inside a `public class`, individual helper fields, methods, and constructors may be marked `internal` so sibling classes within the same package can inspect or invoke them without exposing them to downstream package consumers.

On `interface` declarations, `internal` is valid on the interface itself (`internal interface`), restricting external visibility of the contract, while Pass 2 (`pass2_type_hierarchy.rs`) accepts `internal` on interface methods (only `private`, `protected`, `static`, `native`, `inline`, `virtual`, `override`, `const`, and `weak` are rejected on interface methods with `E0275`). On `enum` declarations, `internal enum` is valid alongside `public enum`, and Pass 1 (`pass1_symbol_discovery.rs`) copies the enum's modifier list onto every enum variant symbol. Note that `internal` cannot appear on `operator` overloads (`E0200`); operators that belong to the package surface must be marked `public` or left unqualified within an `internal class`.

During [Pass 1 symbol discovery](../../compilation/pipeline/binder/symbol_discovery.md), `SymbolTable::insert_symbol` records symbols in `source_exports` only when `entry.is_public()` is true, so `internal` symbols are never registered as public exports. During [Pass 3 type checking](../../compilation/pipeline/binder/type_checking.md), `resolve_symbol` resolves package-local declarations across every translation unit sharing the package prefix without raising `E0208` or `E0209`, because intra-package visibility is unrestricted for `internal` declarations. During `validate_library_public_api_visibility` in `binder.rs`, `internal` classes, interfaces, enums, free functions, and `internal` members of `public` classes are skipped from the public-API boundary check, allowing them to store or accept types imported from `private` dependencies without triggering `E0328`.

> [!WARNING]
> An `internal` member declared inside a `public class` is hidden from downstream callers, so a `public` method or `public` field inside a `public class` still cannot expose an `internal` type in its signature when downstream packages import the `public` type. Keep `internal` types confined to `internal` declarations and `private`/`internal` class internals.

## Ownership, Lowering, and Runtime Behavior

In terms of memory layout and [ARC ownership](../../runtime/memory/arc.md), `internal` behaves identically to `public` and `private` for all instance fields, `static` fields, and method bodies: instance fields keep their aligned `VirtualHeap` offsets and strong/weak reference tracking, `static` fields are assigned slots in `StaticLayout` and initialized inside `@init` via `SetStatic`, and instance methods occupy standard VTable slots in `ClassLayout` for intra-package virtual dispatch.

The distinguishing lowering behavior of `internal` occurs at the [API export](../../compilation/pipeline/emitter/api_export.md) and [SLXB emission](../../compilation/pipeline/emitter/bytecode_emitter.md) stages. In `phases/export_api.rs`, `emit_class_header` skips `internal` classes completely in release builds (`!is_debug && class_declaration.modifiers.contains(&Modifier::Internal)`), `emit_interface_header` and `emit_enum_header` skip all non-`public` interfaces and enums, `emit_top_level_method` skips non-`public` free functions in release builds, and `append_declaration_modifiers` omits `Modifier::Internal` from exported class members (`static` fields require `Public` or `Protected` to be exported). In `phases/emitter/pipeline.rs`, `to_decl_modifier(Modifier::Internal)` maps `Modifier::Internal` to `DeclarationModifier::Private` inside the `.slxb` `ExportManifest`, and `CompiledFunction::is_public` is forced to `false` whenever `Modifier::Internal` is present, ensuring external modules cannot dynamically bind to `internal` functions via `CallGlobal`.

## Verified Examples and Anti-Patterns

The following `GL-0011`-compliant example shows an `internal` utility class and an `internal` helper method on a `public` service class cooperating within the same package while exposing only the `public` entry surface.

```solix
package demo.internal_module;

internal class TokenGenerator {
    internal static int32 next_sequence() {
        return 1001;
    }
}

public class AuditService {
    internal int32 last_token_id;

    public AuditService() {
        this.last_token_id = TokenGenerator::next_sequence();
    }

    public int32 current_token() {
        return this.last_token_id;
    }
}

public class Main {
    public static int32 main() {
        AuditService service_instance = new AuditService();
        return service_instance.current_token();
    }
}
```

Attempting to place `internal` on disallowed targets—such as an operator overload, a destructor, a local variable, or alongside `public`—produces immediate parser diagnostics:

```solix
package demo.invalid_internal;

public class BrokenModule {
    private int32 raw_value;

    public BrokenModule(int32 initial_value) {
        this.raw_value = initial_value;
    }

    // Anti-Pattern: combining 'internal' and 'public' triggers E0173 (ConflictingVisibilityModifiers)
    public internal int32 ambiguous_flag = 0;

    // Anti-Pattern: 'internal' on an operator overload triggers E0200 (InvalidOperatorModifier)
    internal BrokenModule operator +(BrokenModule right_operand) {
        return new BrokenModule(this.raw_value + right_operand.raw_value);
    }

    // Anti-Pattern: modifiers on destructors trigger E0130 (InvalidDestructorModifier)
    internal ~BrokenModule() {
    }

    public void run_local() {
        // Anti-Pattern: access modifiers on local variables trigger E0117 (ModifierOnLocalVariable)
        internal int32 local_counter = 1;
    }
}
```

All four errors above are caught during syntactic validation in `parser.rs` (`E0173`, `E0200`, `E0130`, and `E0117`) before semantic binding begins.

---

## References

### Uses / Redirects To
- [Modifiers Index](README.md) — Parent modifiers overview comparing visibility qualifiers across declaration kinds.
- [Modifier `public`](public.md) — Cross-package visibility modifier required for exported library APIs.
- [Modifier `private`](private.md) — Class-only encapsulation modifier for members hidden from sibling classes in the same package.
- [Modifier `protected`](protected.md) — Inheritance-scoped visibility modifier for subclass hooks.
- [Binder Visibility Audit](../../compilation/pipeline/binder/visibility_audit.md) — Explains how `internal` declarations avoid `E0328` private-dependency leak errors.
- [API Export Emitter](../../compilation/pipeline/emitter/api_export.md) — Details how `internal` declarations are withheld from release Section-7 API headers.
- [SLXB Symbols & ExportManifest](../../compilation/outputs/slxb_symbols.md) — Documents how `Modifier::Internal` lowers to `DeclarationModifier::Private` and `is_public = false`.
- [Parser Diagnostics](../../compilation/diagnostics/parser_errors.md) — Catalogs `E0117`, `E0130`, `E0172`, `E0173`, `E0175`, `E0185`, and `E0200`.

### Used By / Referenced From
- [Modifiers Index](README.md) — Lists `internal` in the normative modifier matrix and navigation index.
- [Class Declaration](../statements/declarations/class.md) — Permits `internal` on top-level and nested package-private classes.
- [Interface Declaration](../statements/declarations/interface.md) — Permits `internal` on package-private interface contracts.
- [Enum Declaration](../statements/declarations/enum.md) — Permits `internal` on package-private enumerations.
- [Field Declaration](../statements/declarations/field.md) — Permits `internal` on package-accessible class fields.
- [Method & Function Declaration](../statements/declarations/method.md) — Permits `internal` on package-private methods and free functions.
