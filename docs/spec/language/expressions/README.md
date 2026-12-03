# Expressions Specifications Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Index of all 21 value-producing expressions and operator precedence groups in Solix.

## Expression Forms

| Expression | Purpose |
| :--- | :--- |
| [Literal Expressions](literal.md) | Numeric (`42`, `0xFF`, `0b1010`, `3.14`), `string`, `char`, `bool` (`true`/`false`), and `null` constants. |
| [Identifier Expression](identifier.md) | Refers to an in-scope local parameter, variable, field, class, enum, or `super` symbol. |
| [Unary Expressions](unary.md) | Prefix logical/bitwise/numeric negation (`!`, `-`, `+`, `~`, `++`, `--`) and postfix `++` / `--`. |
| [Binary Expressions](binary.md) | Precedence-ordered arithmetic (`+`, `-`, `*`, `/`, `%`), shifts (`<<`, `>>`, `>>>`), bitwise (`&`, `|`, `^`), comparison (`==`, `!=`, `<`, `<=`, `>`, `>=`), and short-circuit logical (`&&`, `||`) operators. |
| [Assignment Expressions](assignment.md) | Right-associative value store to mutable local/field/array targets (`=`, `+=`, `-=`, `*=`, `/=`, `%=`); rejected on `const` targets. |
| [Ternary Conditional Expression](ternary.md) | Short-circuit conditional expression `cond ? true_branch : false_branch` requiring compatible branch types. |
| [Explicit Cast Expression](cast.md) | Explicit compile-time/runtime checked type conversion `cast(expr, TargetType)` for scalar widening/narrowing or class downcasting (traps on invalid runtime downcast). |
| [Instanceof Expression](instanceof.md) | Evaluates at runtime (`bool`) whether an object reference implements `TargetType` interface or inherits from `TargetType` class. |
| [Sizeof Expression](sizeof.md) | Returns compile-time byte storage size (`int32`) of a primitive type or value layout (`sizeof(Type)`). |
| [Default Value Expression](default.md) | Produces the canonical zero/null default value for any type annotation (`default(int32)` -> `0`, `default(string)` -> `null`). |
| [Function & Method Call Expression](call.md) | Invokes free functions, instance methods, static methods, generic calls (`fn<Type>(args)`), closures, or function pointers. |
| [Instance Member Access (`.`)](member_access.md) | Accesses an instance field or method on an object expression; compiler enforces `E02xx` (`StaticAccessViaDot`) if used on `static` or `enum` members. |
| [Static Scope Resolution (`::`)](scope_resolution.md) | Accesses namespace paths, static fields, static methods, or enum variants via `Owner::member`; compiler rejects instance access via `::`. |
| [Object Instantiation (`new Class(args)`)](instantiation.md) | Allocates a new `VirtualHeap` object initialized to `rc = 1` and invokes the matching constructor. |
| [`this` Receiver Expression](this.md) | Refers to the active instance object inside constructors, destructors, instance methods, and operators (disallowed in `static` methods). |
| [`super` Base Class Reference](super.md) | Invokes superclass constructor (`: super(args)`) or overridden superclass method implementation (`super.method(args)`); invalid if class has no `extends` superclass. |
| [Array Creation Expression (`new Type[len]`)](array_creation.md) | Allocates a zero-initialized heap `ArrayRef` of length `len` (`int32 >= 0`, traps on negative size with `R0003`/`R0004`). |
| [Array Literal Expression (`[a, b, c]`)](array_literal.md) | Allocates and populates a homogeneous `Type[]` heap array inferred from element types or target context. |
| [Array & String Indexing (`arr[idx]`)](array_access.md) | Reads or writes (when LHS of assignment) indexed array elements or reads string `char` elements with runtime bounds checks (`R0004`). |
| [Function Pointer Expression](function_pointer.md) | Typed uncaptured callable value matching `Ret(*)(Params)` syntax; passes function index without heap closure allocation. |
| [Lambda & Closure Expression](lambda.md) | Anonymous inline callable `[captures](params) => expr_or_block` or `(params) => expr`; zero-capture lambdas encode as allocation-free `Value::FnPtr`. |

---

## References

### Uses / Redirects To
- [Literal Expressions](literal.md) — Numeric (`42`, `0xFF`, `0b1010`, `3.14`), `string`, `char`, `bool` (`true`/`false`), and `null` constants.
- [Identifier Expression](identifier.md) — Refers to an in-scope local parameter, variable, field, class, enum, or `super` symbol.
- [Unary Expressions](unary.md) — Prefix logical/bitwise/numeric negation (`!`, `-`, `+`, `~`, `++`, `--`) and postfix `++` / `--`.
- [Binary Expressions](binary.md) — Precedence-ordered arithmetic (`+`, `-`, `*`, `/`, `%`), shifts (`<<`, `>>`, `>>>`), bitwise (`&`, `|`, `^`), comparison (`==`, `!=`, `<`, `<=`, `>`, `>=`), and short-circuit logical (`&&`, `||`) operators.
- [Assignment Expressions](assignment.md) — Right-associative value store to mutable local/field/array targets (`=`, `+=`, `-=`, `*=`, `/=`, `%=`); rejected on `const` targets.
- [Ternary Conditional Expression](ternary.md) — Short-circuit conditional expression `cond ? true_branch : false_branch` requiring compatible branch types.
- [Explicit Cast Expression](cast.md) — Explicit compile-time/runtime checked type conversion `cast(expr, TargetType)` for scalar widening/narrowing or class downcasting (traps on invalid runtime downcast).
- [Instanceof Expression](instanceof.md) — Evaluates at runtime (`bool`) whether an object reference implements `TargetType` interface or inherits from `TargetType` class.
- [Sizeof Expression](sizeof.md) — Returns compile-time byte storage size (`int32`) of a primitive type or value layout (`sizeof(Type)`).
- [Default Value Expression](default.md) — Produces the canonical zero/null default value for any type annotation (`default(int32)` -> `0`, `default(string)` -> `null`).
- [Function & Method Call Expression](call.md) — Invokes free functions, instance methods, static methods, generic calls (`fn<Type>(args)`), closures, or function pointers.
- [Instance Member Access (`.`)](member_access.md) — Accesses an instance field or method on an object expression; compiler enforces `E02xx` (`StaticAccessViaDot`) if used on `static` or `enum` members.
- [Static Scope Resolution (`::`)](scope_resolution.md) — Accesses namespace paths, static fields, static methods, or enum variants via `Owner::member`; compiler rejects instance access via `::`.
- [Object Instantiation (`new Class(args)`)](instantiation.md) — Allocates a new `VirtualHeap` object initialized to `rc = 1` and invokes the matching constructor.
- [`this` Receiver Expression](this.md) — Refers to the active instance object inside constructors, destructors, instance methods, and operators (disallowed in `static` methods).
- [`super` Base Class Reference](super.md) — Invokes superclass constructor (`: super(args)`) or overridden superclass method implementation (`super.method(args)`); invalid if class has no `extends` superclass.
- [Array Creation Expression (`new Type[len]`)](array_creation.md) — Allocates a zero-initialized heap `ArrayRef` of length `len` (`int32 >= 0`, traps on negative size with `R0003`/`R0004`).
- [Array Literal Expression (`[a, b, c]`)](array_literal.md) — Allocates and populates a homogeneous `Type[]` heap array inferred from element types or target context.
- [Array & String Indexing (`arr[idx]`)](array_access.md) — Reads or writes (when LHS of assignment) indexed array elements or reads string `char` elements with runtime bounds checks (`R0004`).
- [Function Pointer Expression](function_pointer.md) — Typed uncaptured callable value matching `Ret(*)(Params)` syntax; passes function index without heap closure allocation.
- [Lambda & Closure Expression](lambda.md) — Anonymous inline callable `[captures](params) => expr_or_block` or `(params) => expr`; zero-capture lambdas encode as allocation-free `Value::FnPtr`.
- [Static Type System](../types.md) — Expression result typing.

### Used By / Referenced From
- [Language Specs Index](../README.md) — Parent index.
- [Expression Statement](../statements/expression_statement.md) — Evaluates side-effecting expressions.
- [Control Flow Index](../statements/control_flow/README.md) — Predicate & value subexpressions.
