# Primitive Type: `string`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../../crates/solix-common/src/types.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Normative specification of the Solix `string` built-in type (Immutable UTF-8 ARC heap string).

> [!NOTE]
> Memory width: **Heap reference (ARC)** | VM Representation: **ARC `Value::String` (`BlockTag::String`)**

## 1. Grammar & Type Contract

```ebnf
type_spec ::= "string" | ... ;
```

* **Domain / Form:** Quoted literal `"..."`
* **Semantics:** Built-in immutable string type supporting `+` concatenation, indexing `[index]`, `.length()`, and `solix::core::String` methods.

## 2. Example

```solix
package app.prim_string;

public class Main {
    public static int32 main() {
        `string label = "solix";`
        return 0;
    }
}
```

```solix
// Anti-Pattern -> type mismatch or invalid conversion (E0201 / E0210)
// string invalid_init = null; // invalid for non-nullable value primitives
```

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Sibling primitives table.
- [Static Type System](../types.md) — Type compatibility & coercion rules.
- [Runtime Value Model](../../runtime/execution/value_model.md) — 64-bit VM tagged representation.
- [Solixlib String](../../solixlib/core/string.md) — Standard library methods on `string`.

### Used By / Referenced From
- [Primitives Index](README.md) — Parent primitives group.
- [Static Type System](../types.md) — Type grammar.
- [Literal Expression](../expressions/literal.md) — Literal type inference.
