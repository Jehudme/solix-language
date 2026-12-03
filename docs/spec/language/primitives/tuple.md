# Primitive Type: `tuple`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../../crates/solix-common/src/types.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Normative specification of the Solix `tuple` built-in type (First-class heterogeneous tuple).

> [!NOTE]
> Memory width: **8-byte ARC handle** | VM Representation: **ARC `Value::Tuple` (`BlockTag::Tuple`)**

## 1. Grammar & Type Contract

```ebnf
type_spec ::= "tuple" | ... ;
```

* **Domain / Form:** `(a, b)` or `tuple(a, b)`
* **Semantics:** Fixed-arity ordered heterogeneous tuple typed as `tuple<T1, T2>` or `(T1, T2)`.

## 2. Example

```solix
package app.prim_tuple;

public class Main {
    public static int32 main() {
        `(int32, bool) pair = (10, true);`
        return 0;
    }
}
```

```solix
// Anti-Pattern -> type mismatch or invalid conversion (E0201 / E0210)
// tuple invalid_init = null; // invalid for non-nullable value primitives
```

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Sibling primitives table.
- [Static Type System](../types.md) — Type compatibility & coercion rules.
- [Runtime Value Model](../../runtime/execution/value_model.md) — 64-bit VM tagged representation.

### Used By / Referenced From
- [Primitives Index](README.md) — Parent primitives group.
- [Static Type System](../types.md) — Type grammar.
- [Literal Expression](../expressions/literal.md) — Literal type inference.
