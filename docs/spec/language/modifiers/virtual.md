# Modifier: `virtual`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-runtime/src/vm/fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `virtual` modifier enables dynamic runtime polymorphism on concrete class instance methods. Unlike [`abstract`](abstract.md) methods—which omit a body and force subclasses to supply an implementation—a `virtual` method provides a complete default implementation in the declaring class while explicitly opting into subclass replacement via [`override`](override.md). Without `virtual`, concrete instance methods are non-overridable by default, protecting invariants against accidental shadowing or behavioral hijacking across deep class hierarchies.

Solix makes dynamic overriding opt-in rather than implicit so compiler phases and runtime engineers can tell directly from a class declaration which methods form stable extension points. Requiring `virtual` on the base method and `override` on the subclass implementation eliminates silent signature mismatches and makes vtable polymorphism explicit at every boundary. At the same time, the [AST Function & Method Inliner](../../compilation/pipeline/optimizer/ast_inliner.md) can safely inline non-virtual concrete methods when eligible while preserving dynamic vtable dispatch for `virtual` slots.

End-to-end execution spans four coordinated compiler and VM stages: the parser validates that `virtual` appears only on method declarations, [Binder Type Hierarchy](../../compilation/pipeline/binder/type_hierarchy.md) validates visibility and modifier compatibility and assigns a deterministic vtable slot index, [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) forbids virtual dispatch on `this` inside destructors, and the [Register VM Interpreter](../../runtime/execution/interpreter.md) executes `OpCode::CallVirtual` with inline monomorphic quickening (`CallVirtualDirect`).

> [!NOTE]
> For subclass replacement rules and signature checks, inspect [Override Modifier](override.md). For sealing an existing virtual slot against further overrides, inspect [Final Modifier](final.md).

---

## Syntax and Lexical Grammar

```ebnf
virtual_method_decl ::= { method_modifier } "virtual" { method_modifier }
                        return_type identifier [ generic_params ]
                        "(" [ parameter_list ] ")" block_statement ;

method_modifier     ::= "public" | "protected" | "internal" | "final" | "extern" ;
```

The lexer produces `TokenKind::KeywordVirtual`, which `parse_modifiers` in [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs) maps to `Modifier::Virtual`. Although modifier keywords may appear in any order before the return type, convention places the access modifier before `virtual` (for example `public virtual void render()`). Specifying `virtual` more than once on a declaration emits `E0172` (`DuplicateModifierOnDeclaration`), and mixing multiple access modifiers triggers `E0173` (`ConflictingVisibilityModifiers`).

Parser `validate_modifiers` admits `Modifier::Virtual` exclusively within `"method"` declarations. Using `virtual` on a `class` emits `E0196` (`InvalidClassModifier`), on an `interface` emits `E0197` (`InvalidInterfaceModifier`), on an `enum` emits `E0198` (`InvalidEnumModifier`), on a free top-level function emits `E0199` (`InvalidFreeFunctionModifier`), on an operator overload emits `E0200` (`InvalidOperatorModifier`), and on a destructor (`~ClassName()`) emits `E0130` (`InvalidDestructorModifier`). Using `virtual` on `package`, `import`, or `alias` emits `E0185` (`ModifierOnModuleStatement`), while placing it before a local variable inside a function body triggers `E0117` (`ModifierOnLocalVariable`).

Unlike `abstract` and `native` methods, a non-`extern` `virtual` method requires a block body `{ ... }`; omitting a body and terminating with `;` on a non-`extern` concrete method fails during binder body checking or produces an empty stub depending on declaration modifiers. When `virtual` appears on an `extern` method signature (`extern` class or `extern` modifier), the parser enforces bodyless `;` unless the method is generic, variadic, or inside a generic class (`E0137` `ExternWithBody`).

---

## Contextual Rules, Modifiers, and Type Semantics

Semantic analysis in [`pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs) applies strict declaration and inheritance checks to `virtual`. Even if an AST node passes initial syntactic recovery, `pass2_type_hierarchy.rs` emits `E0276` (`VirtualOnNonMethod`) if `virtual` appears on a class or free function, and `E0275` (`ModifierNotApplicableToDeclaration`) if `virtual` appears on a field, constructor, or interface method (since all interface methods are inherently polymorphic contracts).

On class methods, `virtual` is incompatible with `static`, `private`, `abstract`, and `native`. Combining `virtual` with `static` or `abstract` emits `E0274` (`ConflictingModifierCombination`) because static methods lack a `this` instance pointer for runtime vtable lookup and `abstract` methods already define a pure virtual slot with no body. Combining `virtual` with `private` emits `E0274` because `private` members are invisible to derived classes and therefore cannot be overridden. Combining `virtual` with `native` likewise emits `E0274`, as native FFI stubs are resolved directly via `NativeRegistry` rather than subclass vtable dispatch.

When a derived class declares a non-`static`, non-`private` method whose name and parameter types match an inherited `virtual` method from a base class, the derived method **must** include the `override` modifier. Omitting `override` on a matching signature causes `pass2_type_hierarchy.rs` to emit `E0207` (`MethodOverrideMismatch`) with the diagnostic reason `"missing 'override' modifier on virtual method implementation"`. Conversely, if the derived method includes `override`, it must preserve identical parameter types and return type (checked via `Type::FunctionPointer` equality), or `E0207` is emitted. Attempting to override a non-virtual concrete base method emits `E0283` (`OverrideNonVirtualMethod`), and attempting to override a `final` base method emits `E0267` (`FinalMethodOverridden`).

During method body checking in [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), Solix enforces destructor safety around `virtual` dispatch. Calling any `virtual` or `override` method on `this` inside a class destructor (`~ClassName()`) is rejected with `E0320` (`VirtualCallInDestructorForbidden`), preventing dynamic dispatch into derived-class overrides whose own subclass fields have already been torn down during deterministic destruction.

> [!IMPORTANT]
> Never invoke `this.virtual_method()` inside `~ClassName()`. Because subclass destructors execute before superclass destructors or may leave derived state partially released, `pass3_type_checking.rs` rejects virtual self-dispatch inside destructors with `E0320`.

---

## Ownership, Lowering, and Runtime Behavior

Every non-static method on a class receives a deterministic zero-based slot index in `ClassLayout::vtable_methods` and `ClassLayout::method_slots` inside [`pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs). Base class slots are copied into every subclass layout in topological order, and each `override` method replaces the exact slot index occupied by the base `virtual` method while preserving slot layout compatibility across the entire inheritance tree. Metadata for `Modifier::Virtual` is preserved in the emitted binary as `DeclarationModifier::Virtual` so dependent packages importing the class respect its virtual contract.

At optimization time, [`ast_inliner.rs`](../../../../crates/solix-compilation/src/phases/optimizer/ast_inliner.rs) explicitly refuses to register `virtual` (and `override`) methods as AST inlining candidates, regardless of `inline_threshold`, because call sites targeting a base-typed reference may dispatch to any subclass implementation at runtime. Similarly, [Escape Analysis](../../compilation/pipeline/optimizer/escape_analysis.md) classifies `OpCode::CallVirtual` and `OpCode::CallVirtualDirect` as `GlobalEscape` points for arguments passed across the dynamic call boundary.

At bytecode emission and runtime execution in [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs), dispatching through a `virtual` method emits `OpCode::CallVirtual`. The VM verifies the receiver `this` is non-null (`Value::Ref`), reads the 32-bit `vtable_id` stored in the first 4 bytes of the heap object payload, and indexes `context.flat_vtables[vtable_id][slot]` to obtain the target `global_func_id`. On the first execution of a non-polymorphic call site (when bit `0x8000` of the slot operand is clear), the VM records a `MonomorphicCallSite { expected_vtable_id, original_slot, target_func_id }` entry and patches the instruction in-place to `OpCode::CallVirtualDirect` via [Bytecode Quickening](../../runtime/execution/quickening.md). If a later invocation encounters a different runtime `vtable_id`, `CallVirtualDirect` de-quickens back to `CallVirtual` with polymorphic bit `0x8000` set so subsequent calls perform direct table lookup without re-patching.

---

## Verified Examples and Anti-Patterns

The valid example below defines a base `Notification` class with a `virtual` `format_message()` method that returns a default format, alongside a `PriorityNotification` subclass that replaces it using `override` and invokes the base version via `super`.

```solix
package spec.modifiers.virtual_demo;

import solix.io.Console;

public class Notification {
    protected string body_text;

    public Notification(string initial_text) {
        this.body_text = initial_text;
    }

    public virtual string format_message() {
        return "[INFO] " + this.body_text;
    }
}

public class PriorityNotification extends Notification {
    public PriorityNotification(string urgent_text) : super(urgent_text) {
    }

    public override string format_message() {
        return "[URGENT] " + super.format_message();
    }
}

public class Main {
    public static int32 main() {
        Notification base_notice = new Notification("System started");
        Notification urgent_notice = new PriorityNotification("Disk threshold reached");
        Console::println(base_notice.format_message());
        Console::println(urgent_notice.format_message());
        return 0;
    }
}
```

Both `base_notice` and `urgent_notice` have static type `Notification`, yet `urgent_notice.format_message()` dispatches through `PriorityNotification`'s vtable slot to execute the overridden implementation.

The anti-pattern below shows four compile-time errors involving `virtual`: applying `virtual` to a `private` method (`E0274`), combining `virtual` with `static` (`E0274`), omitting `override` in a subclass that redeclares a `virtual` base method (`E0207`), and invoking a `virtual` method on `this` inside a destructor (`E0320`).

```solix
// Anti-Pattern: illegal virtual combinations, missing override, and destructor virtual call
package spec.modifiers.virtual_anti_pattern;

public class BaseService {
    private virtual void hidden_hook() { }        // E0274: ConflictingModifierCombination ('private' with 'virtual')
    public static virtual void static_hook() { }    // E0274: ConflictingModifierCombination ('static' with 'virtual')

    public virtual void process() { }

    ~BaseService() {
        this.process();                             // E0320: VirtualCallInDestructorForbidden
    }
}

public class DerivedService extends BaseService {
    public void process() { }                       // E0207: MethodOverrideMismatch (missing 'override' modifier)
}
```

Every error above is caught deterministically during binder hierarchy and type-checking passes before bytecode emission begins.

---

## References

### Uses / Redirects To
- [Modifiers Index](README.md) — Parent overview of all 14 declaration and member modifiers in Solix.
- [Override Modifier](override.md) — Required subclass modifier for replacing an inherited `virtual` method.
- [Abstract Modifier](abstract.md) — Bodyless inheritance contract modifier for `abstract` classes and methods.
- [Final Modifier](final.md) — Seals classes or overridden methods against further inheritance.
- [Parser Errors](../../compilation/diagnostics/parser_errors.md) — Diagnostic reference for `E0117`, `E0130`, `E0172`, `E0173`, `E0185`, and `E0196`–`E0200`.
- [Binder Errors](../../compilation/diagnostics/binder_errors.md) — Diagnostic reference for `E0207`, `E0267`, `E0274`, `E0275`, `E0276`, `E0283`, and `E0320`.
- [Bytecode Quickening](../../runtime/execution/quickening.md) — Runtime monomorphic inline caching transforming `CallVirtual` into `CallVirtualDirect`.
- [Objects & Vtables](../../runtime/execution/objects_and_vtables.md) — Memory layout of class vtables and dynamic slot resolution.

### Used By / Referenced From
- [Modifiers Index](README.md) — Indexes `virtual` under Dynamic Dispatch for instance methods.
- [Method Declaration](../statements/declarations/method.md) — Details `virtual` among allowed class method modifiers.
- [Destructor Declaration](../statements/declarations/destructor.md) — References `E0320` prohibition against calling `virtual` methods on `this` during teardown.
- [Classes & OOP Guide](../../../guide/06_classes_and_oop.md) — Demonstrates inheritance hierarchies and polymorphic dispatch.
