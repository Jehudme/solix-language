# Primitive Type: `char`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../../crates/solix-common/src/types.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Normative specification of the Solix `char` built-in type (8-bit / Unicode character code unit).

> [!NOTE]
> Memory width: **1 byte (char scalar)** | VM Representation: **Immediate `Value::Char`**

## 1. Grammar & Type Contract

```ebnf
type_spec ::= "char" | ... ;
```

* **Domain / Form:** Single-quoted literal `'A'`
* **Semantics:** Single-character literal supporting standard escapes (`'\n'`, `'\u{0041}'`).

## 2. Example

```solix
package app.prim_char;

public class Main {
    public static int32 main() {
        `char marker = 'S';`
        return 0;
    }
}
```

```solix
// Anti-Pattern -> type mismatch or invalid conversion (E0201 / E0210)
// char invalid_init = null; // invalid for non-nullable value primitives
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
