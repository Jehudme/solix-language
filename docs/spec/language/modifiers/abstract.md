# Modifier: `abstract`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Normative contract for the `abstract` modifier (Inheritance Contract).

> [!NOTE]
> Category: **Inheritance Contract** | Permitted on: **Classes, class methods (bodyless)**

## 1. Syntax & Compatibility

```ebnf
modifier_list ::= "abstract" { modifier_kw } ;
```

* **Semantics:** Marks a class non-instantiable (`new` rejected) or a method bodyless (`;`), requiring concrete subclasses to `override` it.
* **Constraints:** Duplicate `abstract` on one declaration fails parsing (`DuplicateModifierOnDeclaration`); combining multiple access modifiers (`public private`) triggers `ConflictingVisibilityModifiers`.

## 2. Examples

```solix
`public abstract class Shape { public abstract float64 area(); }`
```

```solix
// Anti-Pattern -> invalid on destructor (~ClassName) or duplicated
// abstract abstract int32 duplicate_mod = 1;
```

---

## References

### Uses / Redirects To
- [Modifiers Index](README.md) — Parent modifiers overview.
- [Binder Errors](../../compilation/diagnostics/binder_errors.md) — Semantic modifier diagnostics.
- [Binder Type Hierarchy](../../compilation/pipeline/binder/type_hierarchy.md) — Inheritance & override validation.

### Used By / Referenced From
- [Modifiers Index](README.md) — Modifiers table.
- [Declarations Index](../statements/declarations/README.md) — Declarations using modifiers.
