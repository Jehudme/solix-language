# Primitive Type: `int64`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../../crates/solix-common/src/types.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Normative specification of the Solix `int64` built-in type (Signed 64-bit integer).

> [!NOTE]
> Memory width: **8 bytes** | VM Representation: **Immediate `Value::I64`**

## 1. Grammar & Type Contract

```ebnf
type_spec ::= "int64" | ... ;
```

* **Domain / Form:** `-2^63 ..= 2^63 - 1`
* **Semantics:** Full 64-bit signed integer supporting high-precision timestamps, sizes, and bitwise shifts (`0..=63`).

## 2. Example

```solix
package app.prim_int64;

public class Main {
    public static int32 main() {
        `int64 timestamp_ns = 1_000_000_000;`
        return 0;
    }
}
```

```solix
// Anti-Pattern -> type mismatch or invalid conversion (E0201 / E0210)
// int64 invalid_init = null; // invalid for non-nullable value primitives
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
