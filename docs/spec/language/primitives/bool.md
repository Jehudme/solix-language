# Primitive Type: `bool`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../../crates/solix-common/src/types.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Normative specification of the Solix `bool` built-in type (Boolean truth value).

> [!NOTE]
> Memory width: **1 byte** | VM Representation: **Immediate `Value::Bool`**

## 1. Grammar & Type Contract

```ebnf
type_spec ::= "bool" | ... ;
```

* **Domain / Form:** `true` or `false`
* **Semantics:** Strictly typed truth value for `if`, `while`, `for`, `do..while`, `assert`, `!`, `&&`, and `||` (integers do not implicitly coerce to `bool`).

## 2. Example

```solix
package app.prim_bool;

public class Main {
    public static int32 main() {
        `bool is_ready = true;`
        return 0;
    }
}
```

```solix
// Anti-Pattern -> type mismatch or invalid conversion (E0201 / E0210)
// bool invalid_init = null; // invalid for non-nullable value primitives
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
