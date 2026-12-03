# Default Value Expression (`default(Type)`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `default(Type)` expression produces the canonical zero-initialized or `null` value for any Solix type annotation, modeled in the AST as `Expression::Default { span, target_type }`. It gives generic containers, resettable state machines, and conditional initializers a uniform way to materialize a type-safe initial value (`0` for integers and `char`, `0.0` for floats, `false` for `bool`, and `null` for classes, interfaces, `string`, arrays, tuples, and function pointers) without branching on whether the target type is an unboxed scalar or an ARC-managed reference.

Because the `default` keyword also introduces the fallback branch in [`switch`](../statements/control_flow/switch.md) statements (`default:`), [`parse_primary`](../../../../crates/solix-compilation/src/phases/parser/parser.rs) treats `TokenKind::KeywordDefault` as an expression start only inside expression positions, requiring parenthesized `type_annotation` syntax `(Type)` (`E0160` and `E0104` if parentheses are missing). Pass 3 in [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs) resolves `target_type` directly via `resolve_type_annotation()` and assigns the expression that exact semantic [`Type`](../types.md).

> [!NOTE]
> For all reference types—including classes, interfaces, `string`, `ElementType[]` arrays, `tuple<...>`, and `RetType(*)(ParamType)` function pointers—`default(Type)` always evaluates to `Value::Null` without calling constructors or allocating on the `VirtualHeap`.

During bytecode lowering in [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), `Expression::Default` selects the minimal immediate instruction for the resolved or monomorphized type (`LoadBool` for `bool`, `LoadI32` for `char` and up to 32-bit integers, `LoadI64` for 64-bit integers, `LoadConst` with `0.0` for floats, and `LoadNull` for references), emitting zero heap allocations and requiring no reference-count increment.

## Syntax and Lexical Grammar

`default(Type)` is a primary expression whose operand is strictly a `type_annotation` enclosed in parentheses.

```ebnf
default_expr ::= "default" "(" type_annotation ")" ;
```

In [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), encountering `TokenKind::KeywordDefault` inside `parse_primary()` consumes `default` and requires an opening `(` (`E0160` `ExpectedOpenParen` if missing). It then invokes `parse_type_annotation()`—supporting primitives, `::`-qualified nominal paths (`E0157` if `.` is used), generic types, tuples, function pointers, and `[]` array brackets, while rejecting non-type tokens with `E0105` (`ExpectedTypeName`)—and closes with `consume_close_paren()` (`E0104` `ExpectedClosingDelimiter` in [Parser Errors](../../compilation/diagnostics/parser_errors.md)).

## Contextual Rules, Modifiers, and Type Semantics

In [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), `Expression::Default` delegates directly to `resolve_type_annotation(source_id, source_text, target_type, symbol_table)` and stores the resulting `Type` in `node_types` for the `Expression::Default` span. When `target_type` is an unknown nominal name, `resolve_type_annotation()` yields `Type::Unresolved(...)`, which fails assignability or declaration checks with `E0203` (`TypeMismatch`) or `E0255` (`UnknownTypeInDeclaration`). When `target_type` is `void`, `default(void)` resolves to `Type::Primitive(PrimitiveKind::Void)`, which cannot be assigned to variables, parameters, or fields (`E0203` / `E0254` `VoidTypeNotAllowedHere`).

Every canonical type maps deterministically to its default value. Signed and unsigned 8-, 16-, 32-, and 64-bit integers (`int8`..`int64`, `uint8`..`uint64`) produce `0`; `float32` and `float64` produce `0.0`; `bool` produces `false`; `char` produces `'\0'` (code `0`); `enum` types produce `0` (or uninitialized zero slot when converted to integer); and every reference type (`string`, classes, interfaces, `ElementType[]`, `tuple<...>`, and function pointers) produces `null`.

> [!IMPORTANT]
> `is_constant_expression()` classifies `Expression::Default` as a compile-time constant expression, so `default(Type)` is valid in [`const`](../modifiers/const.md) local and field initializers (such as `const int32 UNSET_ID = default(int32);` or `const string NO_TAG = default(string);`). Because `default(Type)` is side-effect-free, a bare `default(int32);` statement is rejected with `E0324` (`InvalidExpressionStatement`) in [Binder Errors](../../compilation/diagnostics/binder_errors.md).

Inside generic classes and generic methods, `default(ItemType)` resolves to `Type::GenericParameter` during Pass 3 and is instantiated concretely when the `Monomorphizer` specializes the blueprint for each concrete type argument (`Box<int32>` vs `Box<string>`).

## Ownership, Lowering, and Runtime Behavior

In [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), lowering `Expression::Default` checks three resolution tiers in order so both monomorphized generic parameters and concrete types emit exact VM instructions. First, if the enclosing class (`enclosing_class`) or function (`function.symbol`) is a monomorphized generic specialization containing `<...>` type arguments, the emitter extracts the concrete type argument string and selects the matching immediate load: `LoadConst` (`0.0` in the constant pool) for `float32`/`float64`, `LoadBool 0` for `bool`, `LoadI64 0` for `int64`/`uint64`, `LoadI32 0` for `char` and 8/16/32-bit integers, and `LoadNull` for reference types.

Second, for non-generic contexts, the emitter inspects the semantic `Type` stored in `node_types` at `span`: floating-point types emit `LoadConst` (`0.0`), `bool` emits `LoadBool 0`, `int64`/`uint64` emit `LoadI64 0`, all smaller signed/unsigned integers and `char` emit `LoadI32 0`, and all remaining types (classes, interfaces, `string`, arrays, tuples, function pointers) emit `LoadNull`. Third, if no `node_types` entry is present, a lexeme fallback maps primitive keywords to `LoadConst`/`LoadBool`/`LoadI32` and nominal types to `LoadNull`.

Because `Expression::Default` never allocates on the [Virtual Heap](../../runtime/memory/virtual_heap.md) and `is_reference_expr()` returns `false` for it, `default(ClassName)` produces `Value::Null` with zero ARC retain overhead. Assigning `default(ClassName)` to an existing mutable reference variable or field still emits `OpCode::DecRef` on the previous non-null value held in that slot during [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md), safely releasing the overwritten object without touching null.

> [!WARNING]
> Because `default(ClassName)` and `default(int32[])` evaluate to `null`, dereferencing fields, invoking instance methods, or indexing the resulting value without a `null` check traps immediately at runtime with `R0005` (`NullReferenceAccess`) in [Runtime Traps](../../runtime/errors/runtime_traps.md).

## Verified Examples and Anti-Patterns

The valid program below demonstrates `default(Type)` across scalar primitives, `const` initializers, reference handles (`string`, arrays, classes), and a generic `Slot<ValueType>` container instantiated for both `int32` and `string`.

```solix
package app.default_demo;

import solix.io.Console;

public class Slot<ValueType> {
    public ValueType current_value;

    public Slot() {
        this.current_value = default(ValueType);
    }

    public void clear() {
        this.current_value = default(ValueType);
    }
}

public class Main {
    public static const int32 ZERO_COUNT = default(int32);

    public static int32 main() {
        const bool default_flag = default(bool);
        float64 empty_ratio = default(float64);
        string missing_label = default(string);
        int32[] missing_items = default(int32[]);

        Slot<int32> number_slot = new Slot<int32>();
        Slot<string> text_slot = new Slot<string>();
        text_slot.current_value = "ready";
        text_slot.clear();

        if (!default_flag && missing_label == null && missing_items == null && text_slot.current_value == null) {
            Console::println(Main::ZERO_COUNT + number_slot.current_value);
            Console::println(empty_ratio);
        }
        return 0;
    }
}
```

The anti-pattern below illustrates invalid `default` invocations: omitting parentheses (`E0160`), supplying an expression instead of a type (`E0105`), assigning `default(void)` (`E0203`), using `default` with an incompatible target type (`E0203`), and leaving `default(int32);` as a standalone statement (`E0324`).

```solix
// Anti-Pattern: missing parens, value argument, type mismatch, and bare statement
package app.default_invalid;

public class Main {
    public static int32 main() {
        // int32 missing_parens = default int32;    // E0160: ExpectedOpenParen
        // int32 value_arg = default(100);          // E0105: ExpectedTypeName
        int32 wrong_type = default(string);         // E0203: TypeMismatch (cannot assign string to int32)
        // int32 void_val = default(void);          // E0203: TypeMismatch (void cannot be assigned)
        default(int32);                             // E0324: InvalidExpressionStatement
        return wrong_type;
    }
}
```

Each invalid case is caught at parse or bind time before bytecode emission, ensuring `default(Type)` always preserves strong static typing.

---

## References

### Uses / Redirects To
- [Static Type System](../types.md) — Defines `type_annotation` grammar, scalar widths, and reference nullability.
- [`const` Modifier](../modifiers/const.md) — Explains `default(Type)` eligibility in constant initializers.
- [Generic Declarations](../statements/declarations/generic.md) — Explains generic type parameter instantiation for `default(ValueType)`.
- [Monomorphizer](../../compilation/pipeline/optimizer/monomorphizer.md) — Documents concrete specialization of generic `default(ValueType)` calls.
- [Bytecode Emitter](../../compilation/pipeline/emitter/bytecode_emitter.md) — Details `LoadI32`, `LoadI64`, `LoadBool`, `LoadConst`, and `LoadNull` lowering.
- [Runtime Trap Codes](../../runtime/errors/runtime_traps.md) — Specifies `R0005` (`NullReferenceAccess`) when dereferencing null default references.

### Used By / Referenced From
- [Expressions Index](README.md) — Parent catalog of all Solix expression forms.
- [Expression Statement](../statements/expression_statement.md) — Explains why bare `default(Type);` is rejected (`E0324`).
- [Runtime ISA](../../runtime/execution/isa.md) — Documents the immediate-load and null-load opcodes generated by `default(Type)`.
