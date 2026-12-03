# Modifier: `final`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Normative contract for the `final` modifier (Inheritance Lock).

> [!NOTE]
> Category: **Inheritance Lock** | Permitted on: **Classes, instance methods**

## 1. Syntax & Compatibility

```ebnf
modifier_list ::= "final" { modifier_kw } ;
```

* **Semantics:** Prevents a class from being extended (`extends`) or a `virtual`/`override` method from being further overridden (`pass2_type_hierarchy.rs`).
* **Constraints:** Duplicate `final` on one declaration fails parsing (`DuplicateModifierOnDeclaration`); combining multiple access modifiers (`public private`) triggers `ConflictingVisibilityModifiers`.

## 2. Examples

```solix
`public final class ImmutableToken {}`
```

```solix
// Anti-Pattern -> invalid on destructor (~ClassName) or duplicated
// final final int32 duplicate_mod = 1;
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
