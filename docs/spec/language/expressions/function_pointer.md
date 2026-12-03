# Function Pointer Type & Reference (`RetType(*)(ParamTypes)`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/types.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/types.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), [`crates/solix-runtime/src/vm/fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

A function pointer in Solix is a strongly-typed, first-class callable type written in C-inspired signature notation `RetType(*)(ParamType1, ParamType2)` and represented semantically as `Type::FunctionPointer { return_type, parameter_types }` in [`types.rs`](../../../../crates/solix-common/src/types.rs). It serves as the unified callable contract across the entire language: variables, parameters, class fields, array elements, and return types declared with a function-pointer signature can hold either a zero-allocation named function reference (`Owner::static_method` or `free_function`), a stateless [Lambda](lambda.md) (`Value::FnPtr`), a heap-allocated stateful closure (`BlockTag::Closure`), or `null`.

At the syntactic layer, [`parse_type_annotation`](../../../../crates/solix-compilation/src/phases/parser/parser.rs) parses `RetType(*)(ParamTypes)` into `TypeAnnotation::FunctionPointer` anywhere a type annotation is valid, including variable declarations (`int32(*)(int32) callback`), parameter declarations (`bool(*)(string) predicate`), type aliases, generic type arguments (`List<int32(*)(int32)>`), and arrays of function pointers (`int32(*)(int32)[]`). When a free function identifier or `ClassName::static_method` expression appears without trailing `()` call parentheses, Pass 3 in [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs) preserves its `Type::FunctionPointer` symbol type and validates structural assignability with covariant return types and contravariant parameter types.

> [!IMPORTANT]
> Only free functions and [`static`](../modifiers/static.md) class methods may be referenced as uncaptured function pointers (`ClassName::static_method`); referencing an instance method via `ClassName::instance_method` fails semantic binding with `E0263` (`InstanceMethodAccessViaStatic`), while referencing a non-callable or uninvoked function identifier as a standalone statement fails with `E0324` (`InvalidExpressionStatement`).

During bytecode lowering in [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), referencing a named function or static method emits `OpCode::PackClosure(dst, func_id, 0, 0)`, which materializes an allocation-free `Value::FnPtr(func_id)` at runtime. Invoking any variable, field, or expression of `Type::FunctionPointer` emits `OpCode::CallCallable`, dispatching uniformly across `Value::FnPtr`, `BlockTag::Closure` heap objects, and `Value::Null` (`R0005` `NullReferenceAccess`) inside [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs).

## Syntax and Lexical Grammar

Function pointers combine a `TypeAnnotation::FunctionPointer` type signature syntax with standard identifier or static scope-resolution expressions (`Owner::member`) as value producers.

```ebnf
fn_ptr_type      ::= base_type "(*)" "(" [ type_list ] ")" { "[]" } ;
fn_ptr_value     ::= identifier
                   | qualified_path "::" identifier
                   | lambda_expr ;
```

In [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_type_annotation()` parses `base_type` (the return type, including `void`, primitives, `::`-qualified class/enum/interface names, generics, or tuples) and then checks whether the next two tokens are `(` followed immediately by `*`. When present, it consumes `(` and `*`, requires an immediate closing `)` (`E0176` `MalformedFunctionPointerType` if missing), requires an opening `(` (`E0176` if missing), parses zero or more comma-separated parameter `type_annotation` entries, and consumes the closing `)` (`E0104` `ExpectedClosingDelimiter`). Any subsequent `[]` array brackets wrap the entire `TypeAnnotation::FunctionPointer` into `TypeAnnotation::Array` (making `int32(*)(int32)[]` an array of function pointers).

Because Solix parses the full type annotation strictly before the declared identifier in variable, field, and parameter declarations, the declared variable or parameter name always follows the complete signature—for example `int32(*)(int32, int32) callback` or `int32(*)(int32)[] pipeline`. Placing an identifier inside the `(*)` declarator (`int32(*callback)(int32)`) fails parsing immediately with `E0176` (`MalformedFunctionPointerType`), and inserting `.` inside any type segment triggers `E0157` (`DotNotAllowedInTypePath`) in [Parser Errors](../../compilation/diagnostics/parser_errors.md).

> [!TIP]
> Because `base_type` in `parse_type_annotation()` precedes `(*)` without parenthesized return grouping, declare a type [`alias`](../statements/declarations/alias.md) (such as `alias IntMapper = int32(*)(int32);`) whenever a function pointer needs to return another function pointer (`IntMapper(*)(int32)`).

## Contextual Rules, Modifiers, and Type Semantics

Semantically, `Type::FunctionPointer` is classified as a nullable reference type (`Type::is_reference_type() == true` and `Type::is_gc_managed_reference_type() == true` in [`types.rs`](../../../../crates/solix-common/src/types.rs)). Consequently, `null` is assignable to any function-pointer variable, field, or parameter (`int32(*)(int32) handler = null;`), `default(int32(*)(int32))` yields `null`, and function-pointer values can be compared against `null` (`handler == null`, `handler != null`) or matched against `case null:` in [`switch`](../statements/control_flow/switch.md) statements.

Assignability between two `Type::FunctionPointer` types in `Type::is_assignable_to()` requires equal parameter counts (`source_params.len() == target_params.len()`), **covariant** return types (`source_ret.is_assignable_to(target_ret)`), and **contravariant** parameter types (`target_param.is_assignable_to(source_param)`). For example, a function taking `BaseClass` and returning `DerivedClass` is assignable to a callback typed `BaseClass(*)(DerivedClass)`, whereas mismatched arities or incompatible parameter/return types fail Pass 3 with `E0203` (`TypeMismatch`) or `E0239` (`ArgumentTypeMismatch`).

In [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), referencing a static class method via `ClassName::method_name` or a free function via `func_name` resolves `symbol_entry.symbol_type` to `Type::FunctionPointer`. Referencing an instance method through `::` (`ClassName::instance_method`) triggers `E0263` (`InstanceMethodAccessViaStatic`), while referencing a static field via `.` triggers `E0226` (`StaticAccessViaDot`). Leaving an uninvoked function identifier or `ClassName::static_method` as a standalone expression statement (`MathHelper::double_value;`) is caught by `is_valid_statement_expression()` with `E0324` (`InvalidExpressionStatement`) plus a diagnostic hint suggesting `()` invocation. Notice also that function pointers are excluded from `is_constant_expression()`, so function-pointer values cannot initialize [`const`](../modifiers/const.md) declarations (`E0287` `InvalidExpressionInConstantContext`), and class fields of function-pointer type are valid with visibility or `static` modifiers (with [`weak`](../modifiers/weak.md) permitted syntactically because `is_reference_type()` is `true`, though uncaptured `Value::FnPtr` values are immortal function indices).

Invoking a `Type::FunctionPointer` value via `callback(arg1, arg2)` checks exact argument count (`E0238` `ArgumentCountMismatch`), evaluates arguments left-to-right, coerces compatible numeric/string literals, and checks argument assignability (`E0239` `ArgumentTypeMismatch`) in [Binder Errors](../../compilation/diagnostics/binder_errors.md).

## Ownership, Lowering, and Runtime Behavior

In [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), when an `Expression::Identifier` or `Expression::MemberAccess` resolves to a compiled function ID in `function_ids` (and is not shadowed by a local variable of the same name), the emitter emits `OpCode::PackClosure(dst, func_id as u16, 0, 0)`. Because `is_borrowed_reference()` returns `false` for identifiers and member accesses that resolve to `function_ids`, the resulting register behaves uniformly alongside zero-capture lambdas. If the resolved `Type::FunctionPointer` symbol cannot be found in `function_ids`, emission fails with `EmissionError::SymbolNotFound` (`E0306` in [Emission Errors](../../compilation/diagnostics/emission_errors.md)).

When a function-pointer variable, field (`holder.callback(arg)`), local (`callback(arg)`), or general expression (`callbacks[index](arg)`) is invoked, the emitter evaluates the callee into `r_callee`, evaluates arguments left-to-right into a contiguous register window `arg_base..arg_base + arg_count`, emits `OpCode::CallCallable(dst, r_callee, arg_base, arg_count)`, and inserts `OpCode::DecRef` for any non-borrowed reference arguments afterward. Because `Type::FunctionPointer::is_gc_managed_reference_type()` returns `true`, class fields storing function pointers are included in `ClassLayout::reference_field_offsets` (`8`-byte slots) so stateful closures assigned to function-pointer fields are retained and released deterministically by [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md) and traced by the [Cycle Collector](../../runtime/memory/cycle_collector.md), while uncaptured `Value::FnPtr` values are ignored safely by `IncRef`/`DecRef` fast paths (which only act on `Value::Ref`).

> [!WARNING]
> Invoking a `null` function-pointer variable or field via `OpCode::CallCallable` traps at runtime with `R0005` (`NullReferenceAccess`) in [Runtime Traps](../../runtime/errors/runtime_traps.md). Always check `callback != null` before calling an optional or uninitialized callback reference.

At runtime in [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs), `OpCode::PackClosure` with `arg_count == 0` writes `Value::FnPtr(func_id)` directly into `dst` with zero heap allocation. When `OpCode::CallCallable` executes, it inspects `*reg_base.add(r_callee)`: `Value::Null` traps with `R0005`, `Value::FnPtr(func_id)` jumps directly to `func_id` with `CallFrame::active_closure = None`, `Value::Ref(closure_addr)` reads `func_id` from offset `+0` of the `BlockTag::Closure` heap block and sets `CallFrame::active_closure = Some(closure_addr)`, and any other `Value` variant traps with `R0017` (`TypeMismatch`).

## Verified Examples and Anti-Patterns

The valid program below demonstrates declaring `RetType(*)(ParamTypes)` variables, parameters, class fields, and arrays; referencing static methods via `::`; storing both named function pointers and capturing lambdas under the same function-pointer type; and guarding against `null` before invocation.

```solix
package app.fn_ptr_demo;

import solix.io.Console;

public class MathOps {
    public static int32 double_value(int32 sample_val) {
        return sample_val * 2;
    }

    public static int32 square_value(int32 sample_val) {
        return sample_val * sample_val;
    }
}

public class Main {
    public static int32 run_pipeline(int32 initial_val, int32(*)(int32)[] pipeline) {
        int32 current_val = initial_val;
        for (int32 step_index = 0; step_index < pipeline.length; step_index++) {
            int32(*)(int32) stage = pipeline[step_index];
            if (stage != null) {
                current_val = stage(current_val);
            }
        }
        return current_val;
    }

    public static int32 main() {
        int32 offset = 3;
        int32(*)(int32) add_offset = [offset](int32 item_val) => item_val + offset;

        int32(*)(int32)[] stages = [MathOps::double_value, add_offset, MathOps::square_value];
        int32 output_value = Main::run_pipeline(4, stages);

        Console::println(output_value);
        return 0;
    }
}
```

The anti-pattern below shows common compile-time and runtime errors when working with function pointers: malformed `(*)` or inline-identifier syntax (`E0176`), accessing an instance method with `::` (`E0263`), incompatible parameter arity or types (`E0203`), uninvoked function statements (`E0324`), and calling a `null` function pointer at runtime (`R0005`).

```solix
// Anti-Pattern: malformed signature, static access to instance method, arity mismatch, null call
package app.fn_ptr_invalid;

public class Helper {
    public int32 instance_double(int32 sample_val) {
        return sample_val * 2;
    }

    public static int32 add_pair(int32 left_val, int32 right_val) {
        return left_val + right_val;
    }
}

public class Main {
    public static int32 main() {
        // int32(*bad_sig)(int32) = Helper::add_pair;            // E0176: MalformedFunctionPointerType
        // int32(*)(int32) inst_ref = Helper::instance_double;   // E0263: InstanceMethodAccessViaStatic
        int32(*)(int32) wrong_arity = Helper::add_pair;          // E0203: TypeMismatch (expected 1 param, got 2)
        Helper::add_pair;                                        // E0324: InvalidExpressionStatement

        int32(*)(int32) null_cb = null;
        return wrong_arity(1) + null_cb(5);                      // null_cb(5) traps at runtime with R0005
    }
}
```

Syntactic, static-access, arity, and bare-statement errors fail during parsing or Pass 3 binding, while invoking a `null` callable raises `R0005` cleanly in the VM.

---

## References

### Uses / Redirects To
- [Lambda & Closure Expression](lambda.md) — Produces both zero-capture `Value::FnPtr` values and heap `BlockTag::Closure` values matching `RetType(*)(ParamTypes)`.
- [Function & Method Call Expression](call.md) — Documents invocation argument evaluation and `OpCode::CallCallable` dispatch.
- [Static Scope Resolution (`::`)](scope_resolution.md) — Governs `ClassName::static_method` lookup and `E0263` static/instance separation.
- [Static Type System](../types.md) — Defines `Type::FunctionPointer` variance (covariant return, contravariant parameters) and `null` assignability.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Documents Pass 3 signature verification, `E0203`, `E0238`, `E0239`, and `E0263`.
- [Runtime Trap Codes](../../runtime/errors/runtime_traps.md) — Specifies `R0005` (`NullReferenceAccess`) and `R0017` (`TypeMismatch`) on `CallCallable`.

### Used By / Referenced From
- [Expressions Index](README.md) — Parent catalog of all Solix expression forms.
- [Expression Statement](../statements/expression_statement.md) — Explains why uninvoked function references trigger `E0324` with callable invocation hints.
- [Runtime ISA](../../runtime/execution/isa.md) — Specifies `OpCode::PackClosure` and `OpCode::CallCallable`.
