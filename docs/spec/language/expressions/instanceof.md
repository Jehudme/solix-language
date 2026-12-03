# Instanceof Expression

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), [`crates/solix-runtime/src/vm/fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `instanceof` expression (`expr instanceof TargetType`) performs a non-throwing runtime type test returning `bool`, evaluating to `true` when an object reference belongs to `TargetType` (or any subclass/implementor of `TargetType`), or when a dynamically indexed element of a `tuple` matches a requested scalar, `string`, or nominal target type. Parsed as `Expression::Instanceof` at relational comparison precedence, it pairs directly with [Explicit Cast Expressions](cast.md) to guard downcasts before execution.

Solix enforces a strict nominal-versus-primitive boundary on `instanceof` while making an explicit exception for heterogeneous tuple elements. For ordinary expressions, both the left operand and `TargetType` must be reference/nominal types rather than scalar primitives (`E0270` `InvalidTypeForInstanceOf`), because unboxed scalars already have statically fixed register layouts; by contrast, because an untyped `tuple` element accessed via `tuple_val[idx]` can hold arbitrary tagged runtime values, `tuple_val[idx] instanceof TargetType` is allowed for integers, floats, `bool`, `string`, classes, and interfaces. At runtime, evaluating `null instanceof TargetType` always returns `false` cleanly without raising a null-reference trap.

> [!NOTE]
> Inside `switch` pattern-matching `case` clauses, Solix also supports type-test matching without an explicit `instanceof` keyword; see the [Switch Statement](../statements/control_flow/switch.md) specification for statement-level pattern syntax.

Mechanically, `instanceof` compiles through `parse_comparison`, Pass 3 validation, specialized opcode selection in [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), and vtable/tag inspection in [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs). Regular object checks emit `OpCode::Instanceof` carrying the target class or interface `vtable_id`, whereas indexed tuple checks emit `OpCode::TupleInstanceof` carrying a `type_tag` byte (`1..=13` or `0x80 | (vtable_id & 0x7F)`), both returning a `Value::Bool` scalar register result.

## Syntax and Lexical Grammar

```ebnf
instanceof_expr ::= shift_expr "instanceof" type_annotation ;
```

More precisely, [`parse_comparison`](../../../../crates/solix-compilation/src/phases/parser/parser.rs) parses `instanceof` inside the same left-associative loop as relational ordering operators (`<`, `<=`, `>`, `>=`):

```ebnf
comparison_expr ::= shift_expr { ( "<" | "<=" | ">" | ">=" ) shift_expr
                               | "instanceof" type_annotation } ;
```

Because `instanceof` sits at relational comparison precedence above `==`, `!=`, `&&`, `||`, and `?:`, expressions such as `item instanceof Widget && item != null` and `flag = obj instanceof Child ? 1 : 0` bind cleanly without extra parentheses. After matching `TokenKind::KeywordInstanceof`, the parser invokes `parse_type_annotation()` directly—supporting simple class/interface names, `::`-qualified paths (`solix::io::Stream`), and generic instantiations (`Box<int32>`). Writing `.` inside `TargetType` triggers `E0157` (`DotNotAllowedInTypePath`), and omitting or malformed `TargetType` emits `E0105` (`ExpectedTypeName`) or `E0165` (`ExpectedCloseAngle`) in [Parser Errors](../../compilation/diagnostics/parser_errors.md).

## Contextual Rules, Modifiers, and Type Semantics

`instanceof` expressions are valid in any boolean or value-producing expression context—most commonly `if`, `while`, and `for` conditions, ternary predicates, logical `&&`/`||` chains, and `assert` statements. Like other pure queries, `Expression::Instanceof` is **not** an l-value (`is_lvalue` returns `false`, emitting `E0106` if assigned to), is **not** a compile-time constant expression (`is_constant_expression` returns `false`, emitting `E0287` in `const` initializers and `E0225` in `switch` case labels), and is rejected as a standalone [Expression Statement](../statements/expression_statement.md) (`E0324` `InvalidExpressionStatement`).

During Pass 3 in [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), `evaluate_expression_type_internal` evaluates `expression` (`src_type`) and resolves `target_type` (`tgt_type`) before applying two validation rules:

First, Pass 3 checks whether `expression` is an `Expression::ArrayAccess` whose base `array` evaluates to `Type::Tuple(_)` or `Type::Primitive(PrimitiveKind::TuplePrimitive)`. When `is_tuple_access` is `false`, if either `src_type.is_primitive()` or `tgt_type.is_primitive()` is true—for instance `42 instanceof int32`, `flag instanceof bool`, or `obj instanceof int32`—Pass 3 emits `E0270` (`InvalidTypeForInstanceOf`) in [Binder Errors](../../compilation/diagnostics/binder_errors.md). When `is_tuple_access` is `true`, primitive targets (`int32`, `float64`, `bool`, etc.) as well as `string`, classes, and interfaces are all accepted so heterogeneous `tuple` slots can be discriminated dynamically at runtime.

Second, if `tgt_type` resolves to `Type::Unresolved(name)`, Pass 3 emits `E0201` (`UndefinedSymbol`). Regardless of target validity, the expression itself always types to `Type::Primitive(PrimitiveKind::Bool)`. Notice that unlike `cast(expr, TargetType)`—which rejects unrelated concrete class pairs at compile time via `E0269`—`expr instanceof TargetType` permits testing against any resolved class or interface type (including sibling classes or interfaces) and simply returns `false` at runtime if the object's dynamic class does not match.

> [!IMPORTANT]
> `instanceof` evaluates to `bool` without automatically narrowing the static type of the tested variable inside subsequent `if` branches; after verifying `node instanceof DerivedNode`, apply [`cast(node, DerivedNode)`](cast.md) to access `DerivedNode`-specific fields or methods.

## Ownership, Lowering, and Runtime Behavior

An `instanceof` test produces an unboxed `Value::Bool` scalar (`true` or `false`) in `dst`, incurring zero heap allocations and requiring no ARC retain/release on its result. During bytecode emission in [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), the emitter distinguishes tuple-element type queries from standard object queries:

1. **Tuple Element Query (`OpCode::TupleInstanceof`):** When the tested operand is `Expression::ArrayAccess` on a `Type::Tuple(_)`, `emitter.rs` emits the `array` expression into `r_tuple` and the `index` expression into `r_idx`, encodes `target_type` via `resolve_type_tag` (`1..=8` for integer primitives, `9..=10` for `float32`/`float64`, `11` for `bool`, `12` for `char`, `13` for `string`, or `0x80 | (vtable_id & 0x7F)` for classes/interfaces), emits `OpCode::TupleInstanceof` (Format A), and frees both temporary registers. At runtime in [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs), `execute_tuple_instanceof` safely returns `false` if the tuple handle is `null`, reads the tuple length, traps with `R0004` (`IndexOutOfBounds`) if `index < 0` or `index >= tuple_len`, reads the 16-byte tagged slot `(tag_raw, payload_raw)`, and checks either runtime `Value` scalar category (`I32|I64` for integer tags `1..=8`, `F64` for `9..=10`, `Bool` for `11`), `BlockTag::String` (`13`), or `self.is_instance_of(obj_vtable_id, target_vtable_id)` (`tag & 0x80 != 0`).
2. **Object Reference Query (`OpCode::Instanceof`):** For all non-tuple expressions, `emitter.rs` looks up `target_type`'s `vtable_id` in `class_layouts`, evaluates `expression` into `r_obj`, emits `OpCode::Instanceof` (Format A) encoding `target_vtable_id` in `src2`, and frees `r_obj`. At runtime, `execute_instanceof` checks `obj_val.as_ref()`: if the value is `Value::Null` (address `0`) or not a valid non-null reference, it returns `Ok(false)` without trapping; otherwise, it verifies `BlockTag::Object | BlockTag::ObjectPod`, reads `obj_vtable_id` from offset `0` of the heap block, and queries `self.is_instance_of(obj_vtable_id, target_vtable_id)` against the VM's loaded [Object VTables & ITables](../../runtime/execution/objects_and_vtables.md). Because `is_instance_of` covers both superclass inheritance chains and interface itable entries, `instanceof` works identically for concrete classes, abstract base classes, and interfaces.

## Verified Examples and Anti-Patterns

The valid example below demonstrates class inheritance tests, interface implementation tests, safe `null` handling (`null instanceof ...` returning `false`), and heterogeneous `tuple` element runtime type discrimination (`tuple_entry[index] instanceof ...`):

```solix
package app.instanceof_demo;

import solix.io.Console;

public interface Auditable {
    public string audit_tag();
}

public class RecordBase {
    public int32 record_id;

    public RecordBase(int32 initial_id) {
        this.record_id = initial_id;
    }
}

public class InvoiceRecord extends RecordBase implements Auditable {
    public string vendor_name;

    public InvoiceRecord(int32 initial_id, string initial_vendor) : super(initial_id) {
        this.vendor_name = initial_vendor;
    }

    public string audit_tag() {
        return "invoice:" + this.vendor_name;
    }
}

public class Main {
    public static int32 main() {
        RecordBase active_record = new InvoiceRecord(101, "acme");
        RecordBase empty_record = null;

        bool matches_invoice = active_record instanceof InvoiceRecord;
        bool matches_interface = active_record instanceof Auditable;
        bool null_check_safe = empty_record instanceof InvoiceRecord;

        tuple dynamic_bag = tuple(42, "ready", active_record);
        bool slot_zero_int = dynamic_bag[0] instanceof int32;
        bool slot_one_string = dynamic_bag[1] instanceof string;
        bool slot_two_invoice = dynamic_bag[2] instanceof InvoiceRecord;

        if (matches_invoice && matches_interface && !null_check_safe && slot_zero_int && slot_one_string && slot_two_invoice) {
            InvoiceRecord typed_invoice = cast(active_record, InvoiceRecord);
            Console::println(typed_invoice.audit_tag());
            return typed_invoice.record_id;
        }
        return 0;
    }
}
```

In `Main::main`, `active_record instanceof InvoiceRecord` and `active_record instanceof Auditable` both evaluate to `true` via `OpCode::Instanceof`, `empty_record instanceof InvoiceRecord` returns `false` without trapping, and the three `dynamic_bag[...]` checks dispatch via `OpCode::TupleInstanceof` to inspect the heterogeneous tuple slots.

```solix
// Anti-Pattern: illustrates primitive, unresolved-type, and syntax errors in instanceof
package app.instanceof_invalid;

public class SampleItem {
    public int32 code;
}

public class Main {
    public static int32 main() {
        int32 scalar_count = 15;
        SampleItem item_ref = new SampleItem();

        // E0270 (InvalidTypeForInstanceOf): non-tuple primitive operand or target is forbidden
        // bool bad_prim_lhs = scalar_count instanceof SampleItem;
        // bool bad_prim_rhs = item_ref instanceof int32;

        // E0201 (UndefinedSymbol): target type must resolve to a known class or interface
        // bool unknown_target = item_ref instanceof MissingType;

        // E0157 (DotNotAllowedInTypePath): qualified target type must use '::'
        // bool bad_path = item_ref instanceof app.instanceof_invalid.SampleItem;

        // E0324 (InvalidExpressionStatement): bare instanceof test has no side effect
        // item_ref instanceof SampleItem;

        return scalar_count;
    }
}
```

Uncommenting any of the four counter-examples triggers its corresponding compiler diagnostic: `E0270` when either side of a non-tuple `instanceof` is primitive, `E0201` when `TargetType` does not exist in scope, `E0157` when `.` appears inside the type path, and `E0324` when `instanceof` is written as a discarded standalone statement.

---

## References

### Uses / Redirects To
- [Expressions Index](README.md) — Indexes `instanceof` within Solix's comparison and type-query expression family.
- [Explicit Cast Expression](cast.md) — Consumes `instanceof` checks as safe runtime guards prior to class or interface downcasting.
- [Binary Expressions](binary.md) — Shares the relational comparison precedence tier (`parse_comparison`) with `<`, `<=`, `>`, and `>=`.
- [Tuple Type](../primitives/tuple.md) — Documents heterogeneous tuple element storage queried dynamically by `TupleInstanceof`.
- [Static Type System](../types.md) — Defines primitive versus nominal reference classification enforced by `E0270`.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Implements Pass 3 `E0270` and `E0201` validation for `Expression::Instanceof`.
- [64-Bit Register VM ISA](../../runtime/execution/isa.md) — Specifies `Instanceof` and `TupleInstanceof` opcodes emitted for runtime checks.
- [Object VTables & ITables](../../runtime/execution/objects_and_vtables.md) — Explains `is_instance_of` class hierarchy and interface itable lookups.
- [Runtime Trap Codes](../../runtime/errors/runtime_traps.md) — Documents `R0004` (`IndexOutOfBounds`) raised by out-of-range tuple element `instanceof` indices.

### Used By / Referenced From
- [Expressions Index](README.md) — Lists `instanceof` among the 21 value-producing expressions in Solix.
- [Explicit Cast Expression](cast.md) — Recommends `instanceof` guards before executing runtime class or interface downcasts (`R0006`).
- [Expression Statement](../statements/expression_statement.md) — Rejects standalone `instanceof` expression statements with `E0324`.
- [Static Type System](../types.md) — References `instanceof` for dynamic nominal type inspection and `E0270` enforcement.
