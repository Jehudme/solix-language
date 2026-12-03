# Array, Tuple & String Indexing (`collection[index]`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), [`crates/solix-runtime/src/vm/fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The indexing expression `collection[index]` provides unified subscript access across homogeneous [Arrays](../primitives/array.md), heterogeneous [Tuples](../primitives/tuple.md), and immutable [Strings](../primitives/string.md), represented in the AST as `Expression::ArrayAccess { span, array, index }` inside [`expressions.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs). By channeling element reads, mutable array writes, compound element updates, and prefix/postfix element mutations through a single high-precedence postfix operator, Solix enforces bounds safety and type consistency uniformly across every sequential container without exposing raw pointer arithmetic.

During compilation, [`parse_postfix`](../../../../crates/solix-compilation/src/phases/parser/parser.rs) binds `[index]` tightly to any primary or postfix expression so chained subscripts (`matrix[row][column]`), indexed method results (`get_items()[0]`), and field subscripts (`record.values[slot]`) associate strictly left-to-right. Pass 3 in [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs) verifies that `index` evaluates to an integer type (`E0203`), validates that the receiver is indexable (`E0221` `NonIndexableType`), checks constant tuple bounds statically (`E0252` `TupleIndexOutOfRange`), and computes the element type or reduced-rank array type.

> [!IMPORTANT]
> Array indexing is **always** bounds-checked at runtime using an unsigned range comparison `(index as u64) >= (length as u64)`, catching both negative subscripts and indices at or past `.length` with `R0004` (`IndexOutOfBounds`), while null receivers trap with `R0005` (`NullReferenceAccess`) in [Runtime Traps](../../runtime/errors/runtime_traps.md).

In bytecode emission and VM execution, `Expression::ArrayAccess` acts either as a value-producing r-value lowered to `OpCode::GetArray` or as an assignable l-value lowered to `OpCode::SetArray` (including read-modify-write sequences for `+=`, `++`, and `--`). Fast-path dispatch in [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs) accelerates `bool[]`, `int32[]`, `float64[]`, and reference arrays, while covariant reference writes invoke `execute_set_array_slow` to enforce runtime class compatibility (`R0027` `ArrayStoreMismatch`) and maintain deterministic Automatic Reference Counting (ARC).

## Syntax and Lexical Grammar

Indexing is parsed inside the postfix precedence tier immediately above unary prefix operators, sharing that tier with function calls, member access (`.`), scope resolution (`::`), and postfix increment/decrement (`++`, `--`).

```ebnf
array_access ::= postfix_expr "[" expression "]" ;
```

In [`lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), separated `[` and `]` tokens scan as `TokenKind::PunctuationOpenBracket` and `TokenKind::PunctuationCloseBracket`, whereas immediately adjacent `[]` with no whitespace or tokens between them scans as a single `TokenKind::PunctuationArrayBrackets` token. Inside `parse_postfix`, matching `PunctuationOpenBracket` initiates subscript parsing: if the next token is immediately `PunctuationCloseBracket` (for example `buffer[ ]` with whitespace), or if the cursor encounters `PunctuationArrayBrackets` (`buffer[]`), the parser aborts with `E0186` (`ExpectedExpressionInIndex`) in [Parser Errors](../../compilation/diagnostics/parser_errors.md).

Because `parse_postfix` wraps `expression` in an iterative loop, any valid `postfix_expr`—including nested subscripts (`grid[row][col]`), constructor results (`(new int32[4])[0]`), call results (`fetch_scores()[index]`), or member chains (`holder.items[slot]`)—can serve as the receiver, and any arbitrary `expression` can appear inside `[` and `]`. Missing the closing `]` triggers `E0163` (`ExpectedCloseBracket`) during delimiter recovery.

## Contextual Rules, Modifiers, and Type Semantics

Pass 3 evaluates `Expression::ArrayAccess` strictly left-to-right by typing the receiver `array` first and the subscript `index` second. If `index` does not resolve to a signed or unsigned integer primitive (`int8`..`int64` or `uint8`..`uint64`) and is not already `Type::Error`, the binder emits `E0203` (`TypeMismatch`) requiring an integer index.

Receiver typing branches according to the unwrapped semantic type of `array` in [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs). When the receiver is `Type::Array { element_type, depth }`, a single subscript decrements the rank by one (`depth > 1` yields `Type::Array { element_type, depth: depth - 1 }`, while `depth == 1` yields `element_type`). When the receiver is a typed `Type::Tuple(elements)`, an integer literal index (`LiteralValue::Int` or `LiteralValue::UInt`) is checked statically against `elements.len()`, returning the exact element type at that slot or emitting `E0252` (`TupleIndexOutOfRange`) when out of bounds; dynamic non-literal indices on typed tuples fall back to the first element type statically while untyped `tuple` yields `int32` statically and resolves element tags dynamically at runtime. When the receiver is `string` (`std.string`), indexing yields `char`. Any non-indexable receiver—such as scalar primitives, classes, interfaces, enums, or function pointers—emits `E0221` (`NonIndexableType`) in [Binder Errors](../../compilation/diagnostics/binder_errors.md).

> [!NOTE]
> `Expression::ArrayAccess` is one of the three syntactic l-values recognized by `Parser::is_lvalue` (alongside identifiers and member accesses). It is therefore valid on the left-hand side of `=`, compound assignments (`+=`, `-=`, `*=`, `/=`, `%=`), and prefix/postfix `++` and `--` when the receiver is a mutable array or tuple.

Modifier and context constraints apply through the container binding and target semantics. A `const` variable holding an array reference forbids reassigning the variable binding itself (`E0210` `CannotAssignToConst`), while subscript reads `const_arr[index]` remain valid in expressions; however, `array_access` is **not** classified as a compile-time constant expression by `is_constant_expression()`, so `arr[0]` cannot initialize a `const` declaration (`E0287` `InvalidExpressionInConstantContext`) or serve as a `switch` `case` constant (`E0225`). Because `ArrayAccess` is not in `is_valid_statement_expression`, a bare `items[0];` with no surrounding assignment or side effect is rejected as an invalid expression statement (`E0324` `InvalidExpressionStatement`).

## Ownership, Lowering, and Runtime Behavior

In the bytecode emitter ([`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs)), r-value `Expression::ArrayAccess` evaluates `array` into `r_arr`, evaluates `index` into `r_idx`, and emits `OpCode::GetArray` (`dst`, `r_arr`, `r_idx`) before freeing temporary operand registers. When `array[index]` appears inside `expr instanceof TargetType` and `array` has static type `Type::Tuple(_)`, the emitter specializes the check to `OpCode::TupleInstanceof` so runtime type queries inspect the tuple slot's dynamic tag rather than treating the slot as a class pointer.

L-value writes lower inside `emit_assignment` and unary increment/decrement emission. Plain assignments (`arr[idx] = val`) evaluate `array`, `index`, and `value` left-to-right, emit `ConvIToF` when storing an integer value into a floating-point array element, and emit `OpCode::SetArray` (`r_arr`, `r_idx`, `r_val`). Compound assignments (`arr[idx] += delta`) and `++`/`--` updates evaluate `r_arr` and `r_idx` once, read the current slot with `GetArray`, execute the typed arithmetic opcode (`AddI32`, `AddI64`, `AddF64`, etc.), and store the result back with `SetArray`.

Ownership semantics differ sharply between reads and writes under [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md). Because `is_borrowed_reference()` returns `true` for `Expression::ArrayAccess`, reading a reference element out of an array (`items[index]`) produces a borrowed register reference without immediately retaining on the read instruction; when that borrowed value is later bound to a local variable, stored into a field, or returned, the enclosing binding/return emitter inserts `OpCode::IncRef` so the container and the new owner share ownership safely. Conversely, when storing a newly produced (non-borrowed) reference temporary (`items[index] = new Widget()`) into an array slot via `SetArray`, the emitter emits `OpCode::DecRef` on `r_val` after the store (or transfers ownership via `FLAG_MOVE` in fast paths) so the temporary register does not leak its initial `rc = 1` allocation.

At runtime in [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs), `OpCode::GetArray` validates non-nullity (`R0005`), checks the `BlockHeader` tag nibble, and dispatches across `BlockTag::ArrayRef` (with dedicated fast paths for `bool[]`, `int32[]`, `float64[]`, and reference arrays), `BlockTag::String` (reading a single UTF-8 byte from `arr_offset + index` as `Value::I32` after unsigned bounds check against the string's 32-bit byte length), and `BlockTag::Tuple` (reading 16-byte `(tag, payload)` slots). `OpCode::SetArray` executes parallel bounds and null checks and, for object-reference arrays (`elem_type_tag >= 0x80`), validates covariant subtype compatibility (`is_instance_of`) via `execute_set_array_slow`—trapping with `R0027` (`ArrayStoreMismatch`) on invalid covariant stores, calling `inc_ref` on the stored object, and calling `dec_ref` on any overwritten non-null element. Both `GetArray` and `SetArray` are also eligible for native lowering in the [JIT Codegen](../../runtime/execution/jit/codegen.md) backend.

> [!WARNING]
> Indexing a `string` reads raw UTF-8 byte offsets rather than decoded Unicode scalar codepoints, and mutating a `string` via `text[0] = 'a'` is unsupported at runtime because `BlockTag::String` lacks a `SetArray` write path and falls into `execute_set_array_slow` rather than mutating immutable string data.

## Verified Examples and Anti-Patterns

The valid program below demonstrates read/write array indexing, nested matrix subscripting, compound assignment on array elements, tuple literal indexing, and read-only `string` character indexing inside `Main`.

```solix
package app.array_access_demo;

import solix.io.Console;

public class Main {
    public static int32 main() {
        int32[] counters = [10, 20, 30];
        counters[1] += 5;
        counters[2]++;

        int32[][] grid = [[1, 2], [3, 4]];
        int32 cell_value = grid[1][0];

        tuple<int32, string> pair = tuple(42, "Solix");
        int32 pair_code = pair[0];
        string pair_label = pair[1];
        char first_byte = pair_label[0];

        Console::println(counters[1] + counters[2] + cell_value + pair_code);
        Console::println(first_byte);
        return 0;
    }
}
```

The anti-pattern below illustrates the four primary compile-time and runtime mistakes associated with `collection[index]`: empty subscript syntax (`E0186`), non-indexable scalar receivers (`E0221`), non-integer index expressions (`E0203`), out-of-range constant tuple indices (`E0252`), and runtime array out-of-bounds traps (`R0004`).

```solix
// Anti-Pattern: malformed subscript, non-indexable type, bad index type, and out-of-range access
package app.array_access_invalid;

public class Main {
    public static int32 main() {
        int32[] values = [10, 20];
        // int32 empty_read = values[];         // E0186: ExpectedExpressionInIndex
        int32 scalar_value = 99;
        int32 bad_target = scalar_value[0];     // E0221: NonIndexableType
        int32 bad_index = values["zero"];       // E0203: TypeMismatch (index must be integer)

        tuple<int32, bool> record = tuple(1, true);
        int32 bad_slot = record[4];             // E0252: TupleIndexOutOfRange

        int32 runtime_trap = values[10];        // Compiles, traps at runtime with R0004
        return bad_target + bad_index + bad_slot + runtime_trap;
    }
}
```

Each invalid form triggers at its dedicated pipeline gate: empty brackets fail during parsing (`E0186`), invalid receivers, non-integer indices, and constant tuple out-of-range subscripts fail during Pass 3 binding (`E0221`, `E0203`, `E0252`), and dynamic out-of-bounds or null-receiver subscripts trap deterministically in the VM (`R0004`, `R0005`).

---

## References

### Uses / Redirects To
- [Array Primitive (`ElementType[]`)](../primitives/array.md) — Defines homogeneous array storage, covariance, and `.length` semantics.
- [Tuple Primitive (`tuple<...>`)](../primitives/tuple.md) — Defines heterogeneous tuple slot layout and static vs dynamic indexing behavior.
- [String Primitive (`string`)](../primitives/string.md) — Defines UTF-8 byte indexing semantics and string immutability.
- [Assignment Expressions](assignment.md) — Governs `=`, compound assignment operators, and l-value store lowering for `arr[idx]`.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Documents Pass 3 subscript validation and diagnostics (`E0203`, `E0221`, `E0252`).
- [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md) — Explains borrowed reads vs retained stores on reference array elements.
- [Runtime Trap Codes](../../runtime/errors/runtime_traps.md) — Specifies `R0004` (`IndexOutOfBounds`), `R0005` (`NullReferenceAccess`), and `R0027` (`ArrayStoreMismatch`).

### Used By / Referenced From
- [Expressions Index](README.md) — Lists all expression forms and postfix precedence tiers in Solix.
- [Expression Statement](../statements/expression_statement.md) — Explains why bare `arr[idx];` is rejected (`E0324`) while `arr[idx] = val;` and `arr[idx]++;` are valid.
- [Runtime ISA](../../runtime/execution/isa.md) — Specifies `OpCode::GetArray`, `OpCode::SetArray`, and `OpCode::TupleInstanceof` instruction encodings.
