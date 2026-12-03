# Assignment Expressions

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Assignment expressions (`=`, `+=`, `-=`, `*=`, `/=`, `%=`) store a newly computed value into a mutable storage location—a local variable, parameter, static variable, instance field, or indexed array slot—and evaluate to the target's type so assignments may execute either as standalone [Expression Statements](../statements/expression_statement.md) or nested subexpressions. Placed at the lowest expression precedence tier immediately above statement boundaries, assignment parses right-associatively (`first = second = value`) inside `Expression::Assignment`.

Solix enforces strict separation between syntactic l-value validity, semantic mutability (`const` and read-only symbol protection), and definite-assignment tracking so invalid mutations fail deterministically during compilation rather than corrupting registers or heap objects at runtime. In particular, plain assignment (`=`) to an uninitialized local identifier initializes that local for downstream definite-assignment analysis without triggering `E0272` (`UninitializedVariableUsed`), whereas compound assignments (`+=`, `-=`, `*=`, `/=`, `%=`) require the target variable to be initialized before reading its prior value.

> [!IMPORTANT]
> Compound assignment operators support numeric arithmetic (`+=`, `-=`, `*=`, `/=`, `%=`) and `string` concatenation (`+=` on `std.string`), whereas bitwise compound operators (`&=`, `|=`, `^=`, `<<=`, `>>=`) are not part of the assignment operator grammar and must be written in expanded form (`mask = mask & flag`).

During compilation and execution, assignment integrates tightly with Automatic Reference Counting and VM register allocation. [`emit_assignment`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) distinguishes discarded statement assignments (`dst = None`) from value-producing assignments (`dst = Some(reg)`), promotes integer values to `float64` via `ConvIToF` when targeting floating-point storage, emits immediate instructions (`AddI32Imm` / `SubI32Imm`) for narrow 32-bit integer `+=`/`-=` literals, and inserts exact `IncRef`/`DecRef` barriers when overwriting reference-typed locals, `weak` or strong instance fields (`SetField`), static slots (`SetStatic` / `SetStaticGlobal`), or reference array elements (`SetArray`).

## Syntax and Lexical Grammar

```ebnf
assignment_expr ::= ternary_expr [ assign_op assignment_expr ] ;
assign_op       ::= "=" | "+=" | "-=" | "*=" | "/=" | "%=" ;
```

In [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_assignment` first parses the left-hand side via `parse_ternary()`, then checks `match_assignment_operator()` for one of the six assignment token kinds (`OperatorAssign`, `OperatorPlusAssign`, `OperatorMinusAssign`, `OperatorMultiplyAssign`, `OperatorDivideAssign`, `OperatorModuloAssign`). Because the right-hand side recursively calls `parse_assignment()`, chained assignments such as `alpha = beta = 10` associate strictly right-to-left (`alpha = (beta = 10)`), and lower-precedence than ternary means `target = flag ? 1 : 2` assigns the ternary's result to `target`.

Immediately upon recognizing an assignment operator, the parser invokes `self.is_lvalue(&expression)` to validate the syntactic target shape before parsing the right-hand value. Solix accepts exactly three AST forms as syntactic l-values: `Expression::Identifier`, `Expression::MemberAccess` (`.field` or `Owner::field`), and `Expression::ArrayAccess` (`arr[index]`). Attempting to assign to any r-value expression—such as a literal (`5 = value`), binary expression (`(first + second) = 0`), call result (`fetch_item() = other`), or `cast` expression—records `E0106` (`InvalidAssignmentTarget`) in [Parser Errors](../../compilation/diagnostics/parser_errors.md) while continuing recovery to parse the right-hand side.

## Contextual Rules, Modifiers, and Type Semantics

Assignment expressions are valid wherever an expression is permitted inside executable blocks, loop update clauses (`for (int32 index = 0; index < limit; index += 1)`), conditional expressions, and the `then` branch of a [Ternary Conditional Expression](ternary.md) (whose grammar explicitly parses `parse_expression()` between `?` and `:`). Assignment is always valid as a standalone [Expression Statement](../statements/expression_statement.md) (`is_valid_statement_expression` unconditionally accepts `Expression::Assignment`), whereas assignments cannot appear in `const` initializers or field constant contexts (`E0287` `InvalidExpressionInConstantContext`) because `is_constant_expression` rejects `Expression::Assignment`.

During Pass 3 in [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), target validation checks mutability and symbol category before checking value compatibility. For plain assignment (`=`) targeting a bare `Identifier`, the binder temporarily sets `suppress_uninit_ident_check` to that identifier's span so writing to a declared-but-uninitialized local variable does not emit `E0272` (`UninitializedVariableUsed`), and marks that local as initialized in `initialized_locals` once the assignment is checked. Conversely, compound assignments (`+=`, `-=`, `*=`, `/=`, `%=`) leave `suppress_uninit_ident_check` unset so reading-and-updating an uninitialized local still raises `E0272`.

Every target symbol is checked against read-only constraints. Assigning to `this` or `super` emits `E0253` (`CannotAssignToReadOnly`). Assigning to any local, static field, or class field declared [`const`](../modifiers/const.md) emits `E0210` (`CannotAssignToConst`). Furthermore, `is_read_only_symbol` blocks reassignment (`E0253`) to class names, method names, constructors/destructors, named function symbols (`Type::FunctionPointer` symbols outside local variables), enum declarations/variants, and type `alias` names. On [`MemberAccess`](member_access.md) targets, Pass 3 also enforces `.` versus `::` discipline (`E0226` `StaticAccessViaDot`, `E0227` `InstanceAccessViaScopeResolution`) and member visibility (`E0208` `PrivateAccessViolation`, `E0209` `ProtectedAccessViolation`), while [`ArrayAccess`](array_access.md) targets must refer to mutable arrays (`string` character indexing is read-only at runtime/semantics).

For the right-hand value expression, Pass 3 calls `evaluate_expression_with_expected(value, Some(&target_type))`, propagating `target_type` down into lambdas (enabling untyped lambda parameter and return inference) and numeric/string literals (`is_literal_compatible_with_type`). Value compatibility requires `value_type.is_assignable_to(&target_type)`—covering exact matches, lossless numeric widening, `null` assignment to reference types, class/interface upcasting, covariant arrays, and structural function pointer variance—or contextual literal compatibility, otherwise emitting `E0203` (`TypeMismatch`). The result type of the assignment expression itself is `target_type`.

> [!WARNING]
> Although `string` values support `+=` concatenation (`label += suffix`), `string` instances are immutable on the `VirtualHeap`; `+=` computes a brand-new `BlockTag::String` object and rebinds the target variable or field to that new reference rather than mutating the original character buffer in place.

## Ownership, Lowering, and Runtime Behavior

Assignment lowering in [`emit_assignment`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) branches on target storage kind—local register, module static slot, external global static, instance field, or array element—so every store maintains exact VM register types and ARC reference counts. During emission pre-analysis, `populate_reassigned_locals_from_statements` records every local identifier mutated by `Expression::Assignment` inside `unsafe_non_null_locals`, preventing downstream non-null devirtualization assumptions from remaining active across reassignments.

When assigning (`=`) to a local register `local_reg`, the emitter avoids creating an extra temporary register if the target is a non-reference, non-conversion scalar and `is_direct_eval_safe(value)` holds, evaluating `value` straight into `local_reg`. When the target is floating-point and `value` is an integer, `OpCode::ConvIToF` promotes the evaluated source into a temporary float register before storing. For reference-typed locals (`is_reference_type()` or registered in `function.reference_registers`), ARC lifetime discipline requires two ordered barriers: if `value` is a borrowed reference (`is_borrowed_reference`, such as another local variable, field access, or array element), the emitter emits `OpCode::IncRef` on `r_val` **before** emitting `OpCode::DecRef` on `local_reg` so self-assignment (`item = item`) never prematurely drops the reference count to zero and triggers premature destruction. When the assignment appears inside an expression context expecting a value (`dst = Some(dst_reg)`), the emitter copies `local_reg` into `dst_reg` via `OpCode::Mov`.

Compound assignments (`+=`, `-=`, `*=`, `/=`, `%=`) on local variables follow specialized fast paths. String `+=` invokes `__builtin_str_concat` via `OpCode::CallSymbol` and writes the new string pointer directly into `local_reg`. Narrow and 32-bit integer locals (`int8`..`int32`, `uint8`..`uint32`, `char`) updated by `+=` or `-=` with a signed 16-bit integer literal (`-32768..=32767`) emit single-instruction immediate opcodes `OpCode::AddI32Imm` or `OpCode::SubI32Imm`. All other numeric compound assignments select width-matched opcodes (`AddI32`/`AddI64`/`AddF64`, `Sub*`, `Mul*`, `Div*`, `Mod*`), raising `R0003` (`DivideByZero`) on `/=` or `%=` by zero.

Non-local targets lower to partition-specific VM memory instructions. Module-local static variables use `OpCode::SetStatic` (and `GetStatic` beforehand for compound updates), while imported external static variables use `OpCode::SetStaticGlobal` with a mangled constant-pool symbol. Instance field assignments (`object.field`) evaluate `object` first, `value` second (preserving left-to-right order), load the current value via `OpCode::GetField` if compound, and store via `OpCode::SetField` with encoded `field_tag << 1` and `FLAG_WEAK` metadata flags so the [Virtual Heap](../../runtime/memory/virtual_heap.md) updates strong refcounts (`IncRef` new / `DecRef` old) or registers `weak` back-pointers atomically inside the field store handler. Similarly, indexed assignments (`array[index] = value`) evaluate `array`, `index`, and `value` left-to-right, execute `OpCode::SetArray` (which enforces bounds check `R0004` and covariant element store check `R0027` in [Runtime Trap Codes](../../runtime/errors/runtime_traps.md)), and immediately `DecRef` any temporary non-borrowed `r_val` reference owned by the assignment expression.

## Verified Examples and Anti-Patterns

The valid example below demonstrates simple assignment, chained right-associative assignment, compound arithmetic (`+=`, `*=`), string `+=` concatenation, instance field assignment, and indexed array element assignment:

```solix
package app.assignment_demo;

import solix.io.Console;

public class CounterState {
    public int32 total_hits;

    public CounterState(int32 initial_hits) {
        this.total_hits = initial_hits;
    }
}

public class Main {
    public static int32 main() {
        int32 uninitialized_slot;
        uninitialized_slot = 5;

        int32 first_lane = 0;
        int32 second_lane = 0;
        first_lane = second_lane = uninitialized_slot + 3;

        CounterState tracker = new CounterState(first_lane);
        tracker.total_hits += 4;
        tracker.total_hits *= 2;

        int32[] buckets = [10, 20, 30];
        buckets[1] += second_lane;

        string summary_text = "hits=";
        summary_text += tracker.total_hits;
        Console::println(summary_text);

        return buckets[1] + tracker.total_hits;
    }
}
```

Here `uninitialized_slot` is declared without an initializer and safely initialized by `=` before being read, `first_lane = second_lane = ...` executes right-associatively, `tracker.total_hits += 4` emits `GetField`/`AddI32`/`SetField`, and `summary_text += tracker.total_hits` invokes `__builtin_str_concat`.

```solix
// Anti-Pattern: illustrates parser and binder diagnostics on invalid assignments
package app.assignment_invalid;

public class SampleRecord {
    public const int32 fixed_limit = 100;
    public int32 mutable_count;
}

public class Main {
    public static int32 compute_offset() {
        return 4;
    }

    public static int32 main() {
        const int32 max_retries = 3;
        int32 pending_count;

        // E0210 (CannotAssignToConst): cannot mutate const local or const field
        // max_retries = 5;
        // SampleRecord record = new SampleRecord();
        // record.fixed_limit = 200;

        // E0272 (UninitializedVariableUsed): compound assignment reads target before write
        // pending_count += 1;

        // E0106 (InvalidAssignmentTarget): non-lvalue call or binary expression on LHS
        // Main::compute_offset() = 9;

        // E0253 (CannotAssignToReadOnly): cannot assign to 'this', methods, or functions
        // Main::compute_offset = null;

        // E0203 (TypeMismatch): incompatible right-hand value type
        // int32 numeric_slot = 1;
        // numeric_slot = "text";

        pending_count = max_retries;
        return pending_count;
    }
}
```

Each counter-example isolates a distinct guard: `E0210` protects `const` bindings, `E0272` blocks compound reads of uninitialized locals, `E0106` rejects r-values on the left-hand side, `E0253` prevents overwriting read-only callable symbols, and `E0203` prevents type-incompatible assignments.

---

## References

### Uses / Redirects To
- [Expressions Index](README.md) — Lists all 21 expression forms and clarifies assignment precedence relative to ternary and binary expressions.
- [Ternary Conditional Expression](ternary.md) — Precedes assignment in the precedence hierarchy and permits nested assignment inside its `then` branch.
- [Instance Member Access (`.`)](member_access.md) — Defines mutable instance field l-value targets and `.` access validation.
- [Static Scope Resolution (`::`)](scope_resolution.md) — Defines mutable static field l-value targets accessed via `Owner::field`.
- [Array & String Indexing (`arr[idx]`)](array_access.md) — Defines mutable `ArrayAccess` l-value targets and runtime bounds/covariance checks (`R0004`, `R0027`).
- [`const` Modifier](../modifiers/const.md) — Specifies immutability rules enforced via `E0210`.
- [Static Type System](../types.md) — Defines `Type::is_assignable_to`, widening conversions, and contextual literal compatibility.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Implements `E0210`, `E0253`, `E0272`, and assignment compatibility validation.
- [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md) — Governs `IncRef`/`DecRef` ordering on local and field reference overwrites.
- [Runtime Trap Codes](../../runtime/errors/runtime_traps.md) — Documents `R0003` (`DivideByZero`), `R0004` (`IndexOutOfBounds`), and `R0027` (`ArrayStoreMismatch`).

### Used By / Referenced From
- [Expressions Index](README.md) — Indexes assignment expressions among value-producing expressions.
- [Expression Statement](../statements/expression_statement.md) — Executes standalone assignment statements via `emit_discarded_expression`.
- [For Loop](../statements/control_flow/for.md) — Uses assignment expressions commonly in loop update clauses (`index += 1`).
