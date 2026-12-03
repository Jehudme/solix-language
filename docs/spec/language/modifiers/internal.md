# Modifier: `internal`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Normative contract for the `internal` modifier (Access Visibility).

> [!NOTE]
> Category: **Access Visibility** | Permitted on: **Free functions, classes, interfaces, enums, fields, methods, constructors**

## 1. Syntax & Compatibility

```ebnf
modifier_list ::= "internal" { modifier_kw } ;
```

* **Semantics:** Restricts symbol accessibility strictly to translation units sharing the same compiled root package (`package_statement.md`).
* **Constraints:** Duplicate `internal` on one declaration fails parsing (`DuplicateModifierOnDeclaration`); combining multiple access modifiers (`public private`) triggers `ConflictingVisibilityModifiers`.

## 2. Examples

```solix
`internal class CacheHelper {}`
```

```solix
// Anti-Pattern -> invalid on destructor (~ClassName) or duplicated
// internal internal int32 duplicate_mod = 1;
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
