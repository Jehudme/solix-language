# Object Instantiation (`new Class(args)`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/call_normalizer.rs`](../../../../crates/solix-compilation/src/phases/binder/call_normalizer.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), [`crates/solix-runtime/src/vm/fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The object instantiation expression (`new ClassName(arg1, arg2)` or `new GenericClass<ArgType>(arg1)`) allocates a fresh instance of a concrete nominal class on the managed `VirtualHeap`, initializes its `BlockHeader` reference count to `1` and its vtable identity, runs the matching [Constructor Declaration](../statements/declarations/constructor.md), and evaluates to an owned non-null reference of the instantiated class type. Represented in the AST by `Expression::NewInstance`, it parses at primary expression precedence alongside [Array Creation (`new Type[len]`)](array_creation.md).

Solix separates concrete class instantiation from abstract blueprints, interfaces, and unboxed primitives so every heap object enters execution with a complete vtable, valid field storage, and deterministic ARC ownership. Abstract classes and interfaces reject `new` instantiation at compile time (`E0217`), generic instantiations (`new Box<int32>(...)`) trigger on-the-fly monomorphization into specialized `ClassLayout` records, and Plain-Old-Data classes without destructors or GC-traced reference fields automatically optimize their heap tag to `BlockTag::ObjectPod`.

> [!NOTE]
> Allocating a fixed-length array uses `new ElementType[length]` (`Expression::ArrayCreation`), which is governed separately by [Array Creation Expressions](array_creation.md); omitting both `[size]` and `(args)` after `new Type` fails parsing with `E0170`.

Across compilation and VM execution, instantiation coordinates four subsystems. First, `parse_primary` disambiguates `new Type(args)` from `new Type[size]` and `call_normalizer.rs` expands default constructor parameters or bundles variadic arguments. Next, Pass 3 resolves constructor overloads, triggers `GenericBlueprintRegistry::monomorphize_class`, and checks `abstract`/interface restrictions. Finally, [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) emits `OpCode::AllocObject` (or `OpCode::AllocObjectExtern` for external dependencies) followed by `OpCode::CallDirect` or `OpCode::CallExtern` passing the allocated instance as `this`, while marking `Expression::NewInstance` as statically guaranteed non-null for downstream devirtualization.

## Syntax and Lexical Grammar

```ebnf
new_instance_expr ::= "new" type_annotation "(" [ argument_list ] ")" ;
argument_list     ::= expression { "," expression } [ "," ] ;
```

In [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_primary` consumes `TokenKind::KeywordNew` and immediately calls `parse_type_annotation()` to read the target type, supporting simple identifiers (`new Widget()`), `::`-qualified package paths (`new net::Socket()`), and explicit generic arguments (`new Map<string, int32>()`). Notice that using `.` instead of `::` inside the instantiated type path triggers `E0157` (`DotNotAllowedInTypePath`) immediately inside `parse_type_annotation()`.

After parsing `inst_type`, `parse_primary` branches on the next token: `[` selects `Expression::ArrayCreation` (requiring a non-empty length expression or raising `E0108`), an already-parsed array suffix `TypeAnnotation::Array` without a bracketed size records `E0108` (`ArrayAllocationRequiresSize`), `(` parses the comma-separated constructor argument list into `Expression::NewInstance`, and any other token aborts with `E0170` (`ExpectedConstructorCallOrSize`) in [Parser Errors](../../compilation/diagnostics/parser_errors.md). Missing the closing `)` on the argument list emits `E0104` (`ExpectedClosingDelimiter`). Because `NewInstance` is a primary expression, postfix member accesses and method calls chain directly onto newly constructed instances (for example `new Builder().set_limit(10).build()`).

## Contextual Rules, Modifiers, and Type Semantics

Object instantiation is valid inside any executable expression position—including variable initializers, return values, call arguments, array literals, and standalone [Expression Statements](../statements/expression_statement.md) (`is_valid_statement_expression` explicitly permits `Expression::NewInstance` for constructor side effects). However, `Expression::NewInstance` is neither an l-value (`is_lvalue` returns `false`, triggering `E0106` if assigned to) nor a compile-time constant expression (`is_constant_expression` returns `false`, triggering `E0287` `InvalidExpressionInConstantContext` inside `const` declarations and `E0225` inside `switch` case labels).

Class and member modifiers strictly govern which types may be instantiated with `new`:

First, [`abstract`](../modifiers/abstract.md) classes and [interfaces](../statements/declarations/interface.md) cannot be instantiated directly. During Pass 3 in [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), attempting `new` on `Type::Interface` or on a `Type::Class` carrying `Modifier::Abstract` emits `E0217` (`CannotInstantiateAbstractType`). By contrast, `final` classes and standard concrete classes allow `new` instantiation freely, and visibility modifiers on constructors (`private`, `protected`, `internal`, `public`) control which call sites may invoke them.

Second, before Pass 3 checks constructor arguments, [`call_normalizer.rs`](../../../../crates/solix-compilation/src/phases/binder/call_normalizer.rs) looks up constructors matching `class_name` and the supplied argument count, injecting default expressions for omitted optional parameters or bundling trailing variadic arguments into `Expression::TupleCreation`. Pass 3 then resolves `instance_type`, evaluates constructor arguments strictly left-to-right, and matches the argument types against the class's declared `constructor` (`CTOR_SYMBOL`) overloads. If the class declares one or more explicit constructors and none matches the argument count and assignability/literal rules, Pass 3 emits `E0215` (`NoMatchingOverload` for `<ClassName>.constructor`); if the class declares no explicit constructors, zero-argument `new ClassName()` succeeds using the compiler's implicit zero-initialization semantics while passing non-empty arguments triggers `E0215`. Compatible numeric and string-to-`char[]` literals passed as constructor arguments are contextually narrowed and recorded in `node_types`.

Third, instantiating a generic class (`!type_arguments.is_empty()`) invokes `self.blueprint_registry.monomorphize_class` on the fly during Pass 3. The [Monomorphizer](../../compilation/pipeline/optimizer/monomorphizer.md) validates generic argument arity (`E0216` `GenericArityMismatch`), enforces interface type bounds (`E0297` `GenericTypeConstraintViolation`), prevents infinite recursive generic expansions beyond depth `64` (`E0318` `GenericInstantiationDepthExceeded`), and stamps a concrete mangled `ClassLayout` and unique `vtable_id` for that specialization.

> [!IMPORTANT]
> If a subclass constructor chains to a superclass constructor via `: super(args)`, that delegation executes inside the constructor preamble ([`super` Reference](super.md)) immediately after `AllocObject` allocates the combined subclass layout; callers using `new` only invoke the target class's constructor.

## Ownership, Lowering, and Runtime Behavior

Every `new ClassName(...)` expression produces a fresh, **owned** ARC heap reference whose strong reference count starts at `1`. During emission pre-analysis in [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), `is_static_non_null_literal_or_alloc` marks `Expression::NewInstance` as inherently non-null, allowing local variables initialized exclusively from `new` (and never reassigned) to stay in `non_null_locals` so subsequent method calls devirtualize safely to `OpCode::CallDirect`. Likewise, `is_borrowed_reference` returns `false` for `NewInstance`, signaling to assignment, return, and call emitters that the produced register already carries an owned reference count (`rc = 1`) and must **not** receive a redundant `IncRef`, whereas discarding `new ClassName(...)` as a standalone [Expression Statement](../statements/expression_statement.md) immediately emits `OpCode::DecRef` on the temporary register (running `~ClassName()` and freeing the block).

During bytecode generation, `emitter.rs` first resolves the target `ClassLayout` (applying enclosing generic substitutions when `new` appears inside a generic class method). For local module classes (`!layout.is_extern`), it emits `OpCode::AllocObject` (Format A) encoding `layout.vtable_id` and `layout.instance_size_bytes`; for classes imported from external packages (`layout.is_extern` or external dependency), it emits `OpCode::AllocObjectExtern` (Format B) referencing the content-addressed symbol produced by the [External Symbol Mangler](../../compilation/pipeline/emitter/external_mangler.md). Next, it allocates a contiguous register window of size `1 + arguments.len()`, copies the newly allocated object reference (`dst`) into `arg_base + 0` as the implicit `this` pointer, evaluates each constructor argument sequentially into `arg_base + 1 .. arg_base + total_args`, and emits `OpCode::CallDirect` targeting the resolved `constructor` function ID (or `OpCode::CallExtern` for external classes or parameterized fallback constructors). After the constructor returns, the emitter emits `OpCode::DecRef` on every argument register holding a non-borrowed temporary reference (`is_reference_expr && !is_borrowed_reference`) before freeing the register window.

At runtime in [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs), `OpCode::AllocObject` inspects `inst.is_pod()` to choose `BlockTag::ObjectPod` (for plain-old-data classes without reference fields or destructors) or `BlockTag::Object`, calls `alloc_object_trap` on the [Virtual Heap](../../runtime/memory/virtual_heap.md) (raising `R0001` `OutOfMemory` if heap limits are exceeded), zero-initializes the payload bytes, and writes `vtable_id` into the first 4 bytes (`offset 0`). `OpCode::AllocObjectExtern` resolves the external class metadata from the loaded module context (later quickened in hot code to `OpCode::AllocObject` via [Inline Call Quickening](../../runtime/execution/quickening.md)). If the constructor subsequently throws an exception before returning, [Stack Unwinding](../../runtime/memory/unwinding.md) releases the caller's live frame references cleanly through the function's unwinding table.

## Verified Examples and Anti-Patterns

The valid example below demonstrates concrete class instantiation with overloaded constructors and default parameters, generic class monomorphization (`new PairBox<string, int32>`), chained method calls on a temporary `new` instance, and a discarded `new` expression statement:

```solix
package app.instantiation_demo;

import solix.io.Console;

public class PairBox<KeyType, ValueType> {
    public KeyType entry_key;
    public ValueType entry_value;

    public PairBox(KeyType initial_key, ValueType initial_value) {
        this.entry_key = initial_key;
        this.entry_value = initial_value;
    }

    public ValueType read_value() {
        return this.entry_value;
    }
}

public class AuditEvent {
    public string label;

    public AuditEvent(string event_label = "boot") {
        this.label = event_label;
        Console::println("audit: " + this.label);
    }

    ~AuditEvent() {
        Console::println("cleanup: " + this.label);
    }
}

public class Main {
    public static int32 main() {
        new AuditEvent();

        PairBox<string, int32> score_entry = new PairBox<string, int32>("level", 42);
        int32 direct_score = new PairBox<string, int32>("bonus", 8).read_value();

        return score_entry.entry_value + direct_score;
    }
}
```

In `Main::main`, `new AuditEvent()` allocates an `AuditEvent` (`BlockTag::Object` because it defines `~AuditEvent()` and a `string` field), expands the default `"boot"` parameter, executes the constructor, and immediately emits `DecRef` because the expression statement discards the result—triggering `~AuditEvent()` deterministically on the next line. Meanwhile, `new PairBox<string, int32>(...)` stamps a monomorphized layout and invokes its direct constructor.

```solix
// Anti-Pattern: illustrates instantiation diagnostics on abstract, interface, and mismatched calls
package app.instantiation_invalid;

public interface Serializable {
    public string serialize();
}

public abstract class BaseWorker {
    public abstract int32 run_step();
}

public class ConcreteWorker extends BaseWorker {
    public int32 worker_id;

    public ConcreteWorker(int32 initial_id) {
        this.worker_id = initial_id;
    }

    public override int32 run_step() {
        return this.worker_id;
    }
}

public class Main {
    public static int32 main() {
        // E0217 (CannotInstantiateAbstractType): cannot instantiate interface or abstract class
        // Serializable bad_iface = new Serializable();
        // BaseWorker bad_abstract = new BaseWorker();

        // E0215 (NoMatchingOverload): ConcreteWorker requires (int32), not ()
        // ConcreteWorker missing_arg = new ConcreteWorker();

        // E0170 (ExpectedConstructorCallOrSize): missing '(args)' or '[size]' after 'new Type'
        // ConcreteWorker missing_parens = new ConcreteWorker;

        // E0157 (DotNotAllowedInTypePath): qualified instantiated types must use '::'
        // app.instantiation_invalid.ConcreteWorker bad_path = new app.instantiation_invalid.ConcreteWorker(1);

        ConcreteWorker valid_worker = new ConcreteWorker(10);
        return valid_worker.run_step();
    }
}
```

Each counter-example triggers an exact compiler rejection: `E0217` blocks abstract/interface allocation, `E0215` catches mismatched constructor arguments, `E0170` catches missing `()` or `[]` delimiters after `new`, and `E0157` catches dot separators inside type paths.

---

## References

### Uses / Redirects To
- [Expressions Index](README.md) — Lists object instantiation alongside array creation and method invocation expressions.
- [Array Creation Expression (`new Type[len]`)](array_creation.md) — Documents bracketed array allocation syntax parsed under the same `new` keyword.
- [Class Declaration](../statements/declarations/class.md) — Specifies concrete, `abstract`, and `final` class rules governing `new` eligibility.
- [Constructor Declaration](../statements/declarations/constructor.md) — Defines constructor overloads, default/variadic parameters, and `: super(...)` chaining executed by `new`.
- [Interface Declaration](../statements/declarations/interface.md) — Specifies interface contracts that reject `new` instantiation (`E0217`).
- [Generic Declaration](../statements/declarations/generic.md) — Defines type parameters and interface bounds checked during generic instantiation (`E0216`, `E0297`).
- [Call Normalization](../../compilation/pipeline/binder/call_normalization.md) — Expands default constructor arguments and variadic packs before Pass 3 checking.
- [Monomorphizer](../../compilation/pipeline/optimizer/monomorphizer.md) — Stamps concrete `ClassLayout` and vtable entries for generic `new Class<Type>(...)` expressions (`E0318`).
- [Memory Object Layout](../../runtime/memory/object_layout.md) — Defines `BlockHeader`, `BlockTag::Object`, and `BlockTag::ObjectPod` layouts allocated by `AllocObject`.
- [Virtual Heap](../../runtime/memory/virtual_heap.md) — Governs heap allocation and `R0001` (`OutOfMemory`) traps during `AllocObject`.

### Used By / Referenced From
- [Expressions Index](README.md) — Indexes `new Class(args)` instantiation among primary value-producing expressions.
- [Expression Statement](../statements/expression_statement.md) — Permits discarded `new Class(args)` statements with immediate temporary `DecRef` cleanup.
- [Function & Method Call Expression](call.md) — Contrasts `Expression::MethodCall` against `Expression::NewInstance` constructor dispatch.
- [Variables & Types Guide](../../../guide/04_variables_and_types.md) — Introduces `new` object creation to Solix developers.
