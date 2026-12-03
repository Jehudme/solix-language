# Modifier: `inline`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Normative contract for the `inline` modifier (Optimizer Hint).

> [!NOTE]
> Category: **Optimizer Hint** | Permitted on: **Free functions, methods, constructors, operators**

## 1. Syntax & Compatibility

```ebnf
modifier_list ::= "inline" { modifier_kw } ;
```

* **Semantics:** Signals compiler `ast_inliner` to expand eligible bodies at call sites under optimization levels `>= 1`.
* **Constraints:** Duplicate `inline` on one declaration fails parsing (`DuplicateModifierOnDeclaration`); combining multiple access modifiers (`public private`) triggers `ConflictingVisibilityModifiers`.

## 2. Examples

```solix
`public inline int32 clamp_zero(int32 val) { return val < 0 ? 0 : val; }`
```

```solix
// Anti-Pattern -> invalid on destructor (~ClassName) or duplicated
// inline inline int32 duplicate_mod = 1;
```

---

## References

### Uses / Redirects To
- [Modifiers Index](README.md) — Parent modifiers overview.
- [Binder Errors](../../compilation/diagnostics/binder_errors.md) — Semantic modifier diagnostics.
- [AST Inliner Optimizer](../../compilation/pipeline/optimizer/ast_inliner.md) — Inlining heuristics and thresholds.

### Used By / Referenced From
- [Modifiers Index](README.md) — Modifiers table.
- [Declarations Index](../statements/declarations/README.md) — Declarations using modifiers.
