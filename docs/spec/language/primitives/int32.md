# Primitive Type: `int32`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../../crates/solix-common/src/types.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Normative specification of the Solix `int32` built-in type (Signed 32-bit integer).

> [!NOTE]
> Memory width: **4 bytes** | VM Representation: **Immediate `Value::I32`**

## 1. Grammar & Type Contract

```ebnf
type_spec ::= "int32" | ... ;
```

* **Domain / Form:** `-2_147_483_648 ..= 2_147_483_647`
* **Semantics:** Default integer literal type and `main()` return type in Solix; triggers `RuntimeErrorCode::DivisionByZero` (`R0002`) on `/ 0` or `% 0`.

## 2. Example

```solix
package app.prim_int32;

public class Main {
    public static int32 main() {
        `int32 count = 42;`
        return 0;
    }
}
```

```solix
// Anti-Pattern -> type mismatch or invalid conversion (E0201 / E0210)
// int32 invalid_init = null; // invalid for non-nullable value primitives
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
