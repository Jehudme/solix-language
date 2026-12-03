# Declarations Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs), [`crates/solix-compilation/src/phases/parser/statements/modules.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/modules.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Solix organizes every named entity, namespace binding, type definition, class member, operator overload, generic blueprint, and local binding across `14` distinct declaration forms modeled in [`modules.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/modules.rs), [`declarations.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs), and [`control_flow.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs). Together these constructs divide cleanly into four structural tiers: compilation-unit module headers (`package`, `import`, `extern import`, `alias`), nominal type definitions (`class`, `interface`, `enum`), class and module members (`field`, `method`, `constructor`, `destructor`, `operator`), and parameterization or block-scoped bindings (`generic` parameters and local `variable` declarations).

Separating declarations by lexical context allows Solix to uphold unambiguous file structure, modular visibility boundaries, and deterministic memory layout without forward-header boilerplate. Top-level compilation units (`ProgramAst`) segregate the single optional `package` directive (`E0111`, `E0112`), preamble `import` / `extern import` directives (`E0113`), `alias` definitions, and top-level `Declaration` nodes (`class`, `interface`, `enum`, free `method` functions, and global `field` variables). Class bodies accept strictly `ClassMember` declarations (`field`, `method`, `constructor`, `destructor`, `operator`, and nested `class`, `interface`, `enum`), rejecting loose executable statements (`E0128`), while interface bodies accept only parameter/return signatures (`E0125`–`E0127`). Inside function and method blocks, only local `VariableDeclaration` statements are valid, blocking nested classes, interfaces, enums, methods, and operators (`E0114`–`E0116`, `E0118`, `E0119`, `E0123`).

> [!IMPORTANT]
> Every declaration modifier (`public`, `private`, `protected`, `internal`, `static`, `const`, `virtual`, `override`, `abstract`, `final`, `inline`, `extern`, `weak`, `native`) is checked against per-declaration allowlists in `ParserState::validate_modifiers` and semantic binder passes; consult [Modifiers Index](../../modifiers/README.md) for the complete compatibility matrix.

Across compilation, declarations drive symbol discovery, type checking, library API export, and runtime layout construction. During parsing, `ParserState::parse_modifiers` collects leading qualifiers and rejects invalid modifier combinations (`E0172`–`E0175`, `E0185`, `E0196`–`E0200`). In semantic binding, Pass 1 ([Symbol Discovery](../../../compilation/pipeline/binder/symbol_discovery.md)) enforces root-package ownership (`E0326`), registers package namespaces and imports (`E0232`, `E0321`), validates type aliases (`E0230`, `E0231`), and captures generic blueprints; Pass 2 ([Type Hierarchy](../../../compilation/pipeline/binder/type_hierarchy.md)) computes superclass inheritance chains, `ClassLayout` field offsets, and vtable dispatch indices; Pass 3 ([Type Checking](../../../compilation/pipeline/binder/type_checking.md)) verifies member bodies, override signatures, and local variable initialization (`E0272`); and [API Export](../../../compilation/pipeline/emitter/api_export.md) serializes public declarations and aliases into `.slxast` payloads for downstream packages.

## Declaration Forms

| Declaration | Valid Context & Key Constraints |
| :--- | :--- |
| [Package Declaration](package.md) | First statement in compilation unit (`package path.to.pkg;`; at most once per file, zero modifiers, validated against `manifest.yaml` root package via `E0326`). |
| [Import Declaration](import.md) | Top of compilation unit before type/function declarations (`import pkg.Symbol [as LocalAlias];` or `import pkg.*;`; zero modifiers). |
| [Extern Import Declaration](extern_import.md) | Top of compilation unit before type/function declarations (`extern import pkg.Symbol;`; resolves precompiled `.slxast` dependencies on demand). |
| [Type Alias Declaration](alias.md) | Top-level compilation unit (`alias Name [<Params>] = TargetType;`; zero modifiers; resolved transparently without new runtime identity). |
| [Class Declaration](class.md) | Top-level compilation unit or nested inside a class (`public`, `internal`, `abstract`, `final`, `extern`; single `extends`, multiple `implements`). |
| [Interface Declaration](interface.md) | Top-level compilation unit or nested inside a class (`public`, `internal`, `extern`; multiple `extends`, signature-only methods). |
| [Enum Declaration](enum.md) | Top-level compilation unit or nested inside a class (`public`, `internal`; comma-separated variants with optional integer constants). |
| [Field Declaration](field.md) | Top-level global variable or inside `class` body (`public`, `protected`, `private`, `internal`, `static`, `const`, `weak`, `extern`). |
| [Method & Function Declaration](method.md) | Top-level free function or inside `class` / `interface` (`static`, `virtual`, `override`, `abstract`, `final`, `inline`, `native`, `extern`, visibility). |
| [Local Variable Declaration](variable.md) | Inside any executable statement block (`[const] Type name [= expr];`; forbidden as solitary branch/loop body via `E0120`). |
| [Constructor Declaration](constructor.md) | Inside `class` body (`public`, `protected`, `private`, `internal`, `inline`, `extern`; optional `: super(...)` chaining, no return type). |
| [Destructor Declaration](destructor.md) | Inside `class` body (`~ClassName() { ... }`; at most one per class, zero modifiers, zero parameters). |
| [Operator Overload Declaration](operator.md) | Inside `class` body (`public`, `inline`; overloads arithmetic, comparison, bitwise, increment/decrement, and index operators). |
| [Generic Type & Method Parameters](generic.md) | Parameter list `<ParamType : BoundOne + BoundTwo>` (or variadic `...`) on `class`, `interface`, `alias`, and `method` declarations. |

---

## References

### Uses / Redirects To
- [Package Declaration](package.md) — Specifies compilation-unit namespace declaration and root-package ownership enforcement (`E0326`).
- [Import Declaration](import.md) — Specifies lexical symbol and wildcard imports, `as` aliasing, and visibility rules.
- [Extern Import Declaration](extern_import.md) — Specifies on-demand external dependency resolution backed by precompiled `.slxast` metadata.
- [Type Alias Declaration](alias.md) — Specifies concrete and generic type synonyms, cycle checks (`E0230`), and API export behavior.
- [Class Declaration](class.md) — Specifies nominal ARC-managed reference classes, inheritance, and member layout.
- [Interface Declaration](interface.md) — Specifies polymorphic interface contracts and multi-interface inheritance.
- [Enum Declaration](enum.md) — Specifies nominal integer-backed enumeration types and variant access (`Enum::Variant`).
- [Field Declaration](field.md) — Specifies top-level global and class static/instance field storage and `weak` references.
- [Method & Function Declaration](method.md) — Specifies free functions, class/interface methods, dispatch modifiers, and default/variadic parameters.
- [Local Variable Declaration](variable.md) — Specifies block-scoped `[const]` variable bindings and definite-assignment rules.
- [Constructor Declaration](constructor.md) — Specifies object initialization, `: super(...)` chaining, and `@ctor` emission.
- [Destructor Declaration](destructor.md) — Specifies deterministic ARC teardown (`~ClassName()`) and destructor safety restrictions.
- [Operator Overload Declaration](operator.md) — Specifies class operator overloading (`@op_<token>`) and binary/unary signatures.
- [Generic Type & Method Parameters](generic.md) — Specifies bounded and variadic generic parameters and monomorphization blueprints.

### Used By / Referenced From
- [Statements Index](../README.md) — Organizes declarations as one of Solix's three core statement families.
- [Modifiers Index](../../modifiers/README.md) — Maps the `14` visibility, storage, dispatch, and FFI modifiers onto the declarations listed here.
- [Language Architecture](../../../../architecture/language.md) — References this index for the complete catalog of `14` Solix declaration constructs.
- [Classes & OOP Guide](../../../../guide/06_classes_and_oop.md) — Directs readers to this index for normative declaration rules.
