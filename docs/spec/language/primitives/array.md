# Primitive Type: `array`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../../crates/solix-common/src/types.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Normative specification of the Solix `array` built-in type (Homogeneous heap-allocated array (`Type[]`)).

> [!NOTE]
> Memory width: **ARC reference** | VM Representation: **ARC `Value::Array` (`BlockTag::ArrayRef`)**

## 1. Grammar & Type Contract

```ebnf
type_spec ::= "array" | ... ;
```

* **Domain / Form:** `[e1, e2]` or `new Type[len]`
* **Semantics:** Bounds-checked dynamic homogeneous array of arbitrary nesting depth (`int32[][]`); out-of-bounds traps with `R0004`.

## 2. Example

```solix
package app.prim_array;

public class Main {
    public static int32 main() {
        `int32[] scores = [10, 20, 30];`
        return 0;
    }
}
```

```solix
// Anti-Pattern -> type mismatch or invalid conversion (E0201 / E0210)
// array invalid_init = null; // invalid for non-nullable value primitives
```

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Sibling primitives table.
- [Static Type System](../types.md) — Type compatibility & coercion rules.
- [Runtime Value Model](../../runtime/execution/value_model.md) — 64-bit VM tagged representation.
- [Array Creation Expression](../expressions/array_creation.md) — `new Type[len]` allocation.
- [Array Access Expression](../expressions/array_access.md) — Bounds-checked indexing.

### Used By / Referenced From
- [Primitives Index](README.md) — Parent primitives group.
- [Static Type System](../types.md) — Type grammar.
- [Literal Expression](../expressions/literal.md) — Literal type inference.
