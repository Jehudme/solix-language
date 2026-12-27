# Static Type System

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/parser/statements/types.rs`](../../../crates/solix-compilation/src/phases/parser/statements/types.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/type_resolver.rs`](../../../crates/solix-compilation/src/phases/binder/type_resolver.rs) |
| **Last Verified** | `2026-12-24` |

## Summary

Solix is a statically and strongly typed language uniting nominal object-oriented types (`class`, `interface`, `enum`) with structural aggregate and callable types (`tuple`, `array`, and C-style function pointers) and unboxed machine-width scalar primitives. Every expression, variable, field, parameter, and return value carries a verified compile-time type, enforcing strict path hygiene (`::` in type paths) and explicit diagnostics for narrowing numeric conversions before any bytecode executes.

Solix partitions every type cleanly across a value-versus-reference boundary. Numeric, boolean, and character scalars are non-nullable value types copied by value with zero heap allocation or reference-counting overhead. Conversely, classes, interfaces, arrays, tuples, strings, and captured closures are ARC-managed reference types that accept `null` and reclaim deterministically when their strong reference count drops to zero.

> [!IMPORTANT]
> Inside every type annotation, qualified namespace paths **MUST** use `::` (for example `solix::collections::List<int32>`), never `.`. Using `.` in a type annotation immediately fails parsing with `E0157` (`DotNotAllowedInTypePath`).

## Syntax and Lexical Grammar

Every explicit type position—variable and field declarations, parameters, return types, generic arguments and bounds, `new` allocations, `cast(expr, TargetType)`, `expr instanceof TargetType`, `sizeof(Type)`, and `default(Type)`—conforms to the following EBNF grammar:

```ebnf
type_annotation ::= base_type [ fn_ptr_suffix ] { "[]" } ;
base_type       ::= primitive_kw
                  | "tuple" [ "<" type_list ">" ]
                  | "(" [ type_list ] ")"
                  | qualified_path [ "<" type_list ">" ] ;
qualified_path  ::= identifier { "::" identifier } ;
fn_ptr_suffix   ::= "(*)" "(" [ type_list ] ")" ;
type_list       ::= type_annotation { "," type_annotation } ;

primitive_kw    ::= "void" | "bool" | "char"
                  | "int8" | "int16" | "int32" | "int64"
                  | "uint8" | "uint16" | "uint32" | "uint64"
                  | "float32" | "float64" ;
```

Type annotations parse left to right from `base_type` through an optional function-pointer suffix and zero or more trailing `[]` array dimensions. Missing type names raise `E0105` (`ExpectedTypeName`), missing closing `>` in generics raises `E0165` (`ExpectedCloseAngle`), and malformed function-pointer suffixes raise `E0176` (`MalformedFunctionPointerType`). Nested generic closers such as `Map<string, List<int32>>` require no space between consecutive `>` characters. Because array suffixes bind outside `fn_ptr_suffix`, `int32(*)(int32)[]` parses as an array of function pointers rather than a function pointer returning an array.

In addition to canonical primitive keywords, type resolution recognizes `string` (normalized to `std.string`) and C-family scalar aliases (`byte` -> `int8`, `short` -> `int16`, `int` -> `int32`, `long` -> `int64`, `ubyte` -> `uint8`, `ushort` -> `uint16`, `uint` -> `uint32`, `ulong` -> `uint64`, `float` -> `float32`, `double` -> `float64`). Type aliases declared with [`alias`](statements/declarations/alias.md) unwrap transparently in every type check. Unknown type names report `E0255` (`UnknownTypeInDeclaration`) or `E0201` (`UndefinedSymbol`).

## Contextual Type Restrictions

Type validity depends on declaration and expression context:

- **`void`:** Legal solely as a callable or function-pointer return type (`0` bytes). Using `void` for a variable, field, or parameter emits `E0254` (`VoidTypeNotAllowedHere`).
- **`weak` Fields:** Restricted to ARC reference types; applying `weak` to a scalar primitive or `enum` emits `E0229` (`InvalidWeakModifier`).
- **`const`, `abstract`, `final`:** `const` bindings reject mutation (`E0210`, `E0253`) and require constant initializers (`E0287`); `abstract` classes and interfaces reject `new` (`E0217`); `final` classes reject `extends` (`E0235`).
- **Library Visibility:** In library targets, `public` APIs and aliases must not expose nominal types owned by `private` dependencies (`E0328` `PrivateDependencyTypeLeak`).
- **Explicit `cast` & `instanceof`:** [`cast(expr, TargetType)`](expressions/cast.md) permits scalar conversions and class upcasts/downcasts while rejecting unrelated nominal classes (`E0269` `InvalidCastType`). [`instanceof`](expressions/instanceof.md) evaluates to `bool` for class/interface targets and rejects scalar primitives (`E0270`), except on dynamic elements extracted from an untyped `tuple`.

## Numeric Widening & Binary Promotion Matrices

Implicit numeric widening in Solix is strictly **lossless**: a source scalar widens implicitly to a target scalar only when every representable value of the source fits in the target with zero precision or sign loss. Because IEEE-754 `float32` carries only `24` significand bits and `float64` carries `53` significand bits, `int32`/`uint32` do **not** widen implicitly to `float32`, and `int64`/`uint64` **never** widen implicitly to `float64`.

Implicit **narrowing** numeric conversions (between distinct numeric primitives where range, sign, or precision may be lost) are permitted without failing compilation, emit warning **`W0503`** (`implicit_narrowing_conversion`), and lower to the corresponding numeric conversion opcode at emit time. Using an explicit [`cast(expr, TargetType)`](expressions/cast.md) silences `W0503` (and `@Suppress(["W0503"])` suppresses it on an enclosing declaration). In addition, `string` and `char[]` are mutually assignable at compile time (`Type::is_string_char_array_pair`).

### Implicit Lossless Numeric Widening Matrix

| Source Type | Implicitly Widens To | Requires Explicit `cast(...)` |
| :--- | :--- | :--- |
| `int8` | `int16`, `int32`, `int64`, `float32`, `float64` | All unsigned types (`uint8`..`uint64`) |
| `int16` | `int32`, `int64`, `float32`, `float64` | `int8`, all unsigned types |
| `int32` | `int64`, `float64` | `int8`, `int16`, `float32`, all unsigned types |
| `int64` | *(self only)* | `int8`..`int32`, `float32`, `float64` (53-bit significand), all unsigned types |
| `uint8` | `uint16`, `uint32`, `uint64`, `int16`, `int32`, `int64`, `float32`, `float64` | `int8` |
| `uint16` | `uint32`, `uint64`, `int32`, `int64`, `float32`, `float64` | `int8`, `int16`, `uint8` |
| `uint32` | `uint64`, `int64`, `float64` | `int8`..`int32`, `uint8`, `uint16`, `float32` |
| `uint64` | *(self only)* | All signed types, `uint8`..`uint32`, `float32`, `float64` (53-bit significand) |
| `float32` | `float64` | All integer types |
| `float64` | *(self only)* | `float32`, all integer types |

Outside explicit casts, Solix applies **contextual literal narrowing**: an unnegated or unary-negated numeric literal fits directly into a narrower target scalar (such as `uint8 byte_mask = 255;` or `int8 min_byte = -128;`) whenever its constant value lies within the target bounds, and a string literal converts contextually to `char[]` when expected.

### Binary Arithmetic Promotion Priority

When both operands of `+`, `-`, `*`, `/`, or `%` are numeric (after sibling literal coercion), the binary expression evaluates to the highest-priority type present (floating-point `%` and `%=` both use IEEE 754 `fmod` semantics via `OpCode::ModF64`):

| Priority | If Either Operand Is | Promoted Result Type | Notes |
| :--- | :--- | :--- | :--- |
| **1 (Highest)** | `float64` | `float64` | Integer partner converts to 64-bit float |
| **2** | `float32` | `float32` | Integer partner converts to float |
| **3** | `int64` | `int64` | Dominates `uint64`, `uint32`, and narrower integers |
| **4** | `uint64` | `uint64` | Dominates `uint32` and narrower integers |
| **5** | `uint32` | `uint32` | Dominates `int8`, `int16`, `int32`, `uint8`, `uint16` |
| **6 (Default)** | `int8`, `int16`, `int32`, `uint8`, `uint16` | `int32` | All narrow integer pairs promote to `int32` |

## Subtyping & Variance Matrix

| Type Category | Nullability | Subtyping / Assignability Rule | Variance / Compatibility | Key Diagnostics / Traps |
| :--- | :--- | :--- | :--- | :--- |
| **Scalar Primitives** (`int*`, `uint*`, `float*`, `bool`, `char`) | Non-nullable | Exact match, lossless widening, or implicit narrowing (emits `W0503`) | Invariant (no subtyping) | `E0203` (`null` or non-numeric mismatch), `W0503` (implicit narrowing), `E0229` (`weak`), `E0270` (`instanceof`) |
| **`enum`** | Non-nullable | Exact enum match; implicitly assigns to any signed or unsigned integer (`int8`..`uint64`) | Nominal | `E0203` (mismatched enum comparison), `E0322` (non-exhaustive `switch`) |
| **`class` / `interface`** | Nullable (`null` valid) | Single-inheritance `extends` and multi-interface `implements` graph | **Invariant** generic arguments (`List<Derived>` is **not** a `List<Base>`) | `E0203`, `E0216` (generic arity), `E0297` (interface bound), `E0318` (depth > 64), `R0006` (bad downcast) |
| **Arrays (`T[]`)** | Nullable (`null` valid) | Same dimension `depth` and assignable element type | **Covariant** in element type at matching depth | `R0027` (`ArrayStoreMismatch` on invalid covariant write) |
| **Tuples (`tuple<...>`, `tuple`)** | Nullable (`null` valid) | Matching arity with element-wise assignability; bidirectional assignability with untyped `tuple` | **Covariant** element-wise | `E0252` (out-of-bounds literal index) |
| **Function Pointers (`Ret(*)(Params)`)** | Nullable (`null` valid) | Same parameter count; return assignable source -> target; each parameter assignable target -> source | **Covariant** return, **contravariant** parameters | `E0176` (malformed syntax), `E0203` (signature mismatch) |

> [!WARNING]
> Because generic type arguments are strictly invariant, `List<DerivedClass>` is **not** assignable to `List<BaseClass>` (`E0203`). By contrast, `DerivedClass[]` arrays are covariant at matching depths and therefore enforce runtime element-type checks (`R0027` `ArrayStoreMismatch`) on array stores.

## Observable Memory & Ownership Guarantees

Scalar primitives carry fixed compile-time sizes reported by `sizeof(Type)` (`0` for `void`, `1` for `bool`/`char`/`int8`/`uint8`, `2` for `int16`/`uint16`, `4` for `int32`/`uint32`/`float32`, `8` for `int64`/`uint64`/`float64`) and incur zero ARC retain/release traffic or destructor cleanup. Reference types (`class`, `interface`, `array`, `tuple`, `string`, captured closures) live on the managed heap under deterministic ARC: copying or storing a strong reference increments its count, scope exit or exception unwinding decrements it, `~ClassName()` runs deterministically when strong count reaches zero, cycles are reclaimed synchronously, and `weak` fields auto-nullify on target deallocation without retaining the target. Uncaptured lambdas matching `Ret(*)(Params)` incur zero heap closure allocation.

> [!NOTE]
> **Compiler & Runtime Lowering:** AST type resolution, Pass 2 layout/vtable construction, Pass 3 assignability checks, and generic monomorphization are detailed in the [Binder Type Resolver](../compilation/pipeline/binder/type_resolver.md), [Binder Type Checking](../compilation/pipeline/binder/type_checking.md), and [Monomorphizer](../compilation/pipeline/optimizer/monomorphizer.md). Register encodings, heap block headers, ARC barriers, and runtime cast/array-store traps are specified in the [Runtime Value Model](../runtime/execution/value_model.md), [Memory Object Layout](../runtime/memory/object_layout.md), [ARC Barrier Insertion](../compilation/pipeline/emitter/arc_insertion.md), and [Runtime Traps](../runtime/errors/runtime_traps.md).

## Verified Examples and Anti-Patterns

The following valid Solix program exercises `::`-qualified paths, generic instantiation with nested `>>` closing, contextual literal narrowing (`uint8`), lossless numeric widening (`uint8` -> `int32` -> `float64`), explicit `cast`, `tuple<...>`, `Type[]` arrays, enum-to-integer conversion, and `Ret(*)(Params)` function pointers:

```solix,compile_fail
package app.types_demo;

public enum Priority {
    Low = 1,
    High = 5
}

public interface Evaluable {
    public int32 score();
}

public class Wrapper<T> implements Evaluable {
    public T item_value;

    public Wrapper(T initial_value) {
        this.item_value = initial_value;
    }

    public int32 score() {
        return 10;
    }
}

public class Main {
    public static int32 apply_binary(int32(*)(int32, int32) combiner, int32 left_operand, int32 right_operand) {
        return combiner(left_operand, right_operand);
    }

    public static int32 main() {
        uint8 small_byte = 250;
        int32 widened_int = small_byte;
        float64 widened_float = widened_int;
        int32 narrowed_int = cast(widened_float, int32);

        Wrapper<int32> wrapped_item = new Wrapper<int32>(narrowed_int);
        Evaluable interface_ref = wrapped_item;
        tuple<string, int32> summary_pair = ("ok", Priority::High);
        int32[] sample_scores = [interface_ref.score(), summary_pair[1]];

        int32(*)(int32, int32) sum_handler = (first_val, second_val) => first_val + second_val;
        return apply_binary(sum_handler, sample_scores[0], sample_scores[1]);
    }
}
```

```solix
// Anti-Pattern: illustrates compile-time type-system diagnostics
package app.types_errors;

public class AlphaNode {
    public int32 count;
}

public class BetaNode {
    public int32 count;
}

public class Main {
    // E0254 (VoidTypeNotAllowedHere): void is permitted only as a return type
    // public static void broken_helper(void invalid_param) {}

    // E0229 (InvalidWeakModifier): weak requires an ARC reference type, not int32
    // private weak int32 invalid_weak_scalar;

    public static int32 main() {
        // E0157 (DotNotAllowedInTypePath): qualified types must use '::', not '.'
        // solix.core.String bad_path = "error";

        // E0203 (TypeMismatch): null cannot assign to int32; implicit int64 -> float64 warns W0503
        // int64 large_counter = 100;
        // float64 lossy_float = large_counter; // W0503 (implicit_narrowing_conversion)
        // int32 non_nullable = null;

        // E0269 (InvalidCastType): unrelated nominal classes cannot be cast to one another
        // AlphaNode alpha_item = new AlphaNode();
        // BetaNode beta_item = cast(alpha_item, BetaNode);

        // E0270 (InvalidTypeForInstanceOf): primitives are invalid targets for instanceof
        // bool invalid_check = 42 instanceof int32;
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Primitives Index](primitives/README.md) — Details all `16` built-in scalar value, unit, and heap reference types.
- [Class Declaration](statements/declarations/class.md) — Specifies nominal class inheritance (`extends`), interface conformance (`implements`), and destructors.
- [Interface Declaration](statements/declarations/interface.md) — Specifies interface method contracts and multi-interface subtyping.
- [Enum Declaration](statements/declarations/enum.md) — Specifies integer-backed nominal enumeration variants (`E0245`, `E0246`, `E0322`).
- [Alias Declaration](statements/declarations/alias.md) — Specifies transparent `alias` declarations.
- [Generic Declaration](statements/declarations/generic.md) — Specifies parametric type arguments, interface bounds (`E0297`), and arity checks (`E0216`).
- [Function Pointer Expression](expressions/function_pointer.md) — Specifies `RetType(*)(ParamTypes)` structural callable typing and variance.
- [Explicit Cast Expression](expressions/cast.md) — Specifies scalar narrowing and runtime-checked class downcasting (`E0269`, `R0006`).
- [Instanceof Expression](expressions/instanceof.md) — Specifies dynamic nominal type checks and primitive restrictions (`E0270`).
- [Binder Type Resolver](../compilation/pipeline/binder/type_resolver.md) — Documents AST-to-canonical-type lowering.
- [Binder Type Checking](../compilation/pipeline/binder/type_checking.md) — Documents Pass 3 assignability, literal narrowing, and binary coercion rules.
- [Monomorphizer](../compilation/pipeline/optimizer/monomorphizer.md) — Documents concrete generic blueprint instantiation (`E0318`).
- [ARC Barrier Insertion](../compilation/pipeline/emitter/arc_insertion.md) — Documents compile-time retain/release placement.
- [Runtime Value Model](../runtime/execution/value_model.md) — Documents tagged 64-bit register storage for primitives and references.
- [Memory Object Layout](../runtime/memory/object_layout.md) — Documents heap block headers and object layout representations.

### Used By / Referenced From
- [Language Specs Index](README.md) — Links this specification as the authoritative static type-system reference.
- [Primitives Index](primitives/README.md) — Relies on this type system for widening chains, assignability, and storage classification.
- [Cast Expression](expressions/cast.md) — Depends on numeric narrowing and class hierarchy rules defined here.
- [Instanceof Expression](expressions/instanceof.md) — Depends on reference-type and nominal subtyping predicates defined here.
- [Binder Type Checking](../compilation/pipeline/binder/type_checking.md) — Implements assignment, call, and operator compatibility over this type model.
- [Variables & Types Guide](../../guide/05_variables_and_types.md) — Introduces scalar primitives, generics, and `::` path rules to new Solix developers.
