# Primitive Type: `void`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `void` primitive is Solix's unit return type (`Type::Primitive(PrimitiveKind::Void)`), signifying that a function, class method, interface method, lambda, or function pointer produces no return value upon completion. Unlike value primitives such as `bool` or `int32` that inhabit `1` to `8` bytes of storage and carry concrete runtime payloads, `void` has a byte width of `0` (`PrimitiveKind::Void.byte_size() == 0`) and cannot be instantiated, stored in variables, passed as an argument, or held in fields.

Solix enforces this separation strictly across parsing and semantic analysis so `void` never leaks into value-bearing contexts. While [`tokens.rs`](../../../../crates/solix-common/src/tokens.rs) registers `"void"` as `TokenKind::PrimitiveVoid` and [`parse_type_annotation`](../../../../crates/solix-compilation/src/phases/parser/parser.rs) accepts it inside type annotation positions (including callable signatures such as `void(*)(int32)`), Pass 2 in [`pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs) and Pass 3 in [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs) reject `void` on any field, parameter, or local variable declaration with `E0254` (`VoidTypeNotAllowedHere`).

> [!IMPORTANT]
> Constructors (`ClassName(...)`) and destructors (`~ClassName()`) must omit any return type altogether, including `void`. Writing `void Main()` on a constructor is rejected during parsing with `E0134` (`ConstructorReturnType`), and destructors reject any return type or parameters (`E0130`–`E0132`).

During control-flow and bytecode lowering, `void` callables exempt the method body from non-void definite-return enforcement (`E0212` `MissingReturn`), permit bare `return;` statements without an expression, reject value-carrying `return expr;` statements with `E0213` (`ReturnTypeMismatch`), and emit `OpCode::Return` at both explicit early exits and implicit fall-through completion at the end of a block.

## Syntax and Lexical Grammar

```ebnf
void_type_spec   ::= "void" ;
void_method_decl ::= { modifier } "void" identifier "(" [ param_list ] ")" ( block | ";" ) ;
void_fn_ptr_type ::= "void" "(*)" "(" [ type_list ] ")" ;
bare_return_stmt ::= "return" ";" ;
```

In [`tokens.rs`](../../../../crates/solix-common/src/tokens.rs), `"void"` is a reserved keyword (`TokenKind::PrimitiveVoid`), preventing its use as an identifier. Because `parse_type_annotation()` parses `TokenKind::PrimitiveVoid` as `TypeAnnotation::Primitive { kind: TokenKind::PrimitiveVoid }` before checking for trailing `(*)` function-pointer suffixes or `[]` brackets, the syntactic grammar treats `void` identically to other base types during parsing so semantic passes can emit targeted context diagnostics (`E0254`) rather than opaque syntax errors.

In `return` statement parsing, [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs) checks whether `;` immediately follows `return`; if so, it constructs `Statement::Return { value: None }`, which Pass 3 evaluates as returning `Type::Primitive(PrimitiveKind::Void)`. Inside expression statements, invoking a `void` method or function (such as `Console::println("ok");`) is permitted, whereas non-call pure expressions trigger `E0324` (`InvalidExpressionStatement`).

> [!NOTE]
> Even `public static void main()` is valid only for procedural helpers; an executable program's `Main::main` entry point requires `int32` or `void` return semantics governed by entry-point signature checks (`E0243` `MainMethodSignatureInvalid`) in [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md).

## Contextual Rules, Modifiers, and Type Semantics

`void` is permitted strictly in callable return positions: free package functions, class instance and static methods, interface method declarations, `extern` and `native` FFI function signatures, function-pointer return types (`void(*)(string)`), and lambda bodies whose inferred return type is empty (`Block` without trailing result expression or bare `return;`). Every value-storage declaration rejects `void` with `E0254` (`VoidTypeNotAllowedHere`): standalone package fields, class fields (`pass2_type_hierarchy.rs`), formal parameters on free functions, methods, interface methods, and operators (`pass2_type_hierarchy.rs`), formal parameters on lambdas (`pass3_type_checking.rs`), and local variable declarations (`pass3_type_checking.rs`).

Modifier interactions on `void` callables follow standard callable rules in [`method.md`](../statements/declarations/method.md) and the [Modifiers Index](../modifiers/README.md). A `void` method may combine visibility (`public`, `protected`, `private`, `internal`), dispatch (`virtual`, `override`, `abstract`, `final`), linkage (`static`, `inline`, `extern`, `native`), and generic type parameters (`public static <ItemType> void log_item(ItemType item)`). However, `void` cannot carry storage modifiers such as [`const`](../modifiers/const.md) or [`weak`](../modifiers/weak.md) because `void` cannot declare variables or fields (`E0254` / `E0275`).

Type compatibility rules in [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs) treat `void` as completely isolated from every value and reference type. `Type::Primitive(PrimitiveKind::Void).is_reference_type()` returns `false`, `is_numeric()` returns `false`, `is_widening_convertible_to()` returns `false` for any target other than `void`, and `Type::Null` is never assignable to `void`. Consequently, attempting `return 0;` inside a `void` function or `return;` inside an `int32` function raises `E0213` (`ReturnTypeMismatch`), and attempting to assign the result of a `void` function call into a variable (`int32 result = do_work();`) raises `E0203` (`TypeMismatch`).

In [`Type::FunctionPointer`](../expressions/function_pointer.md) assignability (`types.rs`), return types check covariance (`source_ret.is_assignable_to(target_ret)`), which means a `void(*)(int32)` slot accepts only a `void`-returning callable with compatible parameters—non-`void` callables cannot silently discard their return type through a `void(*)(...)` function pointer because `int32` is not assignable to `void`. Furthermore, `Type::Void` cannot be thrown (`E0316` `ThrowTypeNotException`), cannot be tested with `instanceof` (`E0270` `InvalidTypeForInstanceOf`), and cannot index or construct arrays.

## Ownership, Lowering, and Runtime Behavior

Because `void` carries `0` bytes (`PrimitiveKind::Void.byte_size() == 0`) and has no runtime instances, it participates in zero ARC retain/release operations (`IncRef`/`DecRef`) and occupies zero stack or heap layout space. In [`pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), field type tag `0` denotes `Void` (used only as an internal sentinel), while callable functions returning `void` perform normal argument-register cleanup and local-scope `DecRef` emission prior to returning.

During [control-flow bytecode emission](../../compilation/pipeline/emitter/control_flow.md), a bare `return;` statement emits `OpCode::Return` (`0`-operand return instruction), whereas value-returning functions emit `OpCode::ReturnValue`. In addition, the function emitter in [`pipeline.rs`](../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs) inspects the trailing instruction of every compiled function, lambda, constructor, and destructor; if a `void` callable does not already end with `OpCode::Return` or `OpCode::ReturnValue`, the emitter appends a synthesized `OpCode::Return` at the end of the function body so execution never falls off the end of an instruction stream.

In the [Virtual Machine Interpreter](../../runtime/execution/interpreter.md), executing `OpCode::Return` pops the active `CallFrame` and restores the caller's frame without writing a computed result into a caller destination register (`Value::Null` is used by native/builtin `void` helpers such as `builtin_print` and `builtin_println` in [`builtins.rs`](../../../../crates/solix-runtime/src/native/builtins.rs) to satisfy the Rust `Result<Value, RuntimeError>` native ABI signature while the caller ignores the register). Unwinding across `void` frames during exceptions behaves identically to value-returning frames: local ARC references held in registers are released by exception cleanup handlers before returning control to matching `catch` or `finally` blocks.

## Verified Examples and Anti-Patterns

The valid example below demonstrates `void` instance and static methods, bare early `return;`, `void(*)(string)` function pointer callbacks, and `extern` / `native` `void` declarations alongside a standard `int32 main()` entry point.

```solix
package app.prim_void;

import solix.io.Console;

public class Main {
    private int32 step_counter;

    public Main() {
        this.step_counter = 0;
    }

    public void record_if_positive(int32 delta) {
        if (delta <= 0) {
            return;
        }
        this.step_counter += delta;
    }

    public static void dispatch_callback(void(*handler)(string), string message) {
        handler(message);
    }

    public static void print_notice(string notice_text) {
        Console::println(notice_text);
    }

    public static int32 main() {
        Main tracker = new Main();
        tracker.record_if_positive(-5);
        tracker.record_if_positive(10);
        Main::dispatch_callback(Main::print_notice, "void callback completed");
        return 0;
    }
}
```

Attempting to declare a `void` local variable, `void` field, `void` parameter, return a value from a `void` method, or attach `void` to a constructor triggers compile-time errors across parsing and semantic binding.

```solix
// Anti-Pattern: void variable, void field, void parameter, and constructor return type
package app.prim_void_invalid;

public class BrokenVoid {
    private void invalid_field;         // E0254: VoidTypeNotAllowedHere

    public void BrokenVoid() {          // E0134: ConstructorReturnType
    }

    public static void reject_param(void unused_arg) { // E0254: VoidTypeNotAllowedHere
        return 42;                      // E0213: ReturnTypeMismatch (expected 'void', found 'int32')
    }

    public static int32 main() {
        void empty_slot = null;         // E0254: VoidTypeNotAllowedHere
        return 0;
    }
}
```

Pass 2 reports `E0254` on `invalid_field` and `reject_param`'s parameter, the parser reports `E0134` on the constructor signature, and Pass 3 reports `E0213` on `return 42;` and `E0254` on `empty_slot`.

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Indexes `void` as the sole 0-byte non-instantiable primitive type.
- [Static Type System](../types.md) — Contrasts `void` unit return semantics with value and reference types.
- [Method Declaration](../statements/declarations/method.md) — Documents callable return types and modifier interactions.
- [Constructor Declaration](../statements/declarations/constructor.md) — Explains why constructors forbid `void` return types (`E0134`).
- [Return Statement](../statements/control_flow/return.md) — Specifies bare `return;` semantics and `E0213` validation.
- [Function Pointer Expression](../expressions/function_pointer.md) — Details `void(*)(...)` callable type signatures.
- [Binder Errors](../../compilation/diagnostics/binder_errors.md) — Catalogs `E0254` (`VoidTypeNotAllowedHere`) and `E0213` (`ReturnTypeMismatch`).
- [Control Flow Emission](../../compilation/pipeline/emitter/control_flow.md) — Covers `OpCode::Return` emission and trailing return synthesis.

### Used By / Referenced From
- [Primitives Index](README.md) — Summarizes `void` alongside all built-in primitive types.
- [Static Type System](../types.md) — References `void` in the primitive type hierarchy.
- [Literal Expression](../expressions/literal.md) — Notes that `void` has no literal form and cannot be instantiated.
- [Method Declaration](../statements/declarations/method.md) — Uses `void` as the return type for side-effecting methods.
- [Return Statement](../statements/control_flow/return.md) — Relies on `void` to validate expressionless `return;` statements.
