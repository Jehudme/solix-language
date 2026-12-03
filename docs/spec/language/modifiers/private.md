# Modifier: `private`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/export_api.rs`](../../../../crates/solix-compilation/src/phases/export_api.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `private` modifier enforces strict class-level encapsulation by confining access to a class field, method, or constructor exclusively to code executing within the declaring class itself. Neither unrelated classes in the same package nor derived subclasses declared with `extends` may read, write, invoke, or construct a `private` member. By narrowing visibility to a single class boundary, `private` allows library authors to evolve internal representations, helper routines, and invariant checks without breaking source compatibility for downstream callers or subclass implementers.

Enforcing `private` spans the lexer, parser, semantic binder, and API exporter while imposing zero runtime guard instructions in bytecode. After the lexer emits `TokenKind::KeywordPrivate`, the [parser](../../compilation/pipeline/parser.md) accepts `private` strictly on class members (fields, methods, and constructors), rejecting it on top-level classes (`E0196`), interfaces (`E0197`), enums (`E0198`), free functions (`E0199`), operators (`E0200`), destructors (`E0130`), and local variables (`E0117`). During semantic analysis, Pass 2 forbids combining `private` with `virtual`, `override`, or `abstract` (`E0274`), and Pass 3 checks every `MemberAccess` expression against `self.current_class == Some(current_class_id)` and rejects unauthorized access with `E0208` (`PrivateAccessViolation`).

> [!IMPORTANT]
> Because `private` is strictly a member-encapsulation modifier in Solix, it is **not** permitted on top-level `class`, `interface`, `enum`, or free function declarations. Use [`internal`](internal.md) when you want a top-level type or package function to remain invisible outside the declaring package.

At the emission and binary packaging boundary, `private` suppresses symbol exposure while preserving binary object layout integrity. The [API exporter](../../compilation/pipeline/emitter/api_export.md) omits `private` methods and constructors from Section-7 exported API headers in release builds, and the [pipeline emitter](../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs) sets `CompiledFunction::is_public = false` while tagging `DeclarationModifier::Private` in the `.slxb` `ExportManifest`. For instance fields, however, `export_api.rs` retains field slots (anonymizing type names where required) so external subclasses inherit accurate byte offsets in `ClassLayout`.

## Syntax and Lexical Grammar

Syntactically, `private` is scanned as `TokenKind::KeywordPrivate` in `crates/solix-common/src/tokens.rs` and parsed into `Modifier::Private` inside `Parser::parse_modifiers`. Because the parser recognizes modifier lists uniformly ahead of member declarations, `private` can combine with compatible storage or linkage modifiers such as `static`, `const`, `weak`, `inline`, `native`, `final`, and `extern` in any token order, though convention places `private` first.

```ebnf
private_field_decl  ::= [ "private" ] [ "static" | "const" | "weak" | "extern" ] type_annotation ident [ "=" expression ] ";" ;
private_method_decl ::= [ "private" ] [ "static" | "final" | "inline" | "native" | "extern" ] type_annotation ident [ generic_params ] "(" [ param_list ] ")" ( block | ";" ) ;
private_ctor_decl   ::= [ "private" ] [ "inline" | "extern" ] ClassIdent "(" [ param_list ] ")" [ ":" "super" "(" [ arg_list ] ")" ] block ;
```

In `parser.rs`, `validate_modifiers` restricts `private` to class fields, class methods, and class constructors. Any declaration repeating `private` produces `E0172` (`DuplicateModifierOnDeclaration`), and any declaration combining `private` with `public`, `protected`, or `internal` produces `E0173` (`ConflictingVisibilityModifiers`). Attempting to place `private` on a top-level `class`, `interface`, `enum`, or free function emits `E0196`, `E0197`, `E0198`, or `E0199` respectively; placing it on an `operator` overload emits `E0200`; placing it on a destructor `~ClassName()` emits `E0130`; placing it on a standalone top-level field emits `E0175`; placing it on `package`, `import`, or `alias` emits `E0185`; and placing it on a local variable declaration inside a block emits `E0117`.

## Contextual Rules, Modifiers, and Type Semantics

Inside a class declaration, `private` interacts tightly with Solix's inheritance, dispatch, and interface rules during [Pass 2 type hierarchy construction](../../compilation/pipeline/binder/type_hierarchy.md). First, interface methods represent public behavioral contracts that implementing classes must satisfy; consequently, Pass 2 rejects `private` on any interface method with `E0275` (`ModifierNotApplicableToDeclaration`). Second, a `private` class method cannot participate in dynamic polymorphism because subclasses cannot observe or override it: combining `private` with `virtual` or `override` emits `E0274` (`ConflictingModifierCombination`), and combining `private` with `abstract` likewise emits `E0274`. Conversely, `private` composes cleanly with `static` for internal helper utilities, with `inline` for zero-overhead internal helpers, with `native` for hidden FFI bindings (`private static native` is the standard pattern across `libraries/solixlib/`), and with `final` on concrete non-overridable helper methods.

When a subclass declares an instance method with the same name as a non-`private`, non-`static` method in a superclass without specifying `override`, Pass 2 checks whether the base method was `virtual` (emitting `E0207`) or `final` (emitting `E0267`). Because `private` methods are excluded from that subclass override check (`!method_declaration.modifiers.contains(&Modifier::Private)`), a `private` method in a subclass stays strictly local to that subclass and never collides with a base class's `virtual` or `final` method slots.

During [Pass 3 type checking](../../compilation/pipeline/binder/type_checking.md), every field read, field write, and method call resolved through a class `MemberAccess` (`object.member` or `ClassName::member`) verifies `child_entry.is_private()`. Access succeeds only when `self.current_class == Some(current_class_id)`, where `current_class_id` is the exact `SymbolId` of the class in the inheritance chain that declares the member. Consequently, methods and constructors inside the same class may access `private` fields and methods both on `this` and on another instance of the exact same class type, whereas any access from a free function, an unrelated class, or even a subclass triggers `E0208` (`PrivateAccessViolation`). Note that `private` constructors prevent external `new ClassName(...)` instantiation (`E0208` when constructor visibility is enforced or omitted from exported headers), making `private` constructors useful for enforcing factory construction via `public static` methods.

> [!NOTE]
> When compiling a `TargetKind::Library`, the `validate_library_public_api_visibility` audit in `binder.rs` skips `private` fields, methods, constructors, and operators when checking for `E0328` (`PrivateDependencyTypeLeak`). A library may therefore store fields or accept parameters whose types come from `private` dependencies inside `private` members without leaking them into its public ABI.

## Ownership, Lowering, and Runtime Behavior

At the memory and ownership level, `private` changes neither object layout nor [ARC retain/release](../../runtime/memory/arc.md) instrumentation. Every `private` instance field occupies its aligned byte offset inside the class's `VirtualHeap` instance payload alongside `public` and `protected` fields, and if its unwrapped type is a GC-managed reference type without the [`weak`](weak.md) qualifier, its offset is still recorded in `ClassLayout::reference_field_offsets` so the deallocator and cycle collector trace and release it deterministically when the object's reference count reaches zero. Likewise, `private static` fields occupy dedicated 0-based slots in `StaticLayout` and are initialized once in topological dependency order inside `@init` via `SetStatic`.

At the bytecode and binary-packaging boundary, `private` alters both visibility metadata and VTable participation. In `phases/binder/passes/pass2_type_hierarchy.rs`, non-`static` methods (including `private` instance methods) are assigned slots in `class_layout.vtable_methods` and `method_slots` for uniform instance invocation, while `private static` methods bypass VTable slots and compile to direct `Call` instructions. In `phases/emitter/pipeline.rs`, `to_decl_modifier(Modifier::Private)` writes `DeclarationModifier::Private` into `ExportManifest`, sets `CompiledFunction::is_public = false`, and filters `private` methods and constructors out of the exported API surface. In `phases/export_api.rs`, `private` methods, constructors, and operators are omitted from release API headers, while `private` instance fields keep their placeholder declarations (`format_type_annotation(..., true)`) so external subclasses compute matching field offsets in `ClassLayout`.

## Verified Examples and Anti-Patterns

The following `GL-0011`-compliant program illustrates idiomatic use of `private` to hide mutable internal state, a helper method, and an invariant-enforcing `private` constructor behind a `public static` factory method.

```solix
package demo.encapsulation;

public class SessionToken {
    private string secret_value;
    private int32 usage_count;

    private SessionToken(string initial_secret) {
        this.secret_value = initial_secret;
        this.usage_count = 0;
    }

    public static SessionToken issue(string seed_text) {
        return new SessionToken(seed_text);
    }

    private void record_use() {
        this.usage_count = this.usage_count + 1;
    }

    public int32 consume_and_count() {
        this.record_use();
        return this.usage_count;
    }
}

public class Main {
    public static int32 main() {
        SessionToken token_handle = SessionToken::issue("alpha-key");
        return token_handle.consume_and_count();
    }
}
```

Attempting to apply `private` to top-level declarations, combine it with virtual dispatch, or access a `private` member from outside its declaring class triggers distinct compile-time diagnostics across the parser and semantic binder:

```solix
package demo.invalid_private;

// Anti-Pattern: 'private' on a top-level class triggers E0196 (InvalidClassModifier)
private class HiddenTopLevel {
    private int32 secret_code = 42;

    // Anti-Pattern: 'private' combined with 'virtual' triggers E0274 (ConflictingModifierCombination)
    private virtual void cannot_dispatch() {
    }
}

public class Main {
    public static int32 main() {
        HiddenTopLevel hidden_obj = new HiddenTopLevel();
        // Anti-Pattern: reading a private field from another class triggers E0208 (PrivateAccessViolation)
        return hidden_obj.secret_code;
    }
}
```

In this invalid snippet, the parser catches `private class` with `E0196`, Pass 2 catches `private virtual` with `E0274`, and Pass 3 catches `hidden_obj.secret_code` inside `Main::main` with `E0208`.

---

## References

### Uses / Redirects To
- [Modifiers Index](README.md) — Parent modifiers overview comparing visibility qualifiers across declaration kinds.
- [Modifier `public`](public.md) — Contrast with unrestricted cross-package visibility and public API export.
- [Modifier `protected`](protected.md) — Subclass-accessible visibility modifier for extensible class members.
- [Modifier `internal`](internal.md) — Package-scoped visibility modifier required for hiding top-level types and free functions.
- [Modifier `weak`](weak.md) — Often paired with `private` on reference fields to prevent ARC retain cycles.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Explains Pass 3 member access enforcement (`E0208`).
- [Binder Type Hierarchy](../../compilation/pipeline/binder/type_hierarchy.md) — Details Pass 2 conflicts between `private` and `virtual`/`override`/`abstract` (`E0274`).
- [API Export Emitter](../../compilation/pipeline/emitter/api_export.md) — Documents how `private` methods are stripped while field layout offsets are preserved.
- [Parser Diagnostics](../../compilation/diagnostics/parser_errors.md) — Catalogs `E0117`, `E0130`, `E0172`, `E0173`, and `E0196`–`E0200`.
- [Binder Diagnostics](../../compilation/diagnostics/binder_errors.md) — Catalogs `E0208`, `E0274`, and `E0275`.

### Used By / Referenced From
- [Modifiers Index](README.md) — Lists `private` in the normative modifier matrix and navigation index.
- [Field Declaration](../statements/declarations/field.md) — Documents `private` encapsulation of class state.
- [Method & Function Declaration](../statements/declarations/method.md) — Documents `private` helper methods and `private static native` bindings.
- [Constructor Declaration](../statements/declarations/constructor.md) — Documents `private` constructors for factory-only instantiation patterns.
