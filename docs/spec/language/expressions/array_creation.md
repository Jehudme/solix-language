# Array Creation Expression (`new ElementType[size]`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), [`crates/solix-runtime/src/vm/fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The array creation expression `new ElementType[size]` dynamically allocates a fixed-length, zero-initialized homogeneous [Array](../primitives/array.md) on the [Virtual Heap](../../runtime/memory/virtual_heap.md), represented in the AST as `Expression::ArrayCreation { span, element_type, size }`. Unlike [Array Literals](array_literal.md), which materialize small compile-time sequences of element expressions, `new ElementType[size]` computes capacity dynamically at runtime, making it the primary mechanism for sizing buffers, pre-allocating jagged multi-dimensional grids (`new int32[][row_count]`), and instantiating generic element buffers inside specialized classes or methods.

Parsing inside [`parse_primary`](../../../../crates/solix-compilation/src/phases/parser/parser.rs) disambiguates `new ElementType[size]` from [Object Instantiation](instantiation.md) (`new ClassName(args)`) based on the delimiter following the parsed type annotation. After `parse_type_annotation()` reads `ElementType`—including qualified paths (`pkg::Widget`), generic specializations (`Box<int32>`), function pointers (`int32(*)(int32)`), or nested array types (`int32[]`)—an immediate `[` parses the mandatory length expression, whereas omitting `[size]` on an array type triggers `E0108` (`ArrayAllocationRequiresSize`).

> [!IMPORTANT]
> Dynamic array creation **always** allocates a single contiguous array of length `size` zero-initialized to canonical defaults (`0`, `0.0`, `false`, `'\0'`, or `null` for reference elements); multi-dimensional syntax such as `new int32[][rows]` allocates an outer array of `null` `int32[]` references whose inner rows must be allocated separately.

During semantic binding and bytecode emission, Pass 3 in [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs) verifies that `size` has an integer type (`E0250`), folds constant size expressions to reject negative compile-time lengths (`E0299`), and wraps `element_type` into `Type::Array { element_type, depth }`. The emitter in [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) lowers the expression to a single `OpCode::AllocArray` instruction carrying the element's packed `type_tag`, element byte stride, and optional `vtable_id` for class-typed element arrays.

## Syntax and Lexical Grammar

Array creation is a primary expression introduced by the `new` keyword and parsed eagerly before postfix operations such as immediate element indexing (`(new int32[4])[0]`).

```ebnf
array_creation ::= "new" type_annotation "[" expression "]" ;
```

Because `parse_type_annotation()` greedily consumes trailing `[]` tokens (`TokenKind::PunctuationArrayBrackets`) as part of `element_type`, writing `new int32[8]` first parses `Primitive(Int32)` and then matches `[` (`TokenKind::PunctuationOpenBracket`) for the length `8`. Writing `new int32[][8]` parses `Array { element_type: Int32, depth: 1 }` as `element_type` and then matches `[` for outer length `8`, producing `int32[][]`.

Conversely, if a developer writes `new int32[]` with no bracketed size expression, `parse_type_annotation()` consumes the `[]` as `TypeAnnotation::Array`, leaving no `[` token afterward; `parse_primary` detects `matches!(inst_type, TypeAnnotation::Array { .. })`, records `E0108` (`ArrayAllocationRequiresSize`), and emits a recovery `ArrayCreation` node of length `0` to continue parsing subsequent statements. Similarly, writing `new int32[ ]` with an empty bracket pair fails immediately with `E0108`, while missing the closing `]` triggers `E0163` (`ExpectedCloseBracket`), and following a non-array type with neither `[` nor `(` triggers `E0170` (`ExpectedConstructorCallOrSize`) in [Parser Errors](../../compilation/diagnostics/parser_errors.md).

## Contextual Rules, Modifiers, and Type Semantics

In [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), `Expression::ArrayCreation` resolves `element_type` via `resolve_type_annotation()` and evaluates `size` left-to-right. If `size` does not evaluate to a signed or unsigned integer primitive (`int8`..`int64`, `uint8`..`uint64`) and is not `Type::Error`, the binder emits `E0250` (`ArrayLengthNotInteger`). When `size` is an integer, the binder invokes `evaluate_integer_constant(size)`, which folds integer literals, unary `+`/`-`/`~`, and integer arithmetic/bitwise/shift expressions; if that folded compile-time value is strictly less than `0`, Pass 3 emits `E0299` (`NegativeArrayLength`) in [Binder Errors](../../compilation/diagnostics/binder_errors.md). Non-constant expressions that evaluate to a negative value at runtime pass compilation and trap inside `OpCode::AllocArray` with `R0004` (`IndexOutOfBounds`).

> [!NOTE]
> `new ElementType[0]` is completely legal in Solix: both compile-time constant `0` and runtime `0` allocate a valid zero-length heap array whose `.length` equals `0` and whose every subscript traps with `R0004`.

The resulting expression type flattens nested array annotations: if `element_type` resolves to `Type::Array { element_type: inner, depth }`, `ArrayCreation` yields `Type::Array { element_type: inner, depth: depth + 1 }`; otherwise it yields `Type::Array { element_type, depth: 1 }`. Valid element types include all scalar primitives (except `void` in practice, though `TypeAnnotation` parses any type), `string`, classes, interfaces, enums, tuples, function pointers (`new int32(*)(int32)[4]`), and generic type parameters inside monomorphized classes or methods. Because `ArrayCreation` performs heap allocation, it is classified as a valid standalone expression statement by `is_valid_statement_expression()`, though discarding the result immediately releases the newly allocated buffer under ARC. It is **not** a compile-time constant expression (`is_constant_expression() == false`), so it cannot initialize `const` fields or `const` local variables (`E0287` `InvalidExpressionInConstantContext`).

## Ownership, Lowering, and Runtime Behavior

In [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), `Expression::ArrayCreation` evaluates `size` into register `r_size`, resolves active generic type substitutions from the enclosing monomorphized context (`enclosing_class` or `function.symbol`), and computes the element `type_tag`, byte stride (`elem_size`), and `vtable_id`. Scalar primitives encode dense byte strides: `1` byte for `int8`, `uint8`, `bool`, and `char`; `2` bytes for `int16` and `uint16`; `4` bytes for `int32`, `uint32`, and `float32`; and `8` bytes for `int64`, `uint64`, `float64`, `string` (`type_tag = 13`), tuples, function pointers, nested arrays (`depth > 1`, `type_tag = 0x80`), and class/interface references (`type_tag >= 0x80`).

When `type_tag >= 0x80` and `vtable_id > 0` (class or interface element arrays), `OpCode::AllocArray` packs `vtable_id` into `src2` so the runtime stores the target element class identity in the array's 8-byte payload header (`u16 vtable_id` at payload offset `+5`). That header metadata enables `OpCode::SetArray` to enforce covariant array store safety at runtime (`R0027` `ArrayStoreMismatch`). Every freshly allocated array starts on `VirtualHeap` with `BlockTag::ArrayRef`, strong reference count `rc = 1` in its 8-byte [Object Layout](../../runtime/memory/object_layout.md) `BlockHeader`, and all payload bytes zero-initialized.

Because `is_reference_expr()` returns `true` and `is_borrowed_reference()` returns `false` for `Expression::ArrayCreation`, the allocated `Value::Ref` is treated as an owned value (`rc = 1`). Assigning it to a local variable transfers or retains ownership cleanly while [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md) schedules `OpCode::DecRef` on scope exit or exception unwinding. When `rc` drops to zero, the [Virtual Heap](../../runtime/memory/virtual_heap.md) deallocator releases any non-null strong reference elements when `type_tag == 0 || type_tag >= 13` and `elem_size == 8`, and the [Cycle Collector](../../runtime/memory/cycle_collector.md) traces `BlockTag::ArrayRef` blocks containing object or nested-array references.

> [!TIP]
> Because `new int32[count]` allocates zero-filled primitive memory in a single `AllocArray` trap without per-element `SetArray` instructions, prefer `new ElementType[count]` over building large arrays element-by-element whenever initial values are uniform zeros or `null`.

At execution time in [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs), `OpCode::AllocArray` reads `r_size`, traps with `R0004` (`IndexOutOfBounds`) if `raw_len < 0`, computes `8 + array_len * elem_size` with checked arithmetic, and calls `alloc_array_trap`, which traps with `R0001` (`OutOfMemory`) if the allocation exceeds the configured heap capacity or overflows `usize`.

## Verified Examples and Anti-Patterns

The valid program below allocates primitive, reference, and multi-dimensional jagged arrays using runtime capacities and demonstrates that reference slots start at `null` while scalar slots start at zero.

```solix
package app.array_creation_demo;

import solix.io.Console;

public class Entry {
    public int32 code;

    public Entry(int32 initial_code) {
        this.code = initial_code;
    }
}

public class Main {
    public static int32 main() {
        int32 capacity = 3;
        int32[] counts = new int32[capacity];
        Entry[] entries = new Entry[2];
        int32[][] rows = new int32[][2];

        rows[0] = new int32[2];
        rows[1] = new int32[0];
        rows[0][1] = 15;

        if (entries[0] == null) {
            entries[0] = new Entry(counts[0] + rows[0][1]);
        }

        Console::println(entries[0].code);
        Console::println(rows[1].length);
        return 0;
    }
}
```

The anti-pattern below demonstrates every static and runtime failure mode for `new ElementType[size]`: omitting the size expression (`E0108`), using a non-integer size (`E0250`), supplying a compile-time negative constant size (`E0299`), using `new` inside a `const` initializer (`E0287`), and computing a negative size at runtime (`R0004`).

```solix
// Anti-Pattern: missing size, non-integer size, negative constant, const context, runtime negative
package app.array_creation_invalid;

public class Main {
    public static int32 compute_offset() {
        return -3;
    }

    public static int32 main() {
        // int32[] missing_size = new int32[];       // E0108: ArrayAllocationRequiresSize
        int32[] bad_length_type = new int32[true];   // E0250: ArrayLengthNotInteger
        int32[] neg_const = new int32[-5];           // E0299: NegativeArrayLength
        // const int32[] fixed = new int32[4];       // E0287: InvalidExpressionInConstantContext

        int32 dynamic_size = Main::compute_offset();
        int32[] runtime_trap = new int32[dynamic_size]; // Compiles, traps at runtime with R0004
        return bad_length_type.length + neg_const.length + runtime_trap.length;
    }
}
```

Parse-time errors (`E0108`) and Pass 3 binder errors (`E0250`, `E0299`, `E0287`) halt compilation with clear source diagnostics, while runtime negative capacities (`runtime_trap`) or heap-exhausting sizes fail safely in `OpCode::AllocArray` with `R0004` or `R0001`.

---

## References

### Uses / Redirects To
- [Array Primitive (`ElementType[]`)](../primitives/array.md) — Specifies array type representation, element packing, and covariance rules.
- [Array Literal Expression (`[first_item, second_item]`)](array_literal.md) — Alternative inline array construction syntax with inferred element types.
- [Object Instantiation (`new ClassName(args)`)](instantiation.md) — Companion `new` expression form for class constructors.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Details `E0250` and `E0299` size validation in Pass 3.
- [Virtual Heap](../../runtime/memory/virtual_heap.md) — Documents heap allocation mechanics and `R0001` (`OutOfMemory`) limits.
- [Runtime Trap Codes](../../runtime/errors/runtime_traps.md) — Specifies `R0001` (`OutOfMemory`) and `R0004` (`IndexOutOfBounds`).

### Used By / Referenced From
- [Expressions Index](README.md) — Parent catalog of Solix expression constructs.
- [Array, Tuple & String Indexing (`collection[index]`)](array_access.md) — Reads and mutates slots allocated by `new ElementType[size]`.
- [Runtime ISA](../../runtime/execution/isa.md) — Specifies the `OpCode::AllocArray` instruction encoding emitted for array creation.
