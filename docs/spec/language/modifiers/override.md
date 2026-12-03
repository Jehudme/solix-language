# Modifier: `override`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Normative contract for the `override` modifier (Dynamic Dispatch).

> [!NOTE]
> Category: **Dynamic Dispatch** | Permitted on: **Instance methods**

## 1. Syntax & Compatibility

```ebnf
modifier_list ::= "override" { modifier_kw } ;
```

* **Semantics:** Declares an implementation replacing a `virtual` or `abstract` superclass/interface method with signature validation.
* **Constraints:** Duplicate `override` on one declaration fails parsing (`DuplicateModifierOnDeclaration`); combining multiple access modifiers (`public private`) triggers `ConflictingVisibilityModifiers`.

## 2. Examples

```solix
`public override void render() {}`
```

```solix
// Anti-Pattern -> invalid on destructor (~ClassName) or duplicated
// override override int32 duplicate_mod = 1;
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
