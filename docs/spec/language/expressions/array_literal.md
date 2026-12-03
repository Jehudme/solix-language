# Array Literal Expression (`[first_item, second_item]`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The array literal expression constructs and populates a heap-allocated homogeneous [Array](../primitives/array.md) inline from a comma-separated sequence of element expressions, represented in the AST as `Expression::ArrayLiteral { span, elements }`. Rather than requiring two steps—allocating capacity with [Array Creation](array_creation.md) and assigning each slot individually—array literals express small tables, test vectors, jagged row lists, and empty array placeholders concisely while still lowering to the exact same bounds-checked, ARC-managed `BlockTag::ArrayRef` representation at runtime.

In [`parse_primary`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), Solix recognizes three surface spellings for `Expression::ArrayLiteral`: empty brackets `[]`, bracketed element lists `[first_item, second_item]`, and braced element lists `{first_item, second_item}`. Because `[` also begins capture-list [Lambda Expressions](lambda.md) such as `[captured_var](param) => expr`, the parser runs `is_lambda_with_captures_lookahead()` whenever it encounters `[` so bracketed arrays never conflict syntactically with closure capture lists.

> [!NOTE]
> An empty array literal `[]` defaults to `int32[]` when evaluated without target context, but when assigned directly to a typed variable, field, parameter, or return slot (such as `string[] names = [];` or `uint8[] flags = [];`), Pass 3 contextual coercion adapts its type to match the expected `ElementType[]`.

During semantic analysis in [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), Pass 3 infers a unified element type across non-empty elements via numeric promotion (`float64` > `float32` > `int64` > first element's type), validates mutual element assignability (`E0203`), and applies contextual literal narrowing when initializing typed target arrays such as `uint8[]` or `float32[]`. During code generation in [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), the emitter emits one `OpCode::AllocArray` allocation followed by unrolled `LoadI32` + `OpCode::SetArray` stores evaluated strictly left-to-right.

## Syntax and Lexical Grammar

Array literals belong to the primary expression grammar and are valid wherever an expression is expected, including nested inside other array literals (`[[1, 2], [3, 4]]`).

```ebnf
array_literal ::= "[]"
                | "[" [ expression { "," expression } ] "]"
                | "{" [ expression { "," expression } ] "}" ;
```

In [`lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), empty `[]` with no intervening whitespace produces a single `TokenKind::PunctuationArrayBrackets` token. Inside `parse_primary`, if `PunctuationArrayBrackets` is not immediately followed by `(`, it yields `Expression::ArrayLiteral { elements: Vec::new() }`. When `parse_primary` sees `[` (`TokenKind::PunctuationOpenBracket`), it first calls `is_lambda_with_captures_lookahead()` to scan to the matching `]` (aborting lookahead on `;`, `{`, `}`, or EOF) and check whether `(` follows `]`. If `(` does not follow, `parse_primary` parses zero or more comma-separated expressions into `ArrayLiteral` until `]` (`E0163` `ExpectedCloseBracket` if omitted). When `parse_primary` sees `{` (`TokenKind::PunctuationOpenBrace`) in expression position, it likewise parses zero or more comma-separated expressions until `}` (`E0161` `ExpectedCloseBrace` if omitted).

> [!TIP]
> Trailing commas after the final element are **not** accepted by the element loop in `parse_primary` (`[1, 2,]` triggers `E0103` `ExpectedExpression` when parsing after `,`). Always omit trailing commas and prefer square-bracket syntax (`[first_item, second_item]`) over braced literals (`{first_item, second_item}`) for idiomatic Solix code.

## Contextual Rules, Modifiers, and Type Semantics

Pass 3 evaluates `Expression::ArrayLiteral` in two distinct phases inside [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs). First, it determines a candidate `element_type`: if `elements` is empty, `element_type` starts as `int32`; otherwise, it evaluates `elements[0]` and scans every element left-to-right, promoting `element_type` upward if any element evaluates to `float64` (highest priority), `float32` (when `element_type` is not `float64`), or `int64` (when `element_type` is not floating-point). Second, it verifies that every element is mutually compatible with `element_type` (`elem_type.is_assignable_to(element_type)`, `element_type.is_assignable_to(elem_type)`, or `is_literal_compatible_with_type(elem, element_type)`), calling `coerce_literal_node_type()` on compatible literals and emitting `E0203` (`TypeMismatch`) when an element is incompatible (such as mixing `int32` and `string` in `[10, "twenty"]`).

When an array literal initializes a variable (`uint8[] bytes = [1, 255];`), field, parameter default, assignment target, or return statement with an expected single-rank array type (`Type::Array { element_type, depth: 1 }`), `is_literal_compatible_with_type()` and `coerce_literal_node_type()` check every element recursively against `element_type` and rewrite both the element AST node types and the outer `ArrayLiteral` node type to the target array type. This enables integer literals within range (`-128..=127` for `int8`, `0..=255` for `uint8`, etc.) and numeric literals into `float32[]` or `float64[]` to construct narrower packed arrays directly without explicit `cast(...)` on every element, and allows `[]` to adapt to any `ElementType[]` target.

> [!IMPORTANT]
> Recursive contextual literal coercion in `coerce_literal_node_type()` applies to `depth == 1` target array types; for nested jagged array targets (`uint8[][]`) or class-typed arrays mixing sibling subclasses, ensure element expressions carry compatible types or declare typed sub-arrays explicitly.

Because `ArrayLiteral` is not included in `is_constant_expression()`, array literals cannot serve as `const` field or `const` local initializers (`E0287` `InvalidExpressionInConstantContext`) or `switch` case constants (`E0225`). Similarly, `ArrayLiteral` is not in `is_valid_statement_expression()`, so a bare `[1, 2, 3];` statement triggers `E0324` (`InvalidExpressionStatement`) in [Binder Errors](../../compilation/diagnostics/binder_errors.md).

## Ownership, Lowering, and Runtime Behavior

In [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), `Expression::ArrayLiteral` lowers cleanly into a heap allocation followed by sequential element population. First, the emitter allocates a temporary register `r_len`, emits `OpCode::LoadI32` with `elements.len()`, queries the bound `Type::Array { element_type, depth }` from `node_types`, resolves `type_tag`, `elem_size`, and `vtable_id` (using `0x80` for `depth > 1` or class/interface elements), and emits `OpCode::AllocArray` into `dst`. Empty literals `[]` emit only `LoadI32 0` and `AllocArray`, skipping element stores entirely.

For non-empty literals, the emitter allocates a reusable index register `r_idx` and iterates `elements` in source order (`0..elements.len()`). For each element, it emits the element expression into `r_val`, loads the constant index into `r_idx` via `LoadI32`, and emits `OpCode::SetArray` (`dst`, `r_idx`, `r_val`). Because each element expression is evaluated sequentially from index `0` upward before its `SetArray` store, side effects in element expressions occur strictly left-to-right.

Under [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md), `ArrayLiteral` returns `true` from `is_reference_expr()` and `false` from `is_borrowed_reference()`, meaning the newly constructed array starts with strong reference count `rc = 1` owned by the destination register. For each element inside the literal, if the element's semantic type `is_reference_type()` and `!is_borrowed_reference(elem)` (for example `[new Item(1), new Item(2)]` or nested `[[1, 2], [3, 4]]`), the emitter emits `OpCode::DecRef` on `r_val` immediately after `SetArray` so the array retains its own element reference while the temporary expression register drops its temporary `rc = 1` reference. At runtime in [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs), `AllocArray` and `SetArray` allocate on `VirtualHeap`, enforce heap capacity (`R0001`), and trace reference elements during deallocation and cycle collection.

## Verified Examples and Anti-Patterns

The valid program below illustrates inferred and contextually narrowed array literals, empty `[]` initialization, nested jagged literals, reference element construction inside literals, and numeric widening (`float64` promotion).

```solix
package app.array_literal_demo;

import solix.io.Console;

public class Label {
    public string text;

    public Label(string initial_text) {
        this.text = initial_text;
    }
}

public class Main {
    public static int32 main() {
        uint8[] byte_mask = [1, 128, 255];
        float64[] weights = [1, 2.5, 4];
        string[] empty_tags = [];
        int32[][] matrix = [[1, 2], [3, 4]];
        Label[] labels = [new Label("alpha"), new Label("beta")];

        Console::println(byte_mask[2]);
        Console::println(weights[1]);
        Console::println(empty_tags.length + matrix[1][0]);
        Console::println(labels[0].text);
        return 0;
    }
}
```

The anti-pattern below highlights four invalid uses of array literals: trailing commas (`E0103`), incompatible element types (`E0203`), out-of-range element literals during `uint8[]` narrowing (`E0203`), and using an array literal in a `const` initializer (`E0287`) or as a standalone statement (`E0324`).

```solix
// Anti-Pattern: trailing comma, mixed element types, out-of-range literal, const context, bare statement
package app.array_literal_invalid;

public class Main {
    public static int32 main() {
        // int32[] trailing = [1, 2,];         // E0103: ExpectedExpression
        int32[] mixed = [10, "twenty"];        // E0203: TypeMismatch
        uint8[] overflow = [10, 300];          // E0203: TypeMismatch (300 exceeds uint8)
        // const int32[] immutable = [1, 2];   // E0287: InvalidExpressionInConstantContext
        [1, 2, 3];                             // E0324: InvalidExpressionStatement
        return mixed.length + overflow.length;
    }
}
```

Each invalid form is rejected statically before bytecode emission, preventing malformed array allocations or silent element truncation from reaching the VM.

---

## References

### Uses / Redirects To
- [Array Primitive (`ElementType[]`)](../primitives/array.md) — Defines homogeneous array typing, numeric promotion, and runtime storage layout.
- [Array Creation Expression (`new ElementType[size]`)](array_creation.md) — Companion array allocation form for runtime-computed capacities.
- [Lambda & Closure Expression](lambda.md) — Explains `[captures](params) => body` disambiguation against `[elements]` array literals.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Documents Pass 3 array literal inference, literal narrowing, and `E0203` checks.
- [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md) — Explains reference-element retention and temporary `DecRef` cleanup after `SetArray`.
- [Virtual Heap](../../runtime/memory/virtual_heap.md) — Documents `BlockTag::ArrayRef` allocation and `R0001` (`OutOfMemory`) limits.

### Used By / Referenced From
- [Expressions Index](README.md) — Lists all expression forms in Solix.
- [Variable Declaration](../statements/declarations/variable.md) — Supplies contextual target types that narrow literal element types and empty `[]`.
- [Runtime ISA](../../runtime/execution/isa.md) — Specifies `OpCode::AllocArray` and `OpCode::SetArray` emitted by array literals.
