# Primitive Type: `uint8`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../../crates/solix-common/src/types.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Normative specification of the Solix `uint8` built-in type (Unsigned 8-bit byte integer).

> [!NOTE]
> Memory width: **1 byte** | VM Representation: **Immediate `Value::I32`**

## 1. Grammar & Type Contract

```ebnf
type_spec ::= "uint8" | ... ;
```

* **Domain / Form:** `0 ..= 255`
* **Semantics:** Unsigned byte value; literals `0..=255` coerce contextually without explicit cast.

## 2. Example

```solix
package app.prim_uint8;

public class Main {
    public static int32 main() {
        `uint8 alpha = 255;`
        return 0;
    }
}
```

```solix
// Anti-Pattern -> type mismatch or invalid conversion (E0201 / E0210)
// uint8 invalid_init = null; // invalid for non-nullable value primitives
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
