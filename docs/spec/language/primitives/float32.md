# Primitive Type: `float32`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../../crates/solix-common/src/types.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Normative specification of the Solix `float32` built-in type (Single-precision IEEE 754 float).

> [!NOTE]
> Memory width: **4 bytes** | VM Representation: **Immediate `Value::F64` (32-bit float semantics)**

## 1. Grammar & Type Contract

```ebnf
type_spec ::= "float32" | ... ;
```

* **Domain / Form:** `±3.4028235e38`
* **Semantics:** Single-precision floating-point type supporting numeric literal contextual coercion (`0.5`).

## 2. Example

```solix
package app.prim_float32;

public class Main {
    public static int32 main() {
        `float32 speed = 12.5;`
        return 0;
    }
}
```

```solix
// Anti-Pattern -> type mismatch or invalid conversion (E0201 / E0210)
// float32 invalid_init = null; // invalid for non-nullable value primitives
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
