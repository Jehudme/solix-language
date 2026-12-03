# Primitive Type: `tuple`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-runtime/src/objects/tuple.rs`](../../../../crates/solix-runtime/src/objects/tuple.rs), [`crates/solix-runtime/src/vm/fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `tuple` built-in type represents a first-class, fixed-arity, heterogeneous aggregate allocated on the Solix heap under Automatic Reference Counting (ARC). Solix supports both strongly typed tuple signatures—written with either angled `tuple<FirstType, SecondType>` or parenthesized `(FirstType, SecondType)` syntax (`Type::Tuple(Vec<Type>)`)—and the untyped dynamic `tuple` handle (`Type::Primitive(PrimitiveKind::TuplePrimitive)`), allowing callers to pack mixed scalar and reference values without defining a nominal class.

Syntactically, [`lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs) scans `tuple` as the reserved primitive keyword `TokenKind::PrimitiveTuple`. In [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), tuple values are constructed with either parenthesized comma-separated expressions `(first_val, second_val)` or explicit `tuple(first_val, second_val)` syntax (`Expression::TupleCreation`), while type annotations parse `(FirstType, SecondType)`, `tuple<FirstType, SecondType>`, or bare `tuple` into `TypeAnnotation::Tuple` or `TypeAnnotation::Primitive { kind: PrimitiveTuple }`.

> [!IMPORTANT]
> Tuple slots are accessed via zero-based bracket subscripting (`pair[0]`, `pair[1]`), **not** dot-number syntax (`pair.0`). Because `parse_postfix()` requires an identifier after `.`, writing `pair.0` fails to parse, whereas `pair[0]` performs compile-time literal bounds verification (`E0252` `TupleIndexOutOfRange`) and resolves the exact static type of slot `0`.

Semantically, typed tuples support element-wise covariant assignability across matching arities, bidirectional assignability with bare `tuple`, `.length` inspection, structural `switch` tuple pattern matching (`case (1, "ok"):`), and runtime element type inspection via `pair[index] instanceof TargetType`. At runtime, `OpCode::AllocTuple` allocates a `BlockTag::Tuple` heap block with an `8`-byte payload header (`TUPLE_HEADER_PAYLOAD_SIZE = 8` in [`tuple.rs`](../../../../crates/solix-runtime/src/objects/tuple.rs)) followed by `16`-byte `(tag, payload)` tagged slots for every element.

## Syntax and Lexical Grammar

```ebnf
tuple_type ::= "tuple" [ "<" type_list ">" ]
             | "(" type_list ")" ;
tuple_expr ::= "tuple" "(" expression { "," expression } [ "," ] ")"
             | "(" expression "," expression { "," expression } [ "," ] ")" ;
type_list  ::= type_annotation { "," type_annotation } ;
```

In [`tokens.rs`](../../../../crates/solix-common/src/tokens.rs), `"tuple"` is a reserved keyword (`TokenKind::PrimitiveTuple`), so it cannot name a user variable or method. Inside `parse_type_annotation()` in [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), `tuple` optionally consumes `< type_list >` (emitting `E0165` `ExpectedCloseAngle` if `>` is missing); without `<...>`, it produces `TypeAnnotation::Primitive { kind: TokenKind::PrimitiveTuple }`, whereas `tuple<...>` and `(...)` produce `TypeAnnotation::Tuple { elements }`. Both tuple type forms may be further suffixed with `[]` to form arrays of tuples such as `(int32, string)[]`.

In `parse_primary()`, parenthesized expressions disambiguate among grouping `(expr)`, C-style casts `(TargetType)expr`, lambdas `(param) => body`, and tuple creation `(expr_one, expr_two, ...)`: only when at least one comma separates expressions does `( ... )` build `Expression::TupleCreation`. By contrast, `tuple(...)` unambiguously constructs a tuple even for a single element (`tuple(42)`), while empty `tuple()` is rejected immediately by the parser with `E0187` (`EmptyTupleExpression`). Empty `()` without `=>` fails with `E0103` (`ExpectedExpression`).

> [!NOTE]
> Nested generic angle brackets such as `tuple<int32, List<string>>` end with `>>`, which lexes as `OperatorShiftRight`; `TokenCursor` in [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs) splits `>>` into consecutive `>` tokens automatically via `pending_greater_thans` so no extra whitespace is required.

## Contextual Rules, Modifiers, and Type Semantics

Both `Type::Tuple(Vec<Type>)` and `Type::Primitive(PrimitiveKind::TuplePrimitive)` classify as ARC-managed reference types (`Type::is_reference_type() == true` and `Type::is_gc_managed_reference_type() == true`) in [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs). Consequently, tuples are valid in local variables, parameters, return types, class fields, generic type arguments, arrays, `null` initializers, and `null` equality comparisons (`pair == null`). Class fields of tuple type accept visibility modifiers, `static`, `const` (when initialized with a valid constant expression per `E0287`), and [`weak`](../modifiers/weak.md) (placed in `weak_field_offsets` in Pass 2).

Assignability in `Type::is_assignable_to()` follows three rules. First, a typed `Type::Tuple(source_elements)` and bare `PrimitiveKind::TuplePrimitive` (`tuple`) are bidirectionally assignable, and any `Type::Tuple` assigns into an empty `Type::Tuple([])`. Second, two typed tuples `Type::Tuple(source_elements)` and `Type::Tuple(target_elements)` are assignable when `source_elements.len() == target_elements.len()` and every pair `(source_item, target_item)` satisfies `source_item.is_assignable_to(target_item, is_subtype)`. Third, `Type::Null` is assignable to any tuple type.

Element indexing (`pair[index]`) in [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs) validates that `index` is an integer (`E0203` `TypeMismatch` otherwise). When `pair` has a concrete `Type::Tuple(elements)` type and `index` is an integer literal, Pass 3 verifies `index < elements.len()` at compile time—emitting `E0252` (`TupleIndexOutOfRange`) if out of bounds—and yields `elements[index]`. If `index` is a non-literal integer expression, Pass 3 falls back to `elements.first()` (or `int32` for bare `tuple` / empty tuple) and leaves exact bounds verification to the VM (`R0004`). Tuple `.length` evaluates to `int32` (`E0227` if accessed with `::`).

Tuples also participate in two structural control-flow and introspection constructs. First, [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs) exempts tuple subscript targets (`pair[index] instanceof TargetType`) from the primitive restriction (`E0270`) on `instanceof`, enabling runtime type inspection on untyped `tuple` slots via `OpCode::TupleInstanceof`. Second, [`switch`](../statements/control_flow/switch.md) statements over a `Type::Tuple` discriminant accept tuple `case` patterns such as `case (200, "OK"):`, verifying exact arity parity (`E0296` `TupleArityMismatchInCase`) and element compatibility (`E0293` `IncompatibleSwitchCaseType`), as well as `case null:` checks.

> [!WARNING]
> Indexing a tuple with an out-of-range integer literal fails statically with `E0252`, whereas indexing with a dynamic variable outside `0 <= index < pair.length` passes compilation and traps at runtime with `R0004` (`IndexOutOfBounds`).

## Ownership, Lowering, and Runtime Behavior

Every tuple handle occupies `8` bytes (`PrimitiveKind::TuplePrimitive.byte_size() == 8`) as `Value::Ref` (or `Value::Null`) in VM registers and class fields. In [`pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs) and [`monomorphizer.rs`](../../../../crates/solix-compilation/src/phases/binder/monomorphizer.rs), strong tuple fields register in `ClassLayout::reference_field_offsets` (field type tag `12`), emit `IncRef` and `DecRef` instructions through [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md), and participate in Bacon & Rajan cycle detection because `BlockTag::Tuple` satisfies `can_contain_references(BlockTag::Tuple) == true` in [`layout.rs`](../../../../crates/solix-runtime/src/memory/layout.rs).

During bytecode emission in [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), `Expression::TupleCreation` emits `OpCode::AllocTuple` with `src1 = elements.len() as u16`, followed by `LoadI32` + `OpCode::SetArray` for each element slot (emitting `DecRef` on non-borrowed reference temporaries after transferring or retaining into the tuple). Tuple `.length` emits `OpCode::ArrayLength`, subscript access `pair[index]` emits `OpCode::GetArray`, and `switch` tuple pattern matching in [`control_flow.rs`](../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs) emits `OpCode::GetTuple`.

In the runtime ([`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs)), `execute_alloc_tuple` allocates `8 + tuple_count * 16` bytes on `VirtualHeap` tagged `BlockTag::Tuple` (`0x07`) and writes the `8`-byte tuple payload header (`TUPLE_HEADER_PAYLOAD_SIZE = 8`): `u32 tuple_count` at offset `+0` and `u32 slot_stride = 16` at offset `+4`. Each slot stores a `16`-byte self-describing pair `(tag_word, payload_word)` encoded by `Value::to_tagged_parts()` in [`model.rs`](../../../../crates/solix-runtime/src/value/model.rs) (`0` for `Null`, `1` for `Bool`, `2` for `I32`, `3` for `I64`, `4` for `F64`, `5` for `Ref`, `6` for `FnPtr`). Because every slot retains its runtime tag, `execute_set_tuple` can retain incoming `Value::Ref` children (`inc_ref`) and release overwritten `Value::Ref` children (`release_reference_cold`), `execute_get_tuple` and `execute_tuple_instanceof` can decode heterogeneous slots safely, and `get_outgoing_references()` in [`cycle_collector.rs`](../../../../crates/solix-runtime/src/memory/cycle_collector.rs) traverses every `Value::Ref` slot during cycle sweeps.

## Verified Examples and Anti-Patterns

The valid example below demonstrates parenthesized and `tuple<...>` annotations, `tuple(...)` creation, bracket subscripting, `.length` querying, untyped `tuple` interoperability with `instanceof`, and `switch` tuple pattern matching inside `Main`.

```solix
package app.prim_tuple;

import solix.io.Console;

public class Main {
    public static (int32, string) parse_status(int32 code) {
        if (code == 200) {
            return (200, "OK");
        }
        return tuple(code, "ERR");
    }

    public static int32 main() {
        tuple<int32, string> response = Main::parse_status(200);
        tuple dynamic_bag = response;

        switch (response) {
            case (200, "OK"):
                if (dynamic_bag[1] instanceof string) {
                    Console::println(response[0], response[1], dynamic_bag.length);
                    return 0;
                }
                return 1;
            default:
                return 2;
        }
    }
}
```

Constructing an empty `tuple()`, indexing a typed tuple beyond its static arity, matching a `switch` tuple `case` with the wrong arity, or accessing a tuple element with dot-number syntax (`.0`) fails at parse or semantic-check time.

```solix
// Anti-Pattern: empty tuple, out-of-range tuple index, and switch arity mismatch
package app.prim_tuple_invalid;

public class BrokenTuples {
    public static int32 main() {
        tuple empty_val = tuple();              // E0187: EmptyTupleExpression
        (int32, bool) pair = (10, true);
        bool bad_slot = pair[2];                // E0252: TupleIndexOutOfRange (size is 2)

        switch (pair) {
            case (10, true, "extra"):           // E0296: TupleArityMismatchInCase
                return 1;
            default:
                return 0;
        }
    }
}
```

The parser catches `tuple()` with `E0187`, while Pass 3 type checking reports `E0252` on `pair[2]` and `E0296` on the mismatched 3-element `case` pattern before bytecode emission runs.

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Indexes `tuple` among Solix's ARC-managed reference primitives.
- [Static Type System](../types.md) — Covers `Type::Tuple` and `PrimitiveKind::TuplePrimitive` assignability rules.
- [Switch Statement](../statements/control_flow/switch.md) — Documents structural tuple pattern matching (`E0296`).
- [Instanceof Expression](../expressions/instanceof.md) — Explains `pair[index] instanceof TargetType` runtime checks.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Verifies `E0252` bounds checks and tuple element types.
- [Runtime Value Model](../../runtime/execution/value_model.md) — Details `Value::to_tagged_parts()` 16-byte slot encoding.
- [Cycle Collector](../../runtime/memory/cycle_collector.md) — Explains `BlockTag::Tuple` outgoing reference traversal.
- [Runtime Traps](../../runtime/errors/runtime_traps.md) — Documents `R0004` (`IndexOutOfBounds`) and `R0005` (`NullReferenceAccess`).

### Used By / Referenced From
- [Primitives Index](README.md) — Summarizes `tuple` as an 8-byte ARC handle to heterogeneous tagged slots.
- [Static Type System](../types.md) — References `tuple<...>` and `(...)` type annotation forms.
- [Literal Expression](../expressions/literal.md) — Contrasts atomic literals with tuple creation expressions.
- [Array & String Indexing](../expressions/array_access.md) — Shares bracket indexing `[index]` syntax for tuple element reads.
- [Switch Statement](../statements/control_flow/switch.md) — Uses `Type::Tuple` arity and element matching in `case` branches.
