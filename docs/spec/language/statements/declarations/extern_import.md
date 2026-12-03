# Extern Import Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Declares external-only dependency symbol import bound strictly against precompiled library AST metadata (`.slxast`) without re-compiling target sources.

> [!NOTE]
> Permitted Context: **Top of compilation unit (`extern import ...;`)**

## 1. Syntax (EBNF)

```ebnf
extern_import ::= "extern" "import" ident { ("." | "::") ident } [ ("." | "::") "*" ] [ "as" ident ] ";" ;
```

## 2. Example

```solix
extern import physics_lib.Body;
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Parent declarations group.
- [Static Type System](../../types.md) — Type annotations in declarations.
- [Import Declaration](import.md) — Standard module import syntax.
- [Dependency Solver](../../../compilation/dependency_system/solver.md) — Version/profile dependency graph resolution.

### Used By / Referenced From
- [Declarations Index](README.md) — Parent declarations group.
- [Statements Index](../README.md) — Top-level statement hierarchy.
