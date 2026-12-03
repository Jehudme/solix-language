# Language Architecture

| Field | Value |
| :--- | :--- |
| **Tier** | Architecture |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/`](../../crates/solix-compilation/src/phases/), [`crates/solix-common/src/tokens.rs`](../../crates/solix-common/src/tokens.rs), [`crates/solix-common/src/types.rs`](../../crates/solix-common/src/types.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
The Language Architecture defines Solix's statically typed, class-oriented surface grammar, semantic type system, modifier rules, declaration forms, control flow, and expression semantics compiled to 64-bit register bytecode and executed under deterministic ARC memory management.

> [!IMPORTANT]
> Solix separates static namespace/type lookup (`::`) from instance member access (`.`), requires explicit `package` and `class Main` structure without top-level bare statements, and enforces deterministic RAII destructors (`~ClassName()`).

---

## Structural Decomposition

```mermaid
flowchart TD
    Lang["Language Architecture"] --> Lex["Lexical Grammar"]
    Lang --> Types["Static Type System"]
    Lang --> Prims["Primitives (16 types)"]
    Lang --> Mods["Modifiers (13 qualifiers)"]
    Lang --> Stmts["Statements"]
    Lang --> Exprs["Expressions (20 forms)"]
    Stmts --> ExprStmt["Expression Statements"]
    Stmts --> Decls["Declarations (14 forms)"]
    Stmts --> Ctrl["Control Flow (16 forms)"]
```

* **Lexical Foundation:** Identifiers, literals, comments, operators, delimiters, and keyword tables defined in [`tokens.rs`](../../crates/solix-common/src/tokens.rs) and [`phases/lexing/`](../../crates/solix-compilation/src/phases/lexing/).
* **Type & Modifier Model:** Fixed-width signed/unsigned integers, IEEE floats, `bool`, `char`, `string`, fixed/homogeneous arrays, typed tuples, classes, interfaces, enums, generic templates, function pointers (`delegate`/`fn`), and orthogonal visibility/dispatch/storage modifiers.
* **Structured Statements & Expressions:** Module/type/member declarations (`package`, `import`, `extern import`, `alias`, `class`, `interface`, `enum`, `field`, `method`, `variable`, `constructor`, `destructor`, `operator`, `generic`), structured control flow with deterministic `try`/`catch`/`finally` unwinding, and 20 value-producing expression forms.

---

## References

### Uses / Redirects To
- [Language Specifications Index](../spec/language/README.md) — Entrypoint into lexical, type, primitive, modifier, statement, and expression specs.
- [Compilation Architecture](compilation.md) — How source syntax is parsed, bound, monomorphized, optimized, and lowered.
- [Runtime VM Architecture](runtime.md) — Runtime value representation, virtual dispatch, ARC lifetime, and exception unwinding.
- [Variables & Types Tutorial](../guide/04_variables_and_types.md) — Introductory showcase of primitives and variables.
- [Control Flow Tutorial](../guide/05_control_flow.md) — Showcase of branching, loops, and jumps.
- [Classes & OOP Tutorial](../guide/06_classes_and_oop.md) — Showcase of classes, interfaces, constructors, and destructors.
- [Memory & ARC Tutorial](../guide/07_memory_and_arc.md) — Showcase of deterministic ownership and `weak` references.
- [Error Handling Tutorial](../guide/08_error_handling.md) — Showcase of exceptions and `try`/`catch`/`finally`.
- [Functions & Lambdas Tutorial](../guide/09_functions_and_lambdas.md) — Showcase of methods, function pointers, and closures.
- [Generics Tutorial](../guide/10_generics.md) — Showcase of generic types and functions.

### Used By / Referenced From
- [Architectures Index](README.md) — Top-level architecture hub.
- [Language Specifications Index](../spec/language/README.md) — Child specification tree.
- [Hello World Tutorial](../guide/03_hello_world.md) — First Solix program walkthrough.
- [Wiki Generator Specification](../spec/toolchain/tools/wiki_generator.md) — Highlights Language docs in the offline portal.
- [Source Mapping Input Specification](../spec/compilation/inputs/source_mapping.md) — Maps `.slx` source files into compiler inputs.
