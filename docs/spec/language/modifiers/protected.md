# Modifier: `protected`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Normative contract for the `protected` modifier (Access Visibility).

> [!NOTE]
> Category: **Access Visibility** | Permitted on: **Class fields, methods, constructors**

## 1. Syntax & Compatibility

```ebnf
modifier_list ::= "protected" { modifier_kw } ;
```

* **Semantics:** Permits access within the declaring class and subclasses declared with `extends`.
* **Constraints:** Duplicate `protected` on one declaration fails parsing (`DuplicateModifierOnDeclaration`); combining multiple access modifiers (`public private`) triggers `ConflictingVisibilityModifiers`.

## 2. Examples

```solix
`protected void on_tick() {}`
```

```solix
// Anti-Pattern -> invalid on destructor (~ClassName) or duplicated
// protected protected int32 duplicate_mod = 1;
```

---

## References

### Uses / Redirects To
- [Modifiers Index](README.md) — Parent modifiers overview.
- [Binder Errors](../../compilation/diagnostics/binder_errors.md) — Semantic modifier diagnostics.
- [Binder Visibility Audit](../../compilation/pipeline/binder/visibility_audit.md) — Cross-package & member access checks.

### Used By / Referenced From
- [Modifiers Index](README.md) — Modifiers table.
- [Declarations Index](../statements/declarations/README.md) — Declarations using modifiers.
