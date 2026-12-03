# Primitive Type: `bool`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `bool` primitive represents Solix's strict two-valued logical truth type (`true` and `false`), modeled semantically as `Type::Primitive(PrimitiveKind::Bool)` in [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs). Unlike C-family languages that treat zero and non-zero integers as interchangeable truth values at compile time, Solix enforces a hard type wall between `bool` and all numeric primitives so conditional branches, loop guards, ternary selectors, assertions, and unary negation remain unambiguous to both readers and the static analyzer.

Solix recognizes `bool` as a reserved primitive type keyword during [lexical analysis](../../compilation/pipeline/lexer.md), while parsing the literals `true` and `false` contextually in [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs) as `LiteralValue::Bool`. During semantic binding, [`resolve_type_annotation`](../../compilation/pipeline/binder/type_resolver.md) maps the keyword to `PrimitiveKind::Bool`, and Pass 3 type checking verifies that branching conditions in `if`, `while`, `do..while`, `for`, `assert`, ternary `?:`, and logical negation `!` evaluate strictly to `bool`, emitting compile-time diagnostics (`E0203`) when non-boolean values appear.

> [!NOTE]
> A `bool` occupies `1` byte in class field layouts (`PrimitiveKind::Bool.byte_size() == 1`, padded to a minimum `4`-byte slot stride in [`ClassLayout`](../../compilation/pipeline/binder/layout.md)) and `1` byte per element inside `bool[]` arrays, while living unboxed in 64-bit VM registers as `Value::Bool(bool)` without any ARC heap allocation.

In bytecode emission and execution, `bool` integrates directly into control-flow lowering and immediate register operations. Logical conjunction (`&&`) and disjunction (`||`) lower to short-circuiting conditional jumps (`JumpIfFalse` and `JumpIfTrue`) in [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), relational and equality operators produce `Value::Bool` results, and the [Runtime Value Model](../../runtime/execution/value_model.md) encodes `bool` values using the `TAG_BOOL` NaN-boxing tag (`0x7FFD_0000_0000_0000`) when serialized into raw 64-bit slots.

## Syntax and Lexical Grammar

```ebnf
bool_type_spec  ::= "bool" ;
bool_literal    ::= "true" | "false" ;
logical_not     ::= "!" unary_expr ;
logical_and     ::= logical_or_expr { "&&" logical_or_expr } ;
logical_or      ::= bitwise_or_expr { "||" bitwise_or_expr } ;
```

In [`tokens.rs`](../../../../crates/solix-common/src/tokens.rs), `bool` is registered unconditionally in the keyword table as `TokenKind::PrimitiveBool`, meaning user identifiers cannot be named `bool`. By contrast, `true` and `false` are lexed by `handle_identifier` as `TokenKind::Identifier` and recognized contextually inside `parse_primary()` in [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), where they construct `Expression::Literal { value: LiteralValue::Bool(true | false) }`. When an expression fails during recursive descent—such as a missing operand after `!`, `&&`, or `||`—the parser emits `E0103` (`ExpectedExpression`) and synchronizes at statement boundaries as described in [Parser Errors](../../compilation/diagnostics/parser_errors.md).

Because `bool` is a primitive type keyword rather than a nominal path, it parses directly inside `parse_type_annotation()` without namespace resolution and may participate in composite annotations such as `bool[]`, `(bool, string)`, `tuple<bool, int32>`, and function pointer signatures like `bool(*)(int32)`. In `sizeof(bool)` and `default(bool)`, the parser accepts `"bool"` as the target `TypeAnnotation`, enabling compile-time byte-size queries and zero-initialized defaults (`false`).

> [!IMPORTANT]
> Relational (`<`, `<=`, `>`, `>=`), equality (`==`, `!=`), and `instanceof` expressions all yield `bool`, but `bool` itself does not support ordered relational comparisons (`<`, `<=`, `>`, `>=`) or arithmetic operators (`+`, `-`, `*`, `/`, `%`, `++`, `--`). Consult [Binary Expressions](../expressions/binary.md) and [Unary Expressions](../expressions/unary.md) for operator precedence tables.

## Contextual Rules, Modifiers, and Type Semantics

Every declaration context that accepts a value type permits `bool`: local variable bindings, method and function parameters, non-constructor callable return types, class fields, `const` constants, `extern` signatures, `native` FFI parameters and returns, generic type arguments (for example `List<bool>`), and `case` labels inside `switch` statements. As a non-reference value scalar (`Type::is_reference_type()` returns `false`), `bool` cannot be initialized or assigned `null` (`E0203` `TypeMismatch`), and it cannot carry the [`weak`](../modifiers/weak.md) modifier on class fields; applying `weak` to a `bool` field fails during Pass 2 hierarchy layout with `E0229` (`InvalidWeakModifier`).

Modifier composition on `bool` declarations follows standard storage and visibility rules. A `bool` local variable or class field may be qualified with [`const`](../modifiers/const.md) provided its initializer satisfies `is_constant_expression` (`E0287` otherwise), after which reassignment triggers `E0210` (`CannotAssignToConst`). Class fields of type `bool` accept visibility qualifiers (`public`, `protected`, `private`, `internal`) and [`static`](../modifiers/static.md), while local `bool` bindings reject visibility qualifiers with `E0117` (`ModifierOnLocalVariable`).

Solix forbids implicit coercion between `bool` and integer or floating-point types in either direction. `PrimitiveKind::Bool.is_numeric()` returns `false`, and `Type::is_widening_convertible_to()` returns `false` for every conversion involving `bool` other than `bool` to `bool`. Consequently, passing an `int32` to `if`, `while`, `do..while`, `for`, `assert`, or `?:` emits `E0203` (`TypeMismatch` expecting `bool`), applying `!` to a non-boolean operand emits `E0203`, and applying bitwise operators (`&`, `|`, `^`, `<<`, `>>`, `~`) to `bool` operands emits `E0288` (`BitwiseOperatorOnNonInteger`). In [`switch`](../statements/control_flow/switch.md) statements over a `bool` discriminant, `case` labels must be constant `bool` expressions rather than mutable identifiers (`E0225` `NonConstantCaseValue`), and duplicate constant labels emit `E0294` (`DuplicateSwitchCaseConstant`).

> [!WARNING]
> Although the runtime helper `Value::is_truthy()` defines fallback truthiness across every `Value` variant for low-level VM safety, the semantic [Type Checker](../../compilation/pipeline/binder/type_checking.md) rejects non-`bool` conditions in `if`, `while`, `do..while`, `for`, ternary `?:`, `assert`, and `!` at compile time (`E0203`).

Evaluation order for boolean expressions is strictly left-to-right. For `&&`, the compiler emits the left operand first and branches past the right operand with `JumpIfFalse` if the left value is `false`; for `||`, it emits the left operand first and branches past the right operand with `JumpIfTrue` if the left value is `true`. In both cases, the right operand is never evaluated when the left operand determines the logical outcome, preserving short-circuit guard patterns such as `item != null && item.is_active()`.

## Ownership, Lowering, and Runtime Behavior

Because `bool` is an immediate scalar rather than a heap-allocated reference (`Type::is_reference_type() == false`), assigning, copying, passing, or returning a `bool` performs zero Automatic Reference Counting (ARC) operations. No `IncRef` or `DecRef` instructions are emitted for `bool` locals or fields, `bool` fields are omitted from `ClassLayout::reference_field_offsets` and `weak_field_offsets`, and a class containing only `bool` and other scalar fields without a destructor qualifies for `BlockTag::ObjectPod` rather than cycle-traced `BlockTag::Object`.

During [bytecode emission](../../compilation/pipeline/emitter/bytecode_emitter.md), `LiteralValue::Bool(true | false)` lowers to `OpCode::LoadBool` with immediate `1` or `0`, `default(bool)` lowers to `LoadBool` with `0` (`false`), and `sizeof(bool)` lowers to `LoadI32` with `1`. Equality and inequality (`==`, `!=`) on `bool` operands emit `OpCode::EqBool` and `OpCode::NeqBool` (and `EqBool` in `switch` jump chains), while class fields of type `bool` carry field type tag `11` inside `CompiledClass::field_types` and `1`-byte storage aligned to at least `4` bytes in [`object_model.rs`](../../compilation/pipeline/emitter/object_model.md).

In the VM, `bool` lives in 64-bit register slots as `Value::Bool(bool)` and packs into raw 64-bit NaN-boxed storage as `TAG_BOOL | (bit as u64)` (`0x7FFD_0000_0000_0000 | 0|1`), or into 16-byte tagged tuple/closure slots as `(1, 0|1)`. Inside `bool[]` arrays (`BlockTag::ArrayRef` with element type tag `11` and `elem_size == 1`), each element occupies a single dense byte in heap memory, allowing [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs) to execute `GetArray` and `SetArray` (including loop-fill fast paths under `META_BOOL_1B`) without unboxing overhead while still enforcing unsigned bounds checks (`R0004` `IndexOutOfBounds`). When converting a `bool` for display or string concatenation (`__builtin_str_concat`), the runtime formats `Value::Bool` directly as `"true"` or `"false"`, and `solix::core::String::from_bool` wraps the native conversion helper in [Solixlib Primitives](../../solixlib/core/primitives.md).

## Verified Examples and Anti-Patterns

The valid example below demonstrates `bool` constants, field declarations, short-circuit `&&`/`||` evaluation, relational predicates, `bool[]` dense storage, and `default(bool)` initialization inside a standard `Main` entry class.

```solix
package app.prim_bool;

import solix.io.Console;

public class Main {
    private static const bool DEFAULT_ENABLED = true;
    private bool active_flag;

    public Main(bool initial_state) {
        this.active_flag = initial_state;
    }

    public bool is_ready(int32 retry_count) {
        return this.active_flag && retry_count > 0;
    }

    public static int32 main() {
        Main controller = new Main(Main::DEFAULT_ENABLED);
        bool fallback_state = default(bool);
        bool[] flags = [true, fallback_state, !fallback_state];

        if (controller.is_ready(3) || flags[0]) {
            Console::println(flags[2]);
            return 0;
        }
        return 1;
    }
}
```

Attempting to initialize a `bool` variable with `null`, use an integer in an `if` condition, apply bitwise operators to `bool`, or mark a `bool` field as `weak` fails compile-time semantic checks with exact diagnostics in [Binder Errors](../../compilation/diagnostics/binder_errors.md).

```solix
// Anti-Pattern: null assignment, non-boolean condition, bitwise op, and weak bool
package app.prim_bool_invalid;

public class BrokenConfig {
    public weak bool invalid_weak_flag; // E0229: InvalidWeakModifier ('bool' is not a reference type)

    public static int32 main() {
        bool invalid_null = null;       // E0203: TypeMismatch (expected 'bool', found 'null')
        bool masked = true & false;     // E0288: BitwiseOperatorOnNonInteger
        if (1) {                        // E0203: TypeMismatch (expected 'bool', found 'int32')
            return 1;
        }
        return 0;
    }
}
```

In the anti-pattern above, `invalid_weak_flag` is rejected during Pass 2 class layout construction (`E0229`), while `invalid_null`, `masked`, and `if (1)` are rejected during Pass 3 type checking (`E0203` and `E0288`) before bytecode emission begins.

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Lists all 16 built-in Solix primitive value and reference types.
- [Static Type System](../types.md) — Defines how `bool` integrates into type annotations, subtyping, and non-numeric rules.
- [Lexical Grammar](../lexical.md) — Specifies the `bool` reserved keyword and contextual `true`/`false` identifier tokens.
- [Binary Expressions](../expressions/binary.md) — Documents short-circuit `&&`/`||`, equality (`==`/`!=`), and relational operators returning `bool`.
- [If Statement](../statements/control_flow/if.md) — Requires a strict `bool` condition expression enforced during Pass 3 type checking.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Verifies boolean predicate constraints and operator type compatibility.
- [Runtime Value Model](../../runtime/execution/value_model.md) — Specifies `Value::Bool(bool)` and `TAG_BOOL` NaN-boxed representation.

### Used By / Referenced From
- [Primitives Index](README.md) — Categorizes `bool` among the 12 unboxed stack/register scalar primitives.
- [Static Type System](../types.md) — References `bool` as the canonical predicate and logical scalar type.
- [Literal Expression](../expressions/literal.md) — Describes `true` and `false` literal parsing and type inference.
- [Conditional Statements](../statements/control_flow/README.md) — Depends on `bool` for `if`, `while`, `do..while`, `for`, and `assert` predicates.
- [Weak Modifier](../modifiers/weak.md) — Excludes `bool` and all other value scalars via `E0229`.
