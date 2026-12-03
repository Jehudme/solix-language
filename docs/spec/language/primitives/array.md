# Primitive Type: `array` (`ElementType[]`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-runtime/src/objects/array.rs`](../../../../crates/solix-runtime/src/objects/array.rs), [`crates/solix-runtime/src/vm/fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Solix arrays are homogeneous, fixed-length, bounds-checked, ARC-managed heap aggregates written with postfix `[]` brackets (`ElementType[]`, `ElementType[][]`) and represented semantically as `Type::Array { element_type, depth }` in [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs). Rather than exposing an unguarded pointer or an unannotated `array` keyword, every array type tracks both its innermost `element_type` and its nesting `depth` (`1` for `int32[]`, `2` for `int32[][]`), allowing nested jagged arrays of arbitrary rank while preserving static element types.

Arrays are constructed either via explicit capacity allocation (`new ElementType[length_expr]`) or via bracketed/braced array literals (`[first_item, second_item]`, `[]`, or `{first_item, second_item}`), both parsed in [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs). During semantic analysis, [`resolve_type_annotation`](../../compilation/pipeline/binder/type_resolver.md) flattens nested `TypeAnnotation::Array` layers into a canonical `(element_type, depth)` pair, while [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs) checks length expressions (`E0250`, `E0299`), infers and widens literal element types (`E0203`), validates integer subscripts, and resolves `.length` to `int32`.

> [!IMPORTANT]
> Array types support covariant assignability across matching depths (`DerivedClass[]` is assignable to `BaseClass[]` when `source_depth == target_depth`). To preserve heap type soundness against covariant aliasing, the VM performs a dynamic `is_instance_of` store check on `SetArray` writes into object-reference arrays, trapping with `R0027` (`ArrayStoreMismatch`) if an incompatible subclass or unrelated instance is written.

At runtime, every array lives on the [Virtual Heap](../../runtime/memory/virtual_heap.md) under `BlockTag::ArrayRef` with an `8`-byte metadata payload header (`ARRAY_HEADER_PAYLOAD_SIZE = 8` in [`array.rs`](../../../../crates/solix-runtime/src/objects/array.rs)) storing the 32-bit element count, per-element byte stride (`1`, `2`, `4`, or `8`), optional element `vtable_id`, and `type_tag`. Primitive arrays pack elements densely (`1` byte for `bool`/`int8`/`uint8`/`char`, `4` bytes for `int32`/`uint32`/`float32`, `8` bytes for `int64`/`uint64`/`float64`), whereas reference arrays store `64`-bit heap addresses traced by ARC and the cycle collector.

## Syntax and Lexical Grammar

```ebnf
array_type     ::= base_type [ "(*)" "(" [ type_list ] ")" ] "[]" { "[]" } ;
array_creation ::= "new" type_annotation "[" expression "]" ;
array_literal  ::= "[]"
                 | "[" expression { "," expression } [ "," ] "]"
                 | "{" expression { "," expression } [ "," ] "}" ;
array_access   ::= postfix_expr "[" expression "]" ;
```

In [`lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), adjacent brackets `[]` are fused into a single `TokenKind::PunctuationArrayBrackets` token so type annotations and empty array literals (`[]`) scan cleanly without extra lookahead. In `parse_type_annotation()` inside [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), each trailing `[]` increments `depth` and wraps the `base_type` (including function-pointer types such as `int32(*)(int32)[]`). Note that `"array"` is not a primitive type keyword in [`tokens.rs`](../../../../crates/solix-common/src/tokens.rs); array types always append `[]` to an element type.

When parsing `new Type[size]` (`Expression::ArrayCreation`), omitting the size inside brackets (`new int32[]`) or omitting brackets after an array type triggers `E0108` (`ArrayAllocationRequiresSize`). Similarly, subscripting an expression with empty brackets (`scores[]`) fails in `parse_postfix()` with `E0186` (`ExpectedExpressionInIndex`). Notice that `[ ... ]` also introduces capture-list lambdas (`[captured_var](param) => ...`), which `is_lambda_with_captures_lookahead()` disambiguates by checking whether `]` is followed by `(`.

> [!TIP]
> Prefer square-bracket array literals (`[10, 20, 30]`) for idiomatic Solix code; empty `[]` parses directly as an empty `ArrayLiteral` whose element type defaults to `int32[]` unless contextually typed by its assignment target or parameter signature.

## Contextual Rules, Modifiers, and Type Semantics

`Type::Array { element_type, depth }` is a nullable reference type (`Type::is_reference_type() == true` and `Type::is_gc_managed_reference_type() == true`). Arrays are valid in local variables, parameters, return types, class fields, generic type arguments (for example `List<int32[]>`), `extern` and `native` FFI signatures (`char[]`, `int8[]`, `string[]`), and `null` comparisons (`== null`, `!= null`). Class fields of array type may carry visibility qualifiers, `static`, `const` (requiring a constant initializer per `E0287`), and [`weak`](../modifiers/weak.md) (recorded in `weak_field_offsets` rather than `reference_field_offsets`).

In [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), array creation (`new ElementType[size]`) verifies that `size` is a signed or unsigned integer (`E0250` `ArrayLengthNotInteger` otherwise) and rejects negative compile-time integer constants with `E0299` (`NegativeArrayLength`). Runtime negative sizes that are not compile-time constants pass semantic checks and trap at allocation time with `R0004` (`IndexOutOfBounds`). Array literals (`[first_item, second_item, ...]`) promote mixed numeric elements along the hierarchy `float64 > float32 > int64 > first_element_type`, coerce compatible literals, and verify mutual assignability for every element (`E0203` `TypeMismatch` otherwise).

Subscripting (`arr[index]`) requires an integer index (`E0203` `TypeMismatch` if non-integer). When `depth > 1`, `arr[index]` produces `Type::Array { element_type, depth: depth - 1 }`; when `depth == 1`, it produces `element_type`. Assigning `arr[index] = value` is valid for any mutable array element expression (`Expression::ArrayAccess` is a permitted L-value), whereas `arr.length` resolves strictly to a read-only `int32` property; attempting `arr::length` emits `E0227` (`InstanceAccessViaScopeResolution`), and attempting `arr.length = 5` emits `E0253` (`CannotAssignToReadOnly`). In [`switch`](../statements/control_flow/switch.md) statements, an array discriminant permits `case null:` comparisons because `Type::Array` is a reference type, while `instanceof` rejects arrays if either side is a non-array primitive (`E0270`).

Assignability in `Type::is_assignable_to()` checks exact rank equality (`source_depth == target_depth`) paired with recursive element assignability (`source_elem.is_assignable_to(target_elem, is_subtype)`). For reference element types, this enables array covariance across matching depths so `DerivedClass[]` assigns cleanly to `BaseClass[]`, whereas scalar arrays remain packed at their declared element stride inside `AllocArray`.

## Ownership, Lowering, and Runtime Behavior

Every array variable or class field stores an `8`-byte `Value::Ref` (or `Value::Null`) pointing into `VirtualHeap`. Because `Type::Array::is_gc_managed_reference_type()` returns `true`, class fields holding strong array references are recorded in `ClassLayout::reference_field_offsets` (`8`-byte stride, field type tag `12` in Pass 2 / `14` in [`object_model.rs`](../../compilation/pipeline/emitter/object_model.md)), and assignments or scope exits emit `IncRef` / `DecRef` instructions during [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md). Furthermore, because an array of objects or nested arrays (`Object[][]`) can participate in reference cycles, `BlockTag::ArrayRef` is included in `can_contain_references()` in [`layout.rs`](../../../../crates/solix-runtime/src/memory/layout.rs), and `get_outgoing_references()` in [`cycle_collector.rs`](../../../../crates/solix-runtime/src/memory/cycle_collector.rs) scans every `8`-byte element slot when `elem_byte_size == 8` and `element_type_tag == 0 || element_type_tag >= 13`.

During bytecode generation in [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), `new ElementType[size]` lowers to `OpCode::AllocArray` with `flags = type_tag` (`1..=13` for primitives/strings, `0x80 | (vtable_id & 0x7F)` for class/interface elements or `0x80` for nested arrays `depth > 1`) and `src2` carrying either the dense `elem_size` (`1`, `2`, `4`, or `8`) or the element `vtable_id` when `type_tag >= 0x80`. Array literals emit `LoadI32` for the literal length, `AllocArray`, and a sequence of `LoadI32` + `SetArray` instructions (emitting `DecRef` on non-borrowed reference temporaries after `SetArray` moves or retains them).

In the VM execution loop ([`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs)), `alloc_array_trap` allocates `8 + array_len * elem_size` bytes on `VirtualHeap` (trapping with `R0001` `OutOfMemory` on checked overflow or heap exhaustion) and writes the `8`-byte array payload header: `u32 array_len` at offset `+0`, `u8 elem_size` at `+4`, `u16 vtable_id` at `+5`, and `u8 type_tag` at `+7`. On `GetArray` and `SetArray`, the VM validates non-nullity (`R0005` `NullReferenceAccess`) and performs an unsigned bounds check `(index as u64) >= (array_len as u64)` (`R0004` `IndexOutOfBounds`). Fast paths optimize 1-byte `bool[]` (`META_BOOL_1B`), 4-byte `int32[]` (`META_I32_4B`), 8-byte `float64[]` (`META_F64_8B`), and reference arrays—including loop-fill optimization (`try_complete_array_fill_loop`) and `FLAG_MOVE` ownership transfers—while `execute_set_array_slow` validates `vtable_id` compatibility on covariant object arrays (`R0027` `ArrayStoreMismatch`), retains new references, and releases overwritten elements.

## Verified Examples and Anti-Patterns

The valid example below demonstrates `new ElementType[size]` allocation, inferred and nested array literals (`int32[][]`), `.length` iteration, bounds-checked read/write indexing, and `null` array checks inside `Main`.

```solix
package app.prim_array;

import solix.io.Console;

public class Main {
    public static int32 sum_matrix(int32[][] matrix) {
        if (matrix == null) {
            return 0;
        }
        int32 total = 0;
        for (int32 row_index = 0; row_index < matrix.length; row_index++) {
            int32[] current_row = matrix[row_index];
            for (int32 col_index = 0; col_index < current_row.length; col_index++) {
                total += current_row[col_index];
            }
        }
        return total;
    }

    public static int32 main() {
        int32[] scores = [10, 20, 30];
        int32[] scratch = new int32[2];
        scratch[0] = scores[1];
        scratch[1] = scores[2];

        int32[][] grid = [scores, scratch];
        int32 grand_total = Main::sum_matrix(grid);
        Console::println(grand_total);
        return 0;
    }
}
```

Omitting the size in `new int32[]`, passing a negative or non-integer length, mixing incompatible types in an array literal, or indexing with a non-integer expression fails at parse or bind time, while runtime out-of-bounds or invalid covariant stores trap in the VM.

```solix
// Anti-Pattern: missing allocation size, negative length, mixed literal, and bad index
package app.prim_array_invalid;

public class BrokenArrays {
    public static int32 main() {
        int32[] missing_len = new int32[];          // E0108: ArrayAllocationRequiresSize
        int32[] negative_len = new int32[-4];       // E0299: NegativeArrayLength
        int32[] bad_len_type = new int32["ten"];    // E0250: ArrayLengthNotInteger
        int32[] mixed = [10, "twenty"];             // E0203: TypeMismatch in array literal
        int32 invalid_read = mixed["0"];            // E0203: TypeMismatch (index must be integer)
        return 0;
    }
}
```

Every mistake above is caught statically (`E0108` during parsing; `E0299`, `E0250`, and `E0203` during Pass 3 type checking); at runtime, indexing `scores[99]` or `scores[-1]` raises `R0004` (`IndexOutOfBounds`), indexing `null` raises `R0005` (`NullReferenceAccess`), and writing an incompatible subclass into a covariantly aliased class array raises `R0027` (`ArrayStoreMismatch`).

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Indexes `array` (`ElementType[]`) among the built-in heap reference primitives.
- [Static Type System](../types.md) — Defines `Type::Array` depth flattening and covariant assignability.
- [Array Creation Expression](../expressions/array_creation.md) — Specifies `new ElementType[length]` syntax and capacity checks.
- [Array Literal Expression](../expressions/array_literal.md) — Details `[...]` and `{...}` literal parsing and type promotion.
- [Array & String Indexing](../expressions/array_access.md) — Documents `arr[index]` read/write semantics and bounds traps.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Verifies `E0250`, `E0299`, and literal compatibility rules.
- [Cycle Collector](../../runtime/memory/cycle_collector.md) — Explains `BlockTag::ArrayRef` traversal during Bacon & Rajan cycle sweeps.
- [Runtime Traps](../../runtime/errors/runtime_traps.md) — Documents `R0004` (`IndexOutOfBounds`), `R0005` (`NullReferenceAccess`), and `R0027` (`ArrayStoreMismatch`).

### Used By / Referenced From
- [Primitives Index](README.md) — Summarizes `array` (`ElementType[]`) memory layout and semantics.
- [Static Type System](../types.md) — References `Type::Array` rank and covariance rules.
- [Literal Expression](../expressions/literal.md) — Contrasts scalar literals with array literal inference.
- [Array Creation Expression](../expressions/array_creation.md) — Relies on `Type::Array` element tags and dense sizing.
- [Array & String Indexing](../expressions/array_access.md) — Delegates rank-reduction and element typing to `Type::Array`.
