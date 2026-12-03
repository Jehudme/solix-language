# Modifier: `final`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), [`crates/solix-compilation/src/phases/emitter/pipeline.rs`](../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `final` modifier locks an inheritance boundary on either a [class declaration](../statements/declarations/class.md) or a class [method declaration](../statements/declarations/method.md). When placed on a class (`public final class`), `final` forbids any other class from inheriting from it via `extends`, closing the type hierarchy at that class. When placed on a class method (typically alongside [`override`](override.md), as `public final override`), `final` seals that specific method slot so derived subclasses cannot override or replace it further down the inheritance chain.

Solix separates inheritance locking (`final`) from value immutability (`const`) so each keyword carries an unambiguous single responsibility. While [`const`](const.md) prevents reassignment of class fields and local variable bindings, `final` governs solely subtyping and vtable slot sealing. Closing leaf classes and critical `override` hooks preserves security, thread/state invariants, and library ABI stability across package boundaries without prohibiting mutable fields inside the class itself.

During compilation, the parser accepts `Modifier::Final` exclusively on class and method declarations, [Binder Type Hierarchy](../../compilation/pipeline/binder/type_hierarchy.md) rejects any `extends` clause targeting a `final` class (`E0235`) and any subclass attempt to override a `final` method (`E0267`), and [Bytecode Emitter](../../compilation/pipeline/emitter/bytecode_emitter.md) preserves `DeclarationModifier::Final` in exported module metadata so external dependents enforce the same inheritance locks across packages.

> [!NOTE]
> Unlike Java or C++, `final` in Solix is **not** a variable immutability modifier. To declare an immutable local binding or constant field, use [`const`](const.md).

---

## Syntax and Lexical Grammar

```ebnf
final_class_decl   ::= { class_visibility } "final" "class" qualified_name
                       [ generic_params ] [ "extends" type_annotation ]
                       [ "implements" type_annotation { "," type_annotation } ]
                       "{" { class_member } "}" ;

final_method_decl  ::= { method_visibility } "final" [ "override" ]
                       return_type identifier [ generic_params ]
                       "(" [ parameter_list ] ")" block_statement ;

class_visibility   ::= "public" | "internal" ;
method_visibility  ::= "public" | "protected" | "private" | "internal" ;
```

The lexer maps `final` to `TokenKind::KeywordFinal`, which `parse_modifiers` in [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs) records as `Modifier::Final`. Modifiers may appear in any sequence prior to `class` or the method return type (`public final class` or `final public class`, `public final override` or `public override final`). Specifying `final` twice on the same declaration emits `E0172` (`DuplicateModifierOnDeclaration`), and mixing multiple access modifiers triggers `E0173` (`ConflictingVisibilityModifiers`).

Parser `validate_modifiers` admits `Modifier::Final` only in `"class"` and `"method"` modifier lists. Applying `final` to an `interface` emits `E0197` (`InvalidInterfaceModifier`), to an `enum` emits `E0198` (`InvalidEnumModifier`), to a free top-level function emits `E0199` (`InvalidFreeFunctionModifier`), to an operator overload emits `E0200` (`InvalidOperatorModifier`), and to a destructor (`~ClassName()`) emits `E0130` (`InvalidDestructorModifier`). Applying `final` to `package`, `import`, or `alias` emits `E0185` (`ModifierOnModuleStatement`).

---

## Contextual Rules, Modifiers, and Type Semantics

In [`pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), `final` enforces two primary structural invariants across the class hierarchy graph. First, while resolving `class Derived extends Base`, the binder inspects the resolved `SymbolEntry` of `Base`. Whenever `super_symbol_entry.modifiers.contains(&Modifier::Final)`, the binder emits `E0235` (`CannotInheritFromFinalClass`) anchored to the `super_annotation` span, preventing `Derived` from inheriting fields, constructors, or virtual slots from a sealed class.

Second, while validating non-static methods inside a derived class, `pass2_type_hierarchy.rs` inspects any inherited base method returned by `find_base_method`. If the base method carries `Modifier::Final`, the binder emits `E0267` (`FinalMethodOverridden`) regardless of whether the derived method specifies `override` or omits `override` (for non-`static`, non-`private` methods). Consequently, a subclass can neither replace a `final` method with `override` nor shadow its vtable slot without `override`.

A `final` class may still extend a non-final concrete or `abstract` superclass and may implement any number of interfaces, provided it fulfills every inherited `abstract` and interface method contract (`E0206` `UnimplementedInterfaceMethod` otherwise). On methods, `final` composes cleanly with `override` (`public final override void execute()`) to allow an intermediate subclass to implement a base `virtual` or `abstract` slot while forbidding all deeper subclasses from altering that implementation. Because `final` seals inheritance rather than instance mutability, fields inside a `final` class remain mutable unless individually declared `const`.

> [!WARNING]
> Because `final` classes cannot be extended (`E0235`), combining `final` with `abstract` on a class leaves the class simultaneously un-instantiable (`E0217`) and un-subclassable. Avoid pairing `final` with `abstract` on any type or method declaration.

---

## Ownership, Lowering, and Runtime Behavior

During `ClassLayout` construction in [`pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), a `final` class builds its `field_offsets`, `reference_field_offsets`, `weak_field_offsets`, `vtable_methods`, and `itable_methods` identically to an open concrete class, assigning a unique `vtable_id` so interface dispatch (`CallInterface`) and runtime type checks (`instanceof`) continue to work normally. When emitting `.slxb` bytecode and module exports in [`pipeline.rs`](../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs), `Modifier::Final` is mapped to `DeclarationModifier::Final`, ensuring that downstream modules importing a `final` class or method as an `extern` dependency still receive `E0235` or `E0267` if they attempt to extend or override it.

In [`ast_inliner.rs`](../../../../crates/solix-compilation/src/phases/optimizer/ast_inliner.rs), `final` itself is not on the exclusion list (`Virtual`, `Override`, `Native`, `Abstract`, `Extern`): a non-`virtual`, non-`override` concrete method marked `final` (or inside a `final` class) remains eligible for AST inlining when it satisfies body-size, non-recursion, and return-structure rules. A `final override` method retains `Modifier::Override` and therefore continues to occupy its inherited vtable slot for polymorphic base-typed call sites (`CallVirtual`), while monomorphic runtime executions quicken directly to `OpCode::CallVirtualDirect` in [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs).

Object allocation, stack frame passing, and [Deterministic ARC](../../runtime/memory/arc.md) behave identically for `final` and non-`final` classes: instances are heap-allocated via `OpCode::AllocObject` (or `BlockTag::ObjectPod` when the class contains only POD fields and no destructor), retained on assignment (`inc_ref`), and reclaimed deterministically when their strong reference count reaches zero.

---

## Verified Examples and Anti-Patterns

The valid example below uses `final override` on an intermediate subclass method to lock a security-critical step, and declares a leaf configuration class `final` so no downstream code can subclass it.

```solix
package spec.modifiers.final_demo;

import solix.io.Console;

public class AuthSession {
    public virtual string session_kind() {
        return "base";
    }
}

public class VerifiedSession extends AuthSession {
    public final override string session_kind() {
        return "verified";
    }
}

public final class ImmutableAuditRecord extends VerifiedSession {
    public string record_id;

    public ImmutableAuditRecord(string initial_id) {
        this.record_id = initial_id;
    }
}

public class Main {
    public static int32 main() {
        ImmutableAuditRecord entry = new ImmutableAuditRecord("audit-001");
        Console::println(entry.session_kind() + ":" + entry.record_id);
        return 0;
    }
}
```

`VerifiedSession` implements and seals `session_kind()` using `final override`, while `ImmutableAuditRecord` extends `VerifiedSession` to inherit that sealed behavior and closes the inheritance hierarchy with `public final class`.

The anti-pattern below demonstrates the two core hierarchy diagnostics triggered by `final`: attempting to override a `final` method (`E0267`) and attempting to extend a `final` class (`E0235`).

```solix
// Anti-Pattern: extending a final class or overriding a final method
package spec.modifiers.final_anti_pattern;

public class SecurityBase {
    public virtual int32 clearance_level() {
        return 1;
    }
}

public class SealedBase extends SecurityBase {
    public final override int32 clearance_level() {
        return 2;
    }
}

public class TamperedSubclass extends SealedBase {
    public override int32 clearance_level() {       // E0267: FinalMethodOverridden
        return 99;
    }
}

public final class LockedToken {
    public int32 token_value;
}

public class ForgedToken extends LockedToken {      // E0235: CannotInheritFromFinalClass
}
```

Both `TamperedSubclass::clearance_level` and `ForgedToken` are rejected during type hierarchy binding in `pass2_type_hierarchy.rs`.

---

## References

### Uses / Redirects To
- [Modifiers Index](README.md) — Parent overview of all 14 declaration and member modifiers in Solix.
- [Virtual Modifier](virtual.md) — Declares overridable base methods that can later be sealed with `final override`.
- [Override Modifier](override.md) — Combines with `final` (`final override`) to implement and seal a base virtual slot.
- [Const Modifier](const.md) — Distinct value-immutability modifier for fields and local bindings.
- [Parser Errors](../../compilation/diagnostics/parser_errors.md) — Diagnostic reference for `E0130`, `E0172`, `E0173`, `E0185`, and `E0197`–`E0200`.
- [Binder Errors](../../compilation/diagnostics/binder_errors.md) — Diagnostic reference for `E0235` (`CannotInheritFromFinalClass`) and `E0267` (`FinalMethodOverridden`).
- [Binder Type Hierarchy](../../compilation/pipeline/binder/type_hierarchy.md) — Enforces class and method inheritance locks across modules.

### Used By / Referenced From
- [Modifiers Index](README.md) — Indexes `final` under Inheritance Lock for classes and instance methods.
- [Class Declaration](../statements/declarations/class.md) — Lists `final` as a valid modifier sealing class inheritance.
- [Method Declaration](../statements/declarations/method.md) — Lists `final` as a valid modifier sealing method overrides.
