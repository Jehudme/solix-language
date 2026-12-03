# Static Type System

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/parser/statements/types.rs`](../../../crates/solix-compilation/src/phases/parser/statements/types.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/type_resolver.rs`](../../../crates/solix-compilation/src/phases/binder/type_resolver.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Solix is a statically and strongly typed language uniting nominal object-oriented types (`class`, `interface`, `enum`) with structural callable and aggregate types (`tuple`, `array`, and C-style function pointers) and unboxed machine-width scalar primitives. At the syntactic layer, [`parse_type_annotation`](../../../crates/solix-compilation/src/phases/parser/parser.rs) builds a [`TypeAnnotation`](../../../crates/solix-compilation/src/phases/parser/statements/types.rs) AST covering primitive keywords, `::`-delimited qualified paths, generic argument lists, multidimensional array suffixes, tuples, and `RetType(*)(ParamTypes)` function pointers. During semantic binding, [`resolve_type_annotation`](../../../crates/solix-compilation/src/phases/binder/type_resolver.rs) converts every AST annotation into a canonical [`Type`](../../../crates/solix-common/src/types.rs) value registered against the project `SymbolTable`.

Solix designs its type system around an explicit value-versus-reference split and strict syntactic path hygiene so performance, memory safety, and diagnostic clarity reinforce one another. Unboxed numeric, boolean, and character scalars occupy immediate 64-bit VM register slots and can never hold `null`, eliminating boxed scalar overhead and null-pointer checks in arithmetic hot paths. Conversely, classes, interfaces, arrays, tuples, and captured closures live on the managed `VirtualHeap` under Automatic Reference Counting (ARC), with `null` assignable exclusively to reference targets and single-inheritance vtable/itable dispatch computed statically during Pass 2 hierarchy validation.

End-to-end type enforcement spans four coordinated compiler stages before bytecode execution. Parsing enforces path separator discipline (`::` vs `.`) and structural delimiters; Pass 2 constructs nominal inheritance graphs, vtables, itables, and `ClassLayout` offsets; Pass 3 evaluates expression types left-to-right, applies lossless widening and safe contextual literal narrowing, enforces assignability via `Type::is_assignable_to`, and drives the `Monomorphizer` to stamp concrete generic instantiations; finally, the bytecode emitter inserts ARC `IncRef`/`DecRef` barriers and emits typed instructions verified by the runtime bytecode verifier against the [Runtime Value Model](../runtime/execution/value_model.md).

> [!IMPORTANT]
> Inside every type annotation, qualified namespace paths **MUST** use `::` (for example `solix::collections::List<int32>`), never `.`. Using `.` in a type annotation immediately fails parsing with `E0157` (`DotNotAllowedInTypePath`) in [Parser Errors](../compilation/diagnostics/parser_errors.md).

> [!NOTE]
> Readers seeking per-type byte widths, value ranges, and method APIs for the `16` built-in types should consult the [Primitives Index](primitives/README.md), while compiler implementers inspecting AST lowering should pair this page with the [Binder Type Resolver](../compilation/pipeline/binder/type_resolver.md) and [Binder Type Checking](../compilation/pipeline/binder/type_checking.md).

## Syntax and Lexical Grammar

Every explicit type position in Solix—variable declarations, field declarations, parameter types, return types, generic type arguments, generic bounds, `new` allocation targets, `cast(expr, TargetType)`, `expr instanceof TargetType`, `sizeof(Type)`, and `default(Type)`—is parsed by `parse_type_annotation` using the following exact EBNF grammar:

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

Parsing proceeds strictly left-to-right from `base_type` through an optional function-pointer suffix and zero or more trailing `[]` array brackets (`TokenKind::PunctuationArrayBrackets`). Any token that cannot begin a type annotation (`!is_type_start`) raises `ExpectedTypeName`. When `base_type` begins with `(`, the parser reads zero or more comma-separated `type_annotation` elements into `TypeAnnotation::Tuple`, emitting `ExpectedClosingDelimiter` if `)` is missing; when `base_type` begins with the `tuple` keyword, an optional `< type_list >` specialization parses typed elements into `TypeAnnotation::Tuple`, whereas bare `tuple` creates an empty-element `TypeAnnotation::Tuple` representing untyped `tuple`.

When `base_type` begins with an `Identifier`, the parser consumes `::`-separated identifier segments into `TypeAnnotation::Named`. Encountering `.` immediately after the root identifier or after any subsequent segment aborts immediately with `E0157` (`DotNotAllowedInTypePath`). An immediately following `<` triggers generic argument parsing into `TypeAnnotation::Generic`, requiring a closing `>` (`E0165` `ExpectedCloseAngle` if omitted); nested generics such as `Map<string, List<int32>>` require no intervening whitespace because `TokenCursor` splits `OperatorShiftRight` (`>>`) into two sequential `>` tokens via `pending_greater_thans`, while `Type::Display` defensively inserts a space before a trailing `>` when formatting nested generic diagnostics so printed types re-parse unambiguously.

After `base_type`, if the cursor sees `(` followed immediately by `*`, it parses a `TypeAnnotation::FunctionPointer` suffix `(*)(param_types)` where `base_type` becomes the return type; omitting `)`, `(`, or parameter closing `)` raises `E0176` (`MalformedFunctionPointerType`). Finally, every trailing `[]` increments the array `depth` inside `TypeAnnotation::Array` (for example `int32[][]` yields `depth = 2`), and because array brackets follow the function-pointer suffix, `int32(*)(int32)[]` parses as an array of function pointers rather than a function pointer returning an array (which must instead declare a `type_list` or alias return type).

## Contextual Rules, Modifiers, and Type Semantics

Semantic type resolution in [`resolve_type_annotation`](../../../crates/solix-compilation/src/phases/binder/type_resolver.rs) maps `TypeAnnotation` nodes onto `solix_common::Type` variants. Primitive tokens yield `Type::Primitive(PrimitiveKind)`, while `TypeAnnotation::Named` first normalizes built-in string spellings (`"string"`, `"std.string"`, `"std::string"`) to `Type::Class { symbol_name: "std.string", type_arguments: [] }` and maps C-family convenience aliases (`byte` -> `int8`, `short` -> `int16`, `int` -> `int32`, `long` -> `int64`, `ubyte` -> `uint8`, `ushort` -> `uint16`, `uint` -> `uint32`, `ulong` -> `uint64`, `float` -> `float32`, `double` -> `float64`) onto their canonical `PrimitiveKind` before consulting `SymbolTable::resolve_symbol`. Nested `TypeAnnotation::Array` elements flatten into a single `Type::Array { element_type, depth }`, `Type::Alias` entries preserve their `alias_name` and `target_type` while unwrapping transparently via `Type::unwrap_alias()` in every semantic predicate, and unknown names remain `Type::Unresolved` until Pass 3 emits `E0255` (`UnknownTypeInDeclaration`) or `E0201` (`UndefinedSymbol`) via `first_unresolved_name()`.

Type validity depends tightly on syntactic and modifier context. The unit type [`void`](primitives/void.md) (`0` bytes) is legal solely as the return type of a function, method, or function pointer; placing `void` on a local variable, field, or formal parameter triggers `E0254` (`VoidTypeNotAllowedHere`). On class fields, the [`weak`](modifiers/weak.md) modifier is restricted exclusively to ARC-managed reference types (`is_reference_type() == true`); applying `weak` to a scalar value primitive (`int32`, `bool`, `float64`, `char`) or `enum` fails with `E0229` (`InvalidWeakModifier`). Declaring a [`const`](modifiers/const.md) binding locks reassignability (`E0210`, `E0253`) and requires a compile-time constant initializer (`E0287`), whereas [`abstract`](modifiers/abstract.md) classes and interfaces reject `new` instantiation (`E0217`) and [`final`](modifiers/final.md) classes reject `extends` inheritance (`E0235`). For library targets (`TargetKind::Library`), [Binder Visibility Audit](../compilation/pipeline/binder/visibility_audit.md) forbids `public` signatures, `public`/`const` fields, or public aliases from exposing nominal types owned by `visibility: private` dependencies (`E0328` `PrivateDependencyTypeLeak`).

Assignability and implicit numeric conversions follow exact, lossless rules defined in `Type::is_widening_convertible_to` and `Type::is_assignable_to`. Signed integers widen along `int8 -> int16 -> int32 -> int64`; unsigned integers widen along `uint8 -> uint16 -> uint32 -> uint64` and into strictly wider signed types (`uint8 -> int16 | int32 | int64`, `uint16 -> int32 | int64`, `uint32 -> int64`). Floating-point widening permits `float32 -> float64`, and lossless integer-to-float widening allows `int8 | uint8 | int16 | uint16 -> float32 | float64` plus `int32 | uint32 -> float64`. Crucially, `int64` and `uint64` **never** widen implicitly to `float64` because 64-bit integers exceed the 53-bit IEEE-754 significand precision; all narrowing or precision-losing numeric conversions require explicit [`cast(expr, TargetType)`](expressions/cast.md). Outside explicit casts, Pass 3 applies contextual literal narrowing (`is_literal_compatible_with_type`): unnegated and unary-negated numeric literals fit directly into narrower target primitives when their constant value lies inside the target bounds (such as `uint8 byte_mask = 255;` or `int8 min_byte = -128;`), and string literals convert contextually to `char[]` when explicitly expected.

Subtyping, variance, and operator compatibility follow distinct rules for nominal versus structural types. `Type::Null` assigns to any `is_reference_type()` target (`Class`, `Interface`, `Array`, `Tuple`, `FunctionPointer`), never to value primitives or enums (`E0203` `TypeMismatch`). `Type::Enum` variants implicitly assign to any signed or unsigned integer type (`int8`..`int64`, `uint8`..`uint64`), while non-exhaustive enum `switch` statements trigger `E0322`. Nominal `Class` and `Interface` subtyping consults the Pass 2 inheritance and interface implementation graph, treating generic type arguments as **invariant** (`source_args == target_args` whenever both argument lists are non-empty) while enforcing generic arity (`E0216`), interface bounds (`E0297`), and the `64`-level recursive instantiation limit (`E0318`) in the [Monomorphizer](../compilation/pipeline/optimizer/monomorphizer.md). Arrays (`Type::Array`) exhibit element covariance when depths match (`source_depth == target_depth`), tuples support element-wise covariance plus bidirectional assignability between typed `tuple<...>` and untyped `tuple` (with literal index range checks triggering `E0252`), and `Type::FunctionPointer` enforces structural variance with covariant return types and contravariant parameter types.

Evaluation order across compound expressions is strictly left-to-right. In binary expressions (`evaluate_expression_type_internal`), the compiler evaluates the left operand before the right operand and coerces a numeric literal (or negated numeric literal) on either side to match a typed numeric sibling if constant bounds permit. Explicit [`cast(expr, TargetType)`](expressions/cast.md) permits scalar conversions and upcasts/downcasts within a single class hierarchy while rejecting unrelated nominal class casts at compile time (`E0269` `InvalidCastType`). Similarly, [`instanceof`](expressions/instanceof.md) evaluates to `bool` for class or interface targets and rejects primitive scalar types with `E0270` (`InvalidTypeForInstanceOf`), except when inspecting dynamic elements extracted from a `tuple`.

> [!WARNING]
> Because generic type arguments are strictly invariant, `List<DerivedClass>` is **not** assignable to `List<BaseClass>` (`E0203`), whereas `DerivedClass[]` arrays are covariant at matching depths and therefore rely on runtime `ArrayStoreMismatch` (`R0027`) checks when writing elements into a covariant array reference.

## Ownership, Lowering, and Runtime Behavior

Solix types partition cleanly at the runtime memory boundary between unboxed register scalars and ARC-managed `VirtualHeap` blocks. Every scalar `PrimitiveKind` reports a fixed compile-time `byte_size()` (`0` for `void`, `1` for `bool`, `char`, `int8`, `uint8`, `2` for `int16`, `uint16`, `4` for `int32`, `uint32`, `float32`, `8` for `int64`, `uint64`, `float64`, and `tuple` handles) returned directly by `sizeof(Type)`. At runtime, scalar values live unboxed inside 64-bit `Value` slots (`I32`, `I64`, `U64`, `F64`, `Bool`, `Char`, `FnPtr`) within each `CallFrame`, requiring zero heap allocation, zero ARC retain/release barriers, and zero destructor cleanup on scope exit or exception stack unwinding.

Reference types (`Type::is_reference_type() == true`) compile to 64-bit `Value::Ref(heap_addr)` handles pointing to 8-byte aligned blocks preceded by an 8-byte [`BlockHeader`](../runtime/memory/object_layout.md) carrying a 4-bit `BlockTag`, a 26-bit strong reference count, and 2-bit cycle-collector color metadata. Specialized heap tags optimize storage per type category: standard class instances with reference fields or destructors use `BlockTag::Object`, Plain-Old-Data classes without destructors or reference fields optimize to `BlockTag::ObjectPod`, primitive arrays specialize to `ArrayU8`, `ArrayI32`, `ArrayI64`, and `ArrayF64`, reference arrays use `ArrayRef`, heterogeneous tuples use `Tuple`, captured lambdas use `Closure`, and immutable UTF-8 strings use `BlockTag::String`.

During [ARC Barrier Insertion](../compilation/pipeline/emitter/arc_insertion.md), the emitter distinguishes `is_reference_type()` from `is_gc_managed_reference_type()`. Standard reference variables, array stores, tuple elements, and strong class fields emit `IncRef` on copy/assignment and `DecRef` on scope exit or exception unwinding (`ExceptionHandlerEntry`), triggering deterministic `~ClassName()` destructor execution and recursive field release when strong `rc` reaches zero, with cyclic reference graphs reclaimed synchronously by the Bacon–Rajan [Cycle Collector](../runtime/memory/cycle_collector.md). By contrast, `std.string` returns `false` from `is_gc_managed_reference_type()` so raw UTF-8 string byte buffers are excluded from `ClassLayout::reference_field_offsets` tracing, while `weak` fields are recorded in `weak_field_offsets` and auto-nullified on target deallocation without incrementing strong reference counts.

Generic blueprints do not rely on runtime type-erasure dictionaries: the `Monomorphizer` stamps concrete `ClassLayout` tables, vtable IDs, and method specializations for every instantiated `Class<Arg1, Arg2>` (such as `Box<int32>`) prior to bytecode emission. Uncaptured zero-capture lambdas and named function references matching `Ret(*)(Params)` lower into allocation-free `Value::FnPtr` function indices rather than heap `BlockTag::Closure` objects, and runtime class downcasts (`cast(obj, SubClass)`) verify subtyping dynamically against vtable metadata, trapping with `R0006` (`InvalidCast`) in [Runtime Traps](../runtime/errors/runtime_traps.md) when an object's runtime class does not inherit from the target type.

## Verified Examples and Anti-Patterns

The following valid Solix program exercises `::`-qualified paths, generic instantiation with nested `>>` closing, contextual literal narrowing (`uint8`), lossless numeric widening (`uint8` -> `int32` -> `float64`), explicit `cast`, `tuple<...>`, `Type[]` arrays, enum-to-integer conversion, and `Ret(*)(Params)` function pointers:

```solix
package app.types_demo;

public enum Priority {
    Low = 1,
    High = 5
}

public interface Evaluable {
    public int32 score();
}

public class Wrapper<ValueType> implements Evaluable {
    public ValueType item_value;

    public Wrapper(ValueType initial_value) {
        this.item_value = initial_value;
    }

    public int32 score() {
        return 10;
    }
}

public class Main {
    public static int32 apply_binary(int32(*combiner)(int32, int32), int32 left_operand, int32 right_operand) {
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

        int32(*sum_handler)(int32, int32) = (first_val, second_val) => first_val + second_val;
        return apply_binary(sum_handler, sample_scores[0], sample_scores[1]);
    }
}
```

In `Main::main`, `small_byte` narrows the integer literal `250` cleanly into `uint8` (`0..=255`), widens losslessly through `int32` into `float64`, and explicitly converts back via `cast(widened_float, int32)`. `Wrapper<int32>` upcasts implicitly to its implemented `Evaluable` interface, `Priority::High` converts implicitly to `int32`, and the zero-capture lambda binds directly to `int32(*)(int32, int32)` without allocating a closure environment.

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

        // E0203 (TypeMismatch): int64 does not implicitly widen to float64, and null cannot assign to int32
        // int64 large_counter = 100;
        // float64 lossy_float = large_counter;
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

Each commented counter-example triggers a distinct compile-time error: `E0157` catches `.` inside type syntax during parsing, `E0254` and `E0229` enforce declaration-level type constraints on `void` and `weak`, `E0203` prevents lossy `int64`-to-`float64` coercion and `null` scalar assignment, `E0269` rejects cross-hierarchy casts between `AlphaNode` and `BetaNode`, and `E0270` prohibits `instanceof` checks on primitive scalar types.

---

## References

### Uses / Redirects To
- [Primitives Index](primitives/README.md) — Details all `16` built-in scalar value, unit, and heap reference types.
- [Class Declaration](statements/declarations/class.md) — Specifies nominal class inheritance (`extends`), interface conformance (`implements`), and destructors.
- [Interface Declaration](statements/declarations/interface.md) — Specifies interface method contracts and multi-interface subtyping.
- [Enum Declaration](statements/declarations/enum.md) — Specifies integer-backed nominal enumeration variants (`E0245`, `E0246`, `E0322`).
- [Alias Declaration](statements/declarations/alias.md) — Specifies transparent `alias` declarations unwrapped via `Type::unwrap_alias()`.
- [Generic Declaration](statements/declarations/generic.md) — Specifies parametric type arguments, interface bounds (`E0297`), and arity checks (`E0216`).
- [Function Pointer Expression](expressions/function_pointer.md) — Specifies `RetType(*)(ParamTypes)` structural callable typing and variance.
- [Explicit Cast Expression](expressions/cast.md) — Specifies scalar narrowing and runtime-checked class downcasting (`E0269`, `R0006`).
- [Instanceof Expression](expressions/instanceof.md) — Specifies dynamic nominal type checks and primitive restrictions (`E0270`).
- [Binder Type Resolver](../compilation/pipeline/binder/type_resolver.md) — Documents `resolve_type_annotation` AST-to-`Type` lowering.
- [Binder Type Checking](../compilation/pipeline/binder/type_checking.md) — Documents Pass 3 assignability, literal narrowing, and binary coercion rules.
- [Monomorphizer](../compilation/pipeline/optimizer/monomorphizer.md) — Documents concrete generic blueprint instantiation (`E0318`).
- [ARC Barrier Insertion](../compilation/pipeline/emitter/arc_insertion.md) — Documents compile-time `IncRef`/`DecRef` placement driven by `is_gc_managed_reference_type()`.
- [Runtime Value Model](../runtime/execution/value_model.md) — Documents tagged 64-bit register `Value` storage for primitives and references.
- [Memory Object Layout](../runtime/memory/object_layout.md) — Documents 8-byte `BlockHeader` and `BlockTag` heap representations.

### Used By / Referenced From
- [Language Specs Index](README.md) — Links this specification as the authoritative static type-system reference.
- [Primitives Index](primitives/README.md) — Relies on this type system for widening chains, assignability, and storage classification.
- [Cast Expression](expressions/cast.md) — Depends on `Type::is_narrowing_convertible_to` and class hierarchy rules defined here.
- [Instanceof Expression](expressions/instanceof.md) — Depends on reference-type and nominal subtyping predicates defined here.
- [Binder Type Checking](../compilation/pipeline/binder/type_checking.md) — Implements assignment, call, and operator compatibility over this type model.
- [Variables & Types Guide](../../guide/04_variables_and_types.md) — Introduces scalar primitives, generics, and `::` path rules to new Solix developers.
