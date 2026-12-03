# Expressions Specifications Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The Expressions subsystem specifies all `21` value-producing syntactic forms in Solix together with the operator precedence ladder, associativity rules, evaluation order, type-checking invariants, and bytecode lowering contracts that govern computation inside executable code blocks. Every expression AST node defined in [`expressions.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs) tracks an exact byte [`Span`](../../compilation/inputs/spans_and_tokens.md) and resolves deterministically to a concrete compile-time [`Type`](../types.md), spanning primary constants and symbol lookups, unary and binary operators, assignments, explicit conversions, object and array allocations, member and static scope lookups, and first-class callables.

Solix designs its expression grammar around unambiguous operator separation, strict left-to-right operand evaluation, and explicit value-versus-reference lifetimes. Rather than overloading a single dot operator for namespaces, enums, static members, and instance fields, Solix partitions static/namespace resolution (`::`) cleanly from instance member access (`.`) at both the AST and semantic levels. Numeric scalars remain unboxed 64-bit values governed by lossless widening and contextual literal narrowing rather than implicit lossy promotions, while standalone expression statements are gated by Pass 3 side-effect validation (`E0324`) in [Expression Statement](../statements/expression_statement.md) so pure expressions cannot execute silently and discard results by mistake.

Mechanically, [`ParserState`](../../compilation/pipeline/parser.md) parses expressions using a `12`-tier recursive-descent precedence climber bounded by `MAXIMUM_EXPRESSION_DEPTH = 32` (`E0148`): assignment (`=`, `+=`, `-=`, `*=`, `/=`, `%=`, right-associative), ternary conditional (`?:`, right-associative), logical OR (`||`), logical AND (`&&`), bitwise OR (`|`), bitwise XOR (`^`), bitwise AND (`&`), equality (`==`, `!=`), relational comparison and `instanceof` (`<`, `<=`, `>`, `>=`, `instanceof`), bit shifts (`<<`, `>>`), additive (`+`, `-`), multiplicative (`*`, `/`, `%`), prefix unary (`!`, `-`, `+`, `~`, `++`, `--`, right-associative), postfix (`()`, `<Types>()`, `.`, `::`, `[]`, postfix `++`/`--`, left-associative), and primary atoms. During Pass 3 semantic analysis, [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) populates `node_types` and `resolved_symbols`, checks definite assignment (`E0272`) and `const`/read-only mutability (`E0210`, `E0253`), and lowers validated AST nodes through the [Bytecode Emitter](../../compilation/pipeline/emitter/bytecode_emitter.md) into register-based 64-bit instructions with deterministic Automatic Reference Counting (`IncRef`/`DecRef`) barriers for heap references.

> [!NOTE]
> Expression typing rules build directly on the [Static Type System](../types.md) and [Lexical Grammar](../lexical.md), while compiler implementers inspecting AST traversal and code generation should pair these pages with [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md), [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md), and the [Runtime VM ISA](../../runtime/execution/isa.md).

> [!IMPORTANT]
> When an expression appears directly as a statement inside a block, it **MUST** produce an observable side effect (`MethodCall`, `Assignment`, `NewInstance`, `ArrayCreation`, `Block`, prefix/postfix `++`/`--`, or a `Ternary` whose both arms carry side effects); standalone pure expressions fail compilation with `E0324` (`InvalidExpressionStatement`).

## Expression Forms

| Expression | Purpose |
| :--- | :--- |
| [Literal Expressions](literal.md) | Numeric (`42`, `0xFF`, `0b1010`, `3.14`), `string`, `char`, `bool` (`true`/`false`), and `null` constants. |
| [Identifier Expression](identifier.md) | Refers to an in-scope local parameter, variable, field, function, class, enum, or contextual `super` symbol. |
| [Unary Expressions](unary.md) | Prefix logical, bitwise, and numeric operators (`!`, `-`, `+`, `~`, `++`, `--`) and postfix `++` / `--`. |
| [Binary Expressions](binary.md) | Precedence-ordered arithmetic (`+`, `-`, `*`, `/`, `%`), shifts (`<<`, `>>`), bitwise (`&`, `\|`, `^`), comparison (`==`, `!=`, `<`, `<=`, `>`, `>=`), and short-circuit logical (`&&`, `||`) operators. |
| [Assignment Expressions](assignment.md) | Right-associative value store to mutable local, field, static, or array targets (`=`, `+=`, `-=`, `*=`, `/=`, `%=`); rejected on `const` and read-only targets. |
| [Ternary Conditional Expression](ternary.md) | Short-circuit conditional expression `condition ? true_branch : false_branch` requiring compatible branch types. |
| [Explicit Cast Expression](cast.md) | Explicit compile-time and runtime checked type conversion `cast(expr, TargetType)` for scalar conversions or class downcasting. |
| [Instanceof Expression](instanceof.md) | Evaluates at runtime (`bool`) whether an object reference implements or inherits from `TargetType`. |
| [Sizeof Expression](sizeof.md) | Returns the compile-time byte storage size (`int32`) of a primitive type or value layout (`sizeof(TargetType)`). |
| [Default Value Expression](default.md) | Produces the canonical zero or `null` default value for any type annotation (`default(int32)` -> `0`, `default(string)` -> `null`). |
| [Function & Method Call Expression](call.md) | Invokes free functions, instance methods, static methods, generic calls (`func_name<TargetType>(args)`), closures, or function pointers. |
| [Instance Member Access (`.`)](member_access.md) | Accesses an instance field, `.length` property, tuple slot, or method on an object expression; enforces `E0226` (`StaticAccessViaDot`) if used on `static` fields. |
| [Static Scope Resolution (`::`)](scope_resolution.md) | Accesses namespace paths, static fields, static methods, `const` class constants, or enum variants via `Owner::member`; rejects instance access via `::` (`E0227`, `E0263`). |
| [Object Instantiation (`new Class(args)`)](instantiation.md) | Allocates a new `VirtualHeap` object initialized to `rc = 1` and invokes the matching constructor. |
| [`this` Receiver Expression](this.md) | Refers to the active instance object inside constructors, destructors, instance methods, and operators (disallowed in `static` and free functions). |
| [`super` Base Class Reference](super.md) | Invokes a superclass constructor (`: super(args)`) or overridden superclass method implementation (`super.method(args)`); invalid if class has no `extends` superclass. |
| [Array Creation Expression (`new Type[len]`)](array_creation.md) | Allocates a zero-initialized heap array of length `len` (`int32 >= 0`; negative compile-time constants fail with `E0299`, runtime faults trap with `R0004`). |
| [Array Literal Expression (`[first, second, third]`)](array_literal.md) | Allocates and populates a homogeneous `ElementType[]` heap array inferred from element types or target context. |
| [Array & String Indexing (`array[index]`)](array_access.md) | Reads or writes (when target of assignment or `++`/`--`) indexed array elements, tuple slots, or reads string `char` elements with runtime bounds checks (`R0004`). |
| [Function Pointer Expression](function_pointer.md) | Typed uncaptured callable value matching `ReturnType(*)(ParamTypes)` syntax; passes function index without heap closure allocation. |
| [Lambda & Closure Expression](lambda.md) | Anonymous inline callable `[captures](params) => expr_or_block` or `(params) => expr`; zero-capture lambdas encode as allocation-free `Value::FnPtr`. |

---

## References

### Uses / Redirects To
- [Literal Expressions](literal.md) — Numeric, `string`, `char`, `bool`, and `null` constant parsing, contextual narrowing, and constant-pool emission.
- [Identifier Expression](identifier.md) — Unqualified symbol resolution, definite assignment checks, and register or static lowering.
- [Unary Expressions](unary.md) — Prefix and postfix unary operator precedence, numeric boundary rules, and mutation lowering.
- [Binary Expressions](binary.md) — Precedence-ordered arithmetic, bitwise, comparison, and short-circuit logical operations.
- [Assignment Expressions](assignment.md) — Right-associative simple and compound assignments with mutability and ARC barrier rules.
- [Ternary Conditional Expression](ternary.md) — Short-circuit conditional evaluation and branch type reconciliation.
- [Explicit Cast Expression](cast.md) — Scalar conversion and runtime-checked reference downcasting semantics.
- [Instanceof Expression](instanceof.md) — Runtime vtable/itable subtyping predicate semantics.
- [Sizeof Expression](sizeof.md) — Compile-time byte-size evaluation for Solix types.
- [Default Value Expression](default.md) — Canonical zero and `null` default value synthesis.
- [Function & Method Call Expression](call.md) — Overload resolution, generic call instantiation, virtual dispatch, and callable invocation.
- [Instance Member Access (`.`)](member_access.md) — Instance field, `.length`, tuple slot, and method lookup semantics.
- [Static Scope Resolution (`::`)](scope_resolution.md) — Namespace, static member, `const` field, and enum variant resolution.
- [Object Instantiation (`new Class(args)`)](instantiation.md) — Heap allocation, `rc = 1` initialization, and constructor dispatch.
- [`this` Receiver Expression](this.md) — Active instance receiver binding in constructors, destructors, instance methods, and operators.
- [`super` Base Class Reference](super.md) — Superclass constructor chaining and non-virtual base method dispatch.
- [Array Creation Expression (`new Type[len]`)](array_creation.md) — Dynamic heap array allocation and element-tag sizing.
- [Array Literal Expression (`[first, second, third]`)](array_literal.md) — Inline homogeneous array allocation and element population.
- [Array & String Indexing (`array[index]`)](array_access.md) — Indexed element read/write access across arrays, tuples, and strings.
- [Function Pointer Expression](function_pointer.md) — Uncaptured callable pointer typing and zero-allocation `Value::FnPtr` lowering.
- [Lambda & Closure Expression](lambda.md) — Explicit-capture closure syntax, type inference, and synthesized function lowering.
- [Static Type System](../types.md) — Defines expression result typing, implicit widening, and assignability contracts.

### Used By / Referenced From
- [Language Specifications Index](../README.md) — Indexes expressions as one of the core normative divisions of the language specification.
- [Expression Statement](../statements/expression_statement.md) — Evaluates side-effecting expression forms and enforces `E0324` statement validity.
- [Control Flow Index](../statements/control_flow/README.md) — Consumes boolean predicates and value subexpressions inside branches, loops, switches, and returns.
