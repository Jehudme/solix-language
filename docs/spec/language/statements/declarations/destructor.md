# Destructor Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/pipeline.rs`](../../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs), [`crates/solix-runtime/src/vm/engine.rs`](../../../../../crates/solix-runtime/src/vm/engine.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Destructor declarations define deterministic Resource Acquisition Is Initialization (RAII) cleanup hooks executed automatically by the Solix virtual machine when a heap-allocated class instance's strong Automatic Reference Counting (ARC) reference count reaches zero. Modeled by `DestructorDeclaration` in [`declarations.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs), a destructor is declared as `~ClassName() { ... }` inside a class body, accepting zero parameters and zero modifiers, and executing immediately on scope exit, variable reassignment, explicit `null` assignment, or exception unwinding.

Solix enforces strict structural and behavioral invariants on destructors so object teardown remains deterministic, non-ambiguous, and immune to half-torn-down virtual dispatch hazards. Forbidding visibility or dispatch modifiers (`E0130`), prohibiting formal parameters (`E0132`), limiting each class to at most one destructor (`E0129`), and prohibiting direct user calls (`E0284`) guarantee that destruction occurs solely through runtime ownership release. Likewise, forbidding `virtual` or `override` method calls through `this` inside a destructor (`E0320`) prevents calling into subclass overrides whose derived state may already have been destroyed during derived-to-base teardown.

> [!IMPORTANT]
> Destructors are invoked synchronously on the thread whose `DecRef` (or cycle-collector sweep) drops the instance's strong reference count to zero; see [ARC Memory Model](../../../runtime/memory/arc.md) and [Exception Unwinding](../../../runtime/memory/unwinding.md) for runtime scheduling and re-entrancy guards.

Across compilation and runtime, `ParserState::parse_destructor_declaration` validates syntax and enclosing-class naming (`E0131`), Pass 2 registers `DTOR_SYMBOL` (`"@dtor"`) in the class symbol table, Pass 3 enforces destructor-body safety (`E0284`, `E0320`, `E0211`), [`pipeline.rs`](../../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs) lowers destructors into `<Class>::@dtor` functions that automatically chain to ancestor destructors and resolve inherited `CompiledClass::destructor_id` entries, and [`vm/engine.rs`](../../../../../crates/solix-runtime/src/vm/engine.rs) runs the destructor under an `active_destructors` re-entrancy guard before releasing child reference fields and freeing the heap block.

## Syntax and Lexical Grammar

```ebnf
dtor_decl ::= "~" ClassIdent "(" ")" ( block | ";" ) ;
```

In [`parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_class_member` enters `parse_destructor_declaration` whenever `TokenKind::OperatorBitwiseNot` (`~`) begins a member after leading modifiers are parsed. The parser advances past `~`, consumes the destructor identifier via `consume_identifier()`, and requires `(` via `TokenKind::PunctuationOpenParen` (`E0160` `ExpectedOpenParen` if missing). If any token appears before `)`, `parse_destructor_declaration` emits `E0132` (`DestructorParameters`) and skips tokens up to `)` so parsing can continue cleanly. The body is parsed either via `parse_block()` (`{ ... }`) or a trailing `;` for bodyless signatures.

Immediately after `parse_destructor_declaration` returns inside `parse_class_member`, the parser validates four structural constraints. First, if any modifier preceded `~`, `validate_modifiers` against an empty allowlist emits `E0130` (`InvalidDestructorModifier`). Second, `self.destructors_in_class` increments and emits `E0129` (`MultipleDestructorsInClass`) if greater than one. Third, the identifier lexeme must match `self.enclosing_class_name` identically, emitting `E0131` (`DestructorNameMismatch`) otherwise. Fourth, appearing inside an `interface` emits `E0125` (`InterfaceDestructor`), and appearing at file top level outside a class emits `E0119` (`ConstructorOutsideClass`).

## Contextual Rules, Modifiers, and Type Semantics

Destructors are permitted strictly as direct members of a `class` declaration (`ClassMember::Destructor`). Unlike constructors or methods, destructors accept **zero modifiers**: attaching `public`, `private`, `protected`, `internal`, `static`, `virtual`, `override`, `abstract`, `final`, `inline`, `native`, `const`, `weak`, or `extern` causes `E0130` (`InvalidDestructorModifier`) during parsing (and Pass 2 never exposes visibility controls because only the runtime ARC engine invokes `@dtor`). Similarly, interfaces cannot declare destructors (`E0125`), and generic classes inherit their class-level type parameters inside the destructor body during monomorphization without declaring separate destructor type parameters.

During Pass 2 in [`pass2_type_hierarchy.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), each destructor is inserted into `SymbolTable` under `DTOR_SYMBOL` (`"@dtor"`) with `symbol_type` set to `void` and `is_static` set to `false`. Destructors are excluded from `ClassLayout::vtable_methods`; instead, each `CompiledClass` records an optional `destructor_id: Option<u32>` pointing to its effective destructor function. Crucially, when a subclass omits its own `~SubClass()` declaration, `resolve_inherited_destructor_id` in [`pipeline.rs`](../../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs) walks `base_vtable_id` links up the inheritance hierarchy so the subclass's `CompiledClass::destructor_id` resolves to the nearest ancestor's destructor.

During Pass 3 in [`pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), `visit_destructor_declaration` sets `current_method_return_type` to `void`, `is_static_method` to `false`, and `is_inside_destructor` to `true` while checking body statements. Inside any expression context, calling a destructor directly—any call whose member identifier begins with `~`, such as `handle.~FileHandle()`—immediately triggers `E0284` (`DestructorInvocationDirect`), because destruction is exclusively managed by ARC reference counting. Within the destructor body itself, invoking a method on `this` whose target symbol carries `Modifier::Virtual` or `Modifier::Override` emits `E0320` (`VirtualCallInDestructorForbidden`), preventing dynamic dispatch against partially torn-down derived state while still allowing non-virtual instance methods, static methods, and field accesses on `this`. Finally, `visit_return_statement` permits a bare `return;` to exit the destructor early, whereas `return <expr>;` emits `E0211` (`ReturnOutsideFunction`).

> [!WARNING]
> Calling `this.virtual_helper()` inside `~ClassName()` always fails compilation with `E0320`, even when `~ClassName()` is declared on the base class itself; keep cleanup helpers non-virtual (`private` or non-`virtual` instance methods) or manipulate fields directly.

## Ownership, Lowering, and Runtime Behavior

In [`pipeline.rs`](../../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs), `compile_destructor` compiles each explicit destructor into a `CompiledFunction` named `<Class>::@dtor` with `param_count = 1` (`r0` bound to `this`) and `is_public = false`. After emitting the user-written body statements, `compile_destructor` inspects the enclosing class's `base_vtable_id` chain via `resolve_destructor_id_by_name`: if any ancestor class defines a destructor, the emitter appends a `CallDirect` passing `this` (`r0`) to that nearest ancestor's `@dtor`, which in turn chains to its own ancestor, guaranteeing strict derived-to-base destruction order (`~Child()` -> `~Parent()` -> `~Grandparent()`). Finally, `emit_return_arc_cleanup(None)` and `OpCode::Return` release any local reference variables created inside the destructor frame. Notice that classes lacking both reference fields and a resolved `destructor_id` are marked plain-old-data (`FLAG_POD` on `AllocObject` / `BlockTag::ObjectPod`), bypassing destructor lookup and field-scanning on deallocation.

At runtime in [`vm/engine.rs`](../../../../../crates/solix-runtime/src/vm/engine.rs), dropping an object reference via `DecRef` (whether from `null` assignment, variable reassignment, block exit cleanup, `return`, array element overwrite, or `throw` stack unwinding) pushes the object's heap address onto the release worklist once its strong `ref_count` reaches zero. When `class_item.destructor_id` is `Some(destructor_id)`, the VM inserts `current_addr` into `self.active_destructors` before pushing a synchronous call frame (`push_frame(destructor_id, 0, &[Value::Ref(current_addr)])`) and executing `run_loop(target_depth)` to completion. Keeping `current_addr` in `active_destructors` prevents re-entrant destruction if operations inside `~ClassName()` temporarily retain and release `this` or if the [Cycle Collector](../../../runtime/memory/cycle_collector.md) sweeps cyclic object graphs. Once the destructor finishes, the VM iterates `class_item.reference_field_offsets` to enqueue non-null child references onto the release worklist, frees `current_addr` in the [Virtual Heap](../../../runtime/memory/virtual_heap.md), and removes `current_addr` from `active_destructors`. If a destructor throws an unhandled runtime error or exception during execution, `active_destructors` is cleaned up and the error propagates out of the release loop.

## Verified Examples and Anti-Patterns

The valid example below shows a base resource and derived resource with deterministic destructor chaining (`DerivedResource` runs before `BaseResource`), alongside scope-exit and exception-unwinding RAII guarantees.

```solix
package app.destructors_demo;

import solix.io.Console;

public class ResourceException {
    public string detail;

    public ResourceException(string detail) {
        this.detail = detail;
    }
}

public class BaseResource {
    public static int32 cleanup_trace = 0;
    public int32 handle_id;

    public BaseResource(int32 handle_id) {
        this.handle_id = handle_id;
    }

    ~BaseResource() {
        BaseResource::cleanup_trace = BaseResource::cleanup_trace * 10 + 1;
    }
}

public class ScopedStream extends BaseResource {
    public ScopedStream(int32 handle_id) : super(handle_id) {}

    ~ScopedStream() {
        BaseResource::cleanup_trace = BaseResource::cleanup_trace * 10 + 2;
    }
}

public class Main {
    public static int32 main() {
        BaseResource::cleanup_trace = 0;
        {
            ScopedStream stream_guard = new ScopedStream(42);
            Console::println("ScopedStream acquired");
        }
        try {
            ScopedStream unwind_guard = new ScopedStream(99);
            throw new ResourceException("simulated failure");
        } catch (ResourceException caught_err) {
            Console::println(caught_err.detail);
        }
        if (BaseResource::cleanup_trace == 2121) {
            return 0;
        }
        return 1;
    }
}
```

The anti-pattern below demonstrates invalid destructor declarations and invocations: attaching modifiers (`E0130`), mismatching the enclosing class identifier (`E0131`), declaring parameters (`E0132`), declaring a second destructor in the same class (`E0129`), returning a value (`E0211`), invoking a `virtual` method on `this` (`E0320`), and calling a destructor explicitly (`E0284`).

```solix
// Anti-Pattern: modifiers, wrong name, parameters, duplicates, return values, virtual calls, direct dtor call
package app.destructors_invalid;

public class GuardedHandle {
    public virtual void flush_buffer() {}

    // public ~GuardedHandle() {}                     // E0130: InvalidDestructorModifier
    // ~OtherHandle() {}                              // E0131: DestructorNameMismatch
    // ~GuardedHandle(int32 timeout_ms) {}            // E0132: DestructorParameters

    ~GuardedHandle() {
        // this.flush_buffer();                       // E0320: VirtualCallInDestructorForbidden
        // return 1;                                  // E0211: ReturnOutsideFunction
    }

    // ~GuardedHandle() {}                            // E0129: MultipleDestructorsInClass
}

public class Main {
    public static int32 main() {
        GuardedHandle active_handle = new GuardedHandle();
        // active_handle.~GuardedHandle();            // E0284: DestructorInvocationDirect
        active_handle = null;
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Lists destructors among Solix's class-member declaration forms.
- [Static Type System](../../types.md) — Explains `void` classification and ARC reference types cleaned up during teardown.
- [Class Declaration](class.md) — Specifies enclosing class layout, inheritance chains, and `FLAG_POD` eligibility.
- [ARC Memory Model](../../../runtime/memory/arc.md) — Details `IncRef`/`DecRef` execution and immediate zero-refcount destructor dispatch.
- [Cycle Collector](../../../runtime/memory/cycle_collector.md) — Explains trial-decrement cycle sweeping and safe destructor sequencing for cyclic graphs.
- [Exception Unwinding](../../../runtime/memory/unwinding.md) — Details deterministic RAII destructor execution when `throw` unwinds call frames.
- [Binder Errors](../../../compilation/diagnostics/binder_errors.md) — Documents semantic diagnostics `E0211`, `E0284`, and `E0320`.
- [Parser Errors](../../../compilation/diagnostics/parser_errors.md) — Documents syntax diagnostics `E0125`, `E0129`, `E0130`, `E0131`, and `E0132`.

### Used By / Referenced From
- [Declarations Index](README.md) — Indexes destructor declarations within the language declaration taxonomy.
- [Statements Index](../README.md) — Places declarations in Solix's top-level statement hierarchy.
- [Class Declaration](class.md) — Embeds `ClassMember::Destructor` and registers `CompiledClass::destructor_id`.
- [ARC Memory Model](../../../runtime/memory/arc.md) — Triggers `~ClassName()` hooks deterministically whenever strong `ref_count == 0`.
