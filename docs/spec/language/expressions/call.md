# Function & Method Call Expression

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/call_normalizer.rs`](../../../../crates/solix-compilation/src/phases/binder/call_normalizer.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), [`crates/solix-runtime/src/vm/fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

A call expression (`callee(arg1, arg2)` or `callee<TypeArg>(arg1)`) invokes a free package function, an instance method on a class or interface receiver, a static method accessed via `::`, a `super` superclass method, a typed function pointer (`Ret(*)(Params)`), or a heap-allocated closure (`Lambda`), returning the callee's result type (`void` or a concrete value). Parsed as `Expression::MethodCall` inside `parse_postfix`, call expressions bind tighter than any unary or binary operator and chain cleanly with `.`, `::`, and `[...]` postfix operations.

Solix designs invocation around explicit static/instance separation, pre-typecheck call normalization, and specialized VM dispatch opcodes so overhead stays minimal for direct calls while still supporting dynamic vtable/itable polymorphism and first-class closures. Prior to Pass 3 type checking, [`call_normalizer.rs`](../../../../crates/solix-compilation/src/phases/binder/call_normalizer.rs) expands omitted trailing arguments using declared default parameter expressions and packs trailing variadic (`...`) arguments into a `TupleCreation` argument; Pass 3 then performs overload resolution, generic type inference or explicit `<TypeArgs>` substitution, literal coercion, and `const`/visibility/destructor guards.

> [!NOTE]
> Constructor invocations (`new ClassName(args)`) use `Expression::NewInstance` rather than `Expression::MethodCall` and are specified in [Object Instantiation](instantiation.md); operator syntax (`+`, `==`, `[]`) lowers to `@op_*` calls documented under [Operator Overloads](../statements/declarations/operator.md).

At bytecode emission and runtime execution, [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) lowers each call form to its tightest VM instruction: `CallDirect` for static functions, free functions, `super` calls, and devirtualized non-null instance calls; `CallVirtual` (later quickened at runtime to `CallVirtualDirect` via `MonomorphicCallSite`) for polymorphic class receivers; `CallInterface` for interface receivers via flat itables; `CallCallable` for function pointers (`Value::FnPtr`) and closures (`BlockTag::Closure`); and `CallExtern` for imported external package functions mangled with content-addressed SHA-256 package hashes.

## Syntax and Lexical Grammar

```ebnf
call_expr         ::= postfix_expr [ generic_arg_list ] "(" [ argument_list ] ")" ;
generic_arg_list  ::= "<" type_annotation { "," type_annotation } ">" ;
argument_list     ::= expression { "," expression } [ "," ] ;
```

In [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_postfix` iteratively extends a `primary_expr` with call, member access (`.` and `::`), indexing (`[...]`), and postfix increment/decrement suffixes. When the cursor encounters `(`, `parse_postfix` reads comma-separated `parse_expression()` arguments (tolerating an optional trailing comma before `)`) and produces `Expression::MethodCall` with an empty `generic_arguments` vector. When the cursor encounters `<`, `parse_postfix` runs `is_generic_call_lookahead()`—scanning nested `<...>` angle brackets containing only valid type-annotation tokens (identifiers, primitives, `.`, `::`, `,`, `[`, `]`, `?`, `tuple`)—and enters generic call parsing **only** if the matching closing `>` is immediately followed by `(`. Consequently, expressions such as `alpha < beta` or `alpha < beta && gamma > (delta)` parse unambiguously as relational comparisons rather than malformed generic argument lists.

Inside a generic call list `callee<Type1, Type2>(args)`, missing the closing `>` emits `E0165` (`ExpectedCloseAngle`), missing `(` emits `E0160` (`ExpectedOpenParen`), and missing `)` emits `E0104` (`ExpectedClosingDelimiter`). Because `MethodCall` is a `postfix_expr`, calls chain seamlessly left-to-right (for example `factory.build<Record>(id).validate()`), whereas calling the result of another call directly (`make_handler()(42)`) parses as a `MethodCall` whose `callee` is itself a `MethodCall` evaluating to a `FunctionPointer` or closure.

## Contextual Rules, Modifiers, and Type Semantics

Call expressions are valid anywhere an expression of the callee's return type is permitted—including standalone [Expression Statements](../statements/expression_statement.md) even when the return type is `void` or when a returned reference is discarded. A call expression is **not** an l-value (`is_lvalue` returns `false`), so assigning to a call result (`fetch_slot() = 1`) fails parsing with `E0106`, and a call expression is **never** a compile-time constant expression (`is_constant_expression` returns `false`), so calls are forbidden in `const` initializers (`E0287`) and `switch` case labels (`E0225`).

Before Pass 3 runs, the [Call Normalizer](../../compilation/pipeline/binder/call_normalization.md) traverses every `MethodCall` bottom-up (`callee` then `arguments`), resolves candidate callables matching the receiver class (walking parent classes/interfaces) and compatible arity (`is_candidate_compatible_with_arity`), and rewrites `arguments` in two ways: for non-variadic targets with omitted trailing parameters that declare defaults, `normalize_arguments_list` clones and appends the default `Expression` AST nodes; for variadic targets (`...`), it drains all trailing arguments from `fixed_count..` and bundles them into a single `Expression::TupleCreation` node.

During Pass 3 in [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), evaluation proceeds strictly left-to-right: `callee` is evaluated first, followed by each expression in `arguments` in source order. Member-access callees enforce strict operator and lifecycle rules before overload resolution:

First, calling a destructor directly (`item.~ClassName()`) is strictly forbidden and immediately emits `E0284` (`DestructorInvocationDirect`), because destructor execution is managed exclusively by [ARC Memory Management](../../runtime/memory/arc.md) when an object's strong reference count hits zero. Second, inside a destructor body (`~ClassName()`), invoking any `virtual` or `override` method on `this` (`this.cleanup()`) emits `E0320` (`VirtualCallInDestructorForbidden`) to prevent virtual dispatch on a partially torn-down instance. Third, [`MemberAccess`](member_access.md) enforces `.` for instance methods (`E0263` `InstanceMethodAccessViaStatic` if invoked with `::`) and `::` for static methods (`E0262` or `E0226` depending on resolution path), while enforcing `private` (`E0208`) and `protected` (`E0209`) visibility boundaries across class hierarchies. Fourth, invoking `super(...)` as a bare call expression inside a method body (outside the constructor header `: super(...)` initializer) triggers `E0218` (`SuperConstructorMustBeFirst`), whereas `super.method(args)` resolves to the superclass method ([`super` Reference](super.md)).

Overload resolution and generic instantiation use `match_method_signature` across the receiver's class hierarchy (walking `parent_symbol` upward until a match succeeds) or interface method table. When explicit `<TypeArgs>` are supplied, their count must match the generic parameter order collected from the signature; when omitted on a generic method, `deduce_template_argument` unifies parameter patterns (`Type::Unresolved`, `Array`, `Tuple`, `Class`, etc.) against `evaluated_arg_types` and requires consistent bindings for every generic parameter occurring in parameter types. Each argument is checked for assignability (`actual_type.is_assignable_to(expected_type)`) or contextual literal narrowing (`is_literal_compatible_with_type`, coercing literal node types in `node_types`). When no overload on a class matches the supplied arguments, Pass 3 emits `E0215` (`NoMatchingOverload`); when invoking an interface method, function pointer, or free function fails arity or parameter checks, Pass 3 emits `E0238` (`ArgumentCountMismatch`) or `E0239` (`ArgumentTypeMismatch`), and invoking a non-callable expression emits `E0222` (`NonCallableType`) or resolves fallback checks cleanly.

> [!IMPORTANT]
> Calls to [`inline`](../modifiers/inline.md) functions and methods undergo AST-level inlining in the [AST Inliner](../../compilation/pipeline/optimizer/ast_inliner.md), whereas `native` methods lower into C-ABI native invocations (`CallSymbol` / `CallNativeDirect`) registered by [Native Registry](../../runtime/execution/native_registry.md).

## Ownership, Lowering, and Runtime Behavior

[`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) lowers `Expression::MethodCall` into register-window call instructions (`Format Call`) encoding `dst`, target identifier/register, `arg_base`, and `arg_count`. Every call allocates a contiguous register window (`allocator.alloc_window`) for its arguments—plus slot `arg_base + 0` for the implicit `this` receiver on instance and `super` calls—evaluates arguments sequentially into `arg_base..arg_base + total_args`, executes the call instruction, emits `OpCode::DecRef` on every argument register (and `this` receiver register) whose expression is a non-borrowed reference temporary (`is_reference_expr && !is_borrowed_reference`), and frees the register window.

Dispatch opcode selection depends on the callee shape and static nullability analysis:

1. **`super.method(args)`:** Passes `this` (register `0`) in `arg_base` and bypasses virtual dispatch completely, emitting `OpCode::CallDirect` (or `OpCode::CallExtern` if inherited from an external package) directly to the superclass's concrete function ID.
2. **Static, package-level, and `::`-qualified calls:** Allocates no `this` slot and emits `OpCode::CallDirect` if resolved inside the current module's `function_ids`, or `OpCode::CallExtern` with a mangled signature (`ExternalSymbolMangler`) if resolved across an external dependency package.
3. **Instance calls (`object.method(args)`):** Checks whether `member_name` refers to a callable-typed instance field (such as a stored `FunctionPointer` or closure field), which loads the field into `r_callee` and emits `OpCode::CallCallable`. Otherwise, it computes the vtable slot or interface itable `(iface_id << 8) | slot` index. If the receiver is not an interface and `is_guaranteed_non_null(object)` holds (for example `this`, `new ...`, or a non-reassigned non-null local) and `direct_method_targets` provides a devirtualized concrete function ID, the emitter devirtualizes the site directly to `OpCode::CallDirect`. Otherwise, it emits `OpCode::CallInterface` for interfaces or `OpCode::CallVirtual` for classes.
4. **Local variables and arbitrary callable expressions:** Emits `OpCode::CallCallable` targeting the register holding a `Value::FnPtr` or `Value::Ref` pointing to a `BlockTag::Closure` on the `VirtualHeap`.

At runtime in [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs), `CallDirect` pushes a `32`-byte [Call Frame](../../runtime/execution/call_frames.md) directly (`TailCallDirect` reuses the active frame for eligible non-reference scalar tail calls). `CallVirtual` dereferences the receiver (trapping with `R0005` `NullReferenceAccess` if `null`), reads its `vtable_id`, indexes `flat_vtables`, and **quickens** monomorphic sites in-place to `OpCode::CallVirtualDirect` backed by `MonomorphicCallSite`; if a polymorphic receiver later arrives with a mismatched `vtable_id`, the VM automatically unquickens the site back to `CallVirtual` with the `0x8000` polymorphic flag set ([Inline Call Quickening](../../runtime/execution/quickening.md)). `CallInterface` looks up `(vtable_id, iface_id, slot)` in `flat_itables`, and `CallCallable` checks for `Value::Null` (`R0005`), executes `Value::FnPtr(func_id)` with zero closure header, or reads the target `lambda_id` and binds `frame.active_closure` for `BlockTag::Closure` objects so the callee can unpack captured variables via `UnpackCaptures`. If a callee returns a reference value (`ReturnValue`) and the call was invoked as a discarded statement, the caller emits `OpCode::DecRef` on `dst` immediately after the call returns.

## Verified Examples and Anti-Patterns

The valid example below demonstrates free-function calls with default parameters, static `::` calls, explicit generic method calls (`<string>`), polymorphic instance method calls, `super.method()` calls, and first-class function-pointer invocation:

```solix
package app.call_demo;

import solix.io.Console;

public class Greeter {
    public virtual string format_message(string user_name, string prefix = "Hello") {
        return prefix + ", " + user_name;
    }

    public static void log_banner(string title_text) {
        Console::println("=== " + title_text + " ===");
    }
}

public class FormalGreeter extends Greeter {
    public override string format_message(string user_name, string prefix = "Welcome") {
        string base_line = super.format_message(user_name, prefix);
        return base_line + "!";
    }
}

public class Main {
    public static int32 apply_twice(int32(*transform_fn)(int32), int32 start_value) {
        return transform_fn(transform_fn(start_value));
    }

    public static ValueType echo_value<ValueType>(ValueType sample_item) {
        return sample_item;
    }

    public static int32 main() {
        Greeter::log_banner("Call Dispatch");

        Greeter active_greeter = new FormalGreeter();
        string greeting_text = active_greeter.format_message("Solix");
        string echoed_text = Main::echo_value<string>(greeting_text);
        Console::println(echoed_text);

        int32(*step_fn)(int32) = (current_val) => current_val + 3;
        return Main::apply_twice(step_fn, 10);
    }
}
```

Here `Greeter::log_banner` uses static `::` dispatch (`CallDirect`), `active_greeter.format_message("Solix")` expands the default parameter `"Welcome"` in `call_normalizer.rs` and dispatches virtually into `FormalGreeter::format_message` (which statically chains via `super.format_message`), `Main::echo_value<string>` instantiates a generic method call, and `transform_fn(...)` invokes a zero-capture `Value::FnPtr` via `OpCode::CallCallable`.

```solix
// Anti-Pattern: illustrates invocation diagnostics and forbidden call forms
package app.call_invalid;

public class ResourceHandle {
    public int32 handle_id;

    public ResourceHandle(int32 initial_id) {
        this.handle_id = initial_id;
    }

    public static int32 global_count() {
        return 1;
    }

    public virtual void release_hook() {
        int32 noop_slot = 0;
    }

    ~ResourceHandle() {
        // E0320 (VirtualCallInDestructorForbidden): cannot dispatch virtual methods on 'this' in ~dtor
        // this.release_hook();
    }
}

public class Main {
    public static int32 add_pair(int32 first_num, int32 second_num) {
        return first_num + second_num;
    }

    public static int32 main() {
        ResourceHandle handle_ref = new ResourceHandle(7);

        // E0284 (DestructorInvocationDirect): destructors run via ARC, never explicit calls
        // handle_ref.~ResourceHandle();

        // E0263 (InstanceMethodAccessViaStatic): instance methods cannot be called via '::'
        // handle_ref::release_hook();

        // E0238 (ArgumentCountMismatch): wrong number of arguments to free/static method
        // int32 bad_sum = Main::add_pair(5);

        // E0239 (ArgumentTypeMismatch): incompatible argument type
        // int32 bad_arg = Main::add_pair(5, "wrong");

        // E0222 (NonCallableType): integer values cannot be invoked
        // int32 scalar_num = 12;
        // scalar_num();

        return ResourceHandle::global_count();
    }
}
```

Each counter-example violates a distinct semantic invariant enforced during Pass 3: `E0320` protects destructor stability, `E0284` prevents manual destructor execution, `E0263` enforces `.` vs `::` separation, `E0238`/`E0239` enforce signature parity, and `E0222` blocks calls on non-callable scalars.

---

## References

### Uses / Redirects To
- [Expressions Index](README.md) — Lists call expressions alongside member access, scope resolution, and callable values.
- [Instance Member Access (`.`)](member_access.md) — Resolves instance method receivers and enforces `.` visibility and static separation rules.
- [Static Scope Resolution (`::`)](scope_resolution.md) — Resolves namespace-qualified and static class method callees.
- [`super` Base Class Reference](super.md) — Governs `super.method(args)` static base-method dispatch and constructor `: super(...)` chaining rules.
- [Function Pointer Expression](function_pointer.md) — Specifies uncaptured `Ret(*)(Params)` callable values invoked via `CallCallable`.
- [Lambda & Closure Expression](lambda.md) — Specifies captured closure objects (`BlockTag::Closure`) and stateless lambdas invoked as callees.
- [Call Normalization](../../compilation/pipeline/binder/call_normalization.md) — Documents default-parameter injection and variadic `TupleCreation` bundling before type checking.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Implements overload resolution, generic type deduction, literal coercion, and `E0215`/`E0238`/`E0239`/`E0284`/`E0320` diagnostics.
- [Inline Call Quickening](../../runtime/execution/quickening.md) — Explains monomorphic `CallVirtual` -> `CallVirtualDirect` quickening and polymorphic fallback.
- [Call Frames](../../runtime/execution/call_frames.md) — Defines the `32`-byte frame and sliding register window layout used by all call opcodes.
- [Runtime Trap Codes](../../runtime/errors/runtime_traps.md) — Documents `R0005` (`NullReferenceAccess`) and `R0007` (`FunctionNotFound`) raised on invalid runtime calls.

### Used By / Referenced From
- [Expressions Index](README.md) — Indexes function and method calls as core postfix invocation expressions.
- [Expression Statement](../statements/expression_statement.md) — Permits discarded call statements and emits `DecRef` when a discarded call returns an owned reference.
- [Method Declaration](../statements/declarations/method.md) — Defines callable targets, default parameters, variadics, and `virtual`/`override`/`static` dispatch modes.
- [Generic Declaration](../statements/declarations/generic.md) — Supplies generic method type parameters resolved at call sites.
