# Primitive Type: `void`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../../crates/solix-common/src/types.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Normative specification of the Solix `void` built-in type (Unit / empty return type).

> [!NOTE]
> Memory width: **0 bytes** | VM Representation: **Unit return**

## 1. Grammar & Type Contract

```ebnf
type_spec ::= "void" | ... ;
```

* **Domain / Form:** N/A (not instantiable)
* **Semantics:** Permitted exclusively as method/function/function-pointer return types (`void work()`); prohibited for variable or field declarations (`E02xx`).

## 2. Example

```solix
package app.prim_void;

public class Main {
    public static int32 main() {
        `public static void log_msg() { return; }`
        return 0;
    }
}
```

```solix
// Anti-Pattern -> type mismatch or invalid conversion (E0201 / E0210)
// void invalid_init = null; // invalid for non-nullable value primitives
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
