# Static Type System

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Specifies Solix's type annotations, nominal vs value/reference categories, subtyping rules, contextual literal inference, and namespace-qualified type path rules.

> [!IMPORTANT]
> Inside any type annotation, qualified module paths **MUST** use `::` (`solix::collections::List<int32>`), never `.` (`DotNotAllowedInTypePath` -> `E01xx`).

## 1. Type Grammar (EBNF)

```ebnf
type_annotation ::= base_type [ "(*)" "(" [ type_list ] ")" ] { "[]" } ;
base_type       ::= primitive_kw
                  | "tuple" [ "<" type_list ">" ]
                  | "(" type_list ")"
                  | qualified_ident [ "<" type_list ">" ] ;
qualified_ident ::= ident { "::" ident } ;
type_list       ::= type_annotation { "," type_annotation } ;
```

## 2. Type Categories & Rules

| Category | Examples | Storage & Semantics |
| :--- | :--- | :--- |
| **Value Primitives** | `bool`, `char`, `int8..int64`, `uint8..uint64`, `float32`, `float64` | Immediate 64-bit VM registers; copied by value; never `null`. |
| **Reference Built-ins** | `string`, `Type[]`, `tuple` | Heap-allocated on `VirtualHeap` under ARC (`BlockTag::String`, `ArrayRef`, `Tuple`). |
| **Nominal Reference Types** | `class`, `interface`, generics (`Box<int32>`) | Single class inheritance (`extends`), multi-interface conformance (`implements`); nullable (`null`). |
| **Enum Types** | `enum Color { Red, Green }` | Nominal integer/variant enumeration; accessed via `Color::Red`. |
| **Callable Function Pointers** | `int32(*)(int32, int32)` | Uncaptured function pointer or zero-capture lambda reference. |

* **Implicit vs Explicit Conversions:** Context-typed numeric literals (`uint8 alpha = 255;`) narrow cleanly when in range; implicit widening requires matching signed/float compatibility without silent lossy truncation; explicit conversions use `cast(expr, TargetType)`.

## 3. Examples

```solix
package app.types_demo;

public class Main {
    public static int32 apply_op(int32(*handler)(int32), int32 input_val) {
        return handler(input_val);
    }

    public static int32 main() {
        uint8 byte_mask = 255;
        int32[] values = [10, 20, 30];
        return apply_op((item) => item + cast(byte_mask, int32), values[0]);
    }
}
```

```solix
// Anti-Pattern -> DotNotAllowedInTypePath / type mismatch (E0201)
// solix.core.String invalid_type = "bad";
```

---

## References

### Uses / Redirects To
- [Primitives Index](primitives/README.md) — Built-in primitive type specifications.
- [Class Declaration](statements/declarations/class.md) — Nominal reference class types.
- [Interface Declaration](statements/declarations/interface.md) — Structural/nominal interface contracts.
- [Enum Declaration](statements/declarations/enum.md) — Enumerated variant types.
- [Alias Declaration](statements/declarations/alias.md) — Parameterized and concrete type aliases.
- [Generic Declaration](statements/declarations/generic.md) — Parametric generic type arguments.
- [Function Pointer Expression](expressions/function_pointer.md) — `Ret(*)(Params)` callable type semantics.
- [Binder Type Resolver](../compilation/pipeline/binder/type_resolver.md) — Compile-time type resolution.
- [Runtime Value Model](../runtime/execution/value_model.md) — Tagged 64-bit runtime value representation.

### Used By / Referenced From
- [Language Specs Index](README.md) — Parent specification index.
- [Primitives Index](primitives/README.md) — Concrete primitive subtypes.
- [Cast Expression](expressions/cast.md) — `cast(expr, Type)` target type.
- [Instanceof Expression](expressions/instanceof.md) — `expr instanceof Type` check.
- [Binder Type Checking](../compilation/pipeline/binder/type_checking.md) — Assignment & call compatibility checks.
- [Variables & Types Guide](../../guide/04_variables_and_types.md) — Introductory tutorial.
