# Modifier: `protected`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/binder/binder.rs`](../../../../crates/solix-compilation/src/phases/binder/binder.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `protected` modifier defines inheritance-scoped visibility for class fields, methods, and constructors, permitting access from within the declaring class and from any direct or transitive subclass declared with `extends`, while prohibiting access from unrelated classes or free functions. It bridges the gap between [`public`](public.md) API exposure and [`private`](private.md) isolation by allowing an extensible base class—particularly an [`abstract`](abstract.md) base class—to expose extension hooks, shared state, or base constructors to derived implementations without making those internals part of the general caller surface.

Across the compiler pipeline, `protected` participates in syntactic validation, inheritance hierarchy checks, member access verification, and library leak auditing. The lexer produces `TokenKind::KeywordProtected`, and `Parser::parse_modifiers` records `Modifier::Protected` exclusively on class fields, methods, and constructors. In Pass 2 of the [semantic binder](../../compilation/pipeline/binder/type_hierarchy.md), `protected` composes with `virtual`, `override`, `abstract`, `final`, `static`, `const`, `weak`, `inline`, `native`, and `extern`, while being rejected on interface methods (`E0275`). In Pass 3, `TypeCheckingVisitor` verifies every `MemberAccess` targeting a `protected` member using `is_subclass_or_same(current_class, owner_class)` and emits `E0209` (`ProtectedAccessViolation`) when invoked outside the inheritance hierarchy.

> [!IMPORTANT]
> Because external packages can subclass a `public class` and override or call its `protected` members, `protected` members of a `public class` are treated as part of a library's exported API surface. Consequently, `validate_library_public_api_visibility` audits `protected` fields, methods, and constructors for references to `private` dependency types and rejects leaks with `E0328` (`PrivateDependencyTypeLeak`).

At the lowering and runtime layers, `protected` incurs no runtime permission checks. The [API exporter](../../compilation/pipeline/emitter/api_export.md) preserves `protected` members inside exported `extern public class` headers so downstream packages can subclass and override them, while `phases/emitter/pipeline.rs` encodes `DeclarationModifier::Protected` in the `.slxb` `ExportManifest` and sets `CompiledFunction::is_public = false` so external code cannot invoke a `protected` function directly as an exported standalone entry.

## Syntax and Lexical Grammar

The lexical scanner recognizes `protected` as `TokenKind::KeywordProtected`, and `Parser::parse_modifiers` converts it to `Modifier::Protected` as part of a declaration's leading modifier sequence. Like all visibility keywords, `protected` may appear in any order relative to non-visibility modifiers, though Solix style places `protected` at the start of the declaration.

```ebnf
protected_field_decl  ::= [ "protected" ] [ "static" | "const" | "weak" | "extern" ] type_annotation ident [ "=" expression ] ";" ;
protected_method_decl ::= [ "protected" ] [ "static" | "virtual" | "override" | "abstract" | "final" | "inline" | "native" | "extern" ] type_annotation ident [ generic_params ] "(" [ param_list ] ")" ( block | ";" ) ;
protected_ctor_decl   ::= [ "protected" ] [ "inline" | "extern" ] ClassIdent "(" [ param_list ] ")" [ ":" "super" "(" [ arg_list ] ")" ] block ;
```

`Parser::validate_modifiers` enforces both uniqueness and target eligibility for `protected`. Repeating `protected` on the same declaration emits `E0172` (`DuplicateModifierOnDeclaration`), and pairing `protected` with `public`, `private`, or `internal` emits `E0173` (`ConflictingVisibilityModifiers`). Because `protected` is a class-member inheritance qualifier, `parse_top_level_element` and `parse_class_member` reject it on top-level `class` (`E0196`), `interface` (`E0197`), `enum` (`E0198`), free function (`E0199`), `operator` (`E0200`), destructor (`E0130`), standalone top-level field (`E0175`), module statement (`E0185`), and local variable (`E0117`) declarations.

## Contextual Rules, Modifiers, and Type Semantics

Inside a class body, `protected` integrates directly with Solix's polymorphism and inheritance model. Unlike `private`, `protected` is fully compatible with `virtual`, `override`, `abstract`, and `final` on instance methods, enabling base classes to define `protected abstract` template hooks or `protected virtual` defaults that subclasses refine with `protected override` (or widen to `public override`). On `interface` declarations, however, all interface methods are uniformly public behavioral contracts, so Pass 2 rejects `protected` on any interface method with `E0275` (`ModifierNotApplicableToDeclaration`).

Access control for `protected` members is evaluated during [Pass 3 type checking](../../compilation/pipeline/binder/type_checking.md) whenever an expression resolves to a class field or method whose `SymbolEntry::is_protected()` returns `true`. The checker examines `self.current_class`: if the access occurs inside a free function (`None`), `ProtectedAccessViolation` (`E0209`) is emitted immediately; if the access occurs inside a class `curr`, the binder calls `self.is_subclass_or_same(curr, current_class_id)`, which walks `parent_symbol` edges upward from `curr` until either `current_class_id` is reached or the hierarchy root is exhausted. Notice that `current_class_id` is the class in the hierarchy where the `protected` member is declared, and the check verifies that the *caller's enclosing class* inherits from or equals that declaring class, allowing subclasses to access inherited `protected` state via `this`, `super`, or class-scoped `::` (for `protected static` members).

> [!WARNING]
> Do not place types imported from a `private` dependency (`manifest.yaml` dependencies without `visibility: public`) inside the type signature of a `protected` field, method, or constructor on a `public class` in a library crate. Because external consumers can extend `public` classes, the binder treats `protected` members as exported API surface and fails the build with `E0328` (`PrivateDependencyTypeLeak`).

In `validate_library_public_api_visibility` (`binder.rs`), `inspect_class_for_private_leak` explicitly checks `is_public_or_protected(&member.modifiers)` across fields, methods, constructors, and operators of every `public class`. By contrast, if the enclosing class itself is `internal` or non-`public`, its `protected` members are never exported and are exempt from `E0328`.

## Ownership, Lowering, and Runtime Behavior

The `protected` modifier imposes no change on [ARC reference counting](../../runtime/memory/arc.md), heap allocation, or field layout offsets relative to `public` or `private`. Instance fields marked `protected` occupy ordinary aligned slots inside `VirtualHeap` object allocations, register strong GC-managed reference offsets in `ClassLayout::reference_field_offsets` (unless also marked `weak`), and obey deterministic `IncRef`/`DecRef` semantics on assignment and destruction. Static `protected` fields live in `StaticLayout` slots initialized once in `@init` via `SetStatic`, and `protected` virtual or abstract instance methods occupy standard VTable slots in `ClassLayout::vtable_methods` for dynamic dispatch through `CallVirtual`.

When the compiler emits library metadata and `.slxb` artifacts, `protected` receives distinct treatment from both `public` and `private`. In `phases/export_api.rs`, `emit_class_header` includes `protected` fields, methods, constructors, and operators inside the `extern public class` header so downstream projects compiling against the library can subclass the type, call `super(...)` on a `protected` constructor, and override `protected virtual` or `protected abstract` methods. Simultaneously, in `phases/emitter/pipeline.rs`, `to_decl_modifier(Modifier::Protected)` records `DeclarationModifier::Protected` in `ExportManifest`, while `CompiledFunction::is_public` evaluates to `false` for `protected` methods and constructors because they are excluded from general public non-subclass entry exposure.

## Verified Examples and Anti-Patterns

The following `GL-0011`-compliant example demonstrates an `abstract` base class using a `protected` constructor, a `protected` field, and a `protected abstract` hook method implemented by a concrete subclass.

```solix
package demo.inheritance;

public abstract class PipelineStep {
    protected string step_label;

    protected PipelineStep(string initial_label) {
        this.step_label = initial_label;
    }

    protected abstract int32 compute_weight();

    public int32 execute_step() {
        return this.compute_weight();
    }
}

public class ValidationStep extends PipelineStep {
    private int32 rule_count;

    public ValidationStep(string label_text, int32 rules) : super(label_text) {
        this.rule_count = rules;
    }

    protected override int32 compute_weight() {
        return this.rule_count * 10;
    }
}

public class Main {
    public static int32 main() {
        PipelineStep active_step = new ValidationStep("schema", 4);
        return active_step.execute_step();
    }
}
```

Here, `ValidationStep` legitimately chains to the `protected` base constructor via `: super(label_text)` and implements `protected abstract compute_weight()` via `protected override`, while `Main::main` interacts strictly through the `public` `execute_step()` interface. Conversely, calling or reading a `protected` member from an unrelated class—or placing `protected` on a top-level class or interface method—triggers compile-time errors:

```solix,compile_fail
package demo.invalid_protected;

public class BaseRecord {
    protected int32 internal_revision = 3;

    protected BaseRecord() {
    }
}

// Anti-Pattern: 'protected' on a top-level class triggers E0196 (InvalidClassModifier)
protected class IllegalTopLevel {
}

public class Main {
    public static int32 main() {
        BaseRecord record_handle = new BaseRecord();
        // Anti-Pattern: accessing a protected member from an unrelated class triggers E0209 (ProtectedAccessViolation)
        return record_handle.internal_revision;
    }
}
```

In this counter-example, the parser rejects `protected class IllegalTopLevel` with `E0196`, and Pass 3 rejects `record_handle.internal_revision` inside `Main` (which does not extend `BaseRecord`) with `E0209`.

---

## References

### Uses / Redirects To
- [Modifiers Index](README.md) — Parent modifiers overview comparing visibility qualifiers across declaration kinds.
- [Modifier `public`](public.md) — Unrestricted visibility modifier for caller-facing APIs.
- [Modifier `private`](private.md) — Tighter encapsulation modifier forbidding even subclass access.
- [Modifier `abstract`](abstract.md) — Frequently paired with `protected` on base constructors and template-method hooks.
- [Modifier `virtual`](virtual.md) — Enables dynamic dispatch for `protected virtual` extension points.
- [Modifier `override`](override.md) — Required on subclasses reimplementing `protected virtual` or `protected abstract` methods.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Details Pass 3 `is_subclass_or_same` access verification (`E0209`).
- [Binder Visibility Audit](../../compilation/pipeline/binder/visibility_audit.md) — Explains why `protected` members of `public` classes are checked for `E0328` leaks.
- [API Export Emitter](../../compilation/pipeline/emitter/api_export.md) — Documents how `protected` members appear in exported library headers.
- [Binder Diagnostics](../../compilation/diagnostics/binder_errors.md) — Catalogs `E0209`, `E0275`, and `E0328`.

### Used By / Referenced From
- [Modifiers Index](README.md) — Lists `protected` in the normative modifier matrix and navigation index.
- [Field Declaration](../statements/declarations/field.md) — Documents `protected` fields shared with subclasses.
- [Method & Function Declaration](../statements/declarations/method.md) — Documents `protected` template hooks and overrides.
- [Constructor Declaration](../statements/declarations/constructor.md) — Documents `protected` constructors invoked via `: super(...)`.
