# Generic Type & Method Parameters

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/monomorphizer.rs`](../../../../../crates/solix-compilation/src/phases/binder/monomorphizer.rs), [`crates/solix-compilation/src/phases/binder/passes/pass1_symbol_discovery.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass1_symbol_discovery.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/pipeline.rs`](../../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Generic type and method parameters allow classes, interfaces, type aliases, and methods (including free functions) to parameterize fields, signatures, and bodies over compile-time type placeholders. Modeled by `GenericParameter` in [`declarations.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs), generic parameter lists appear in `<...>` brackets immediately after a declaration's identifier and optionally attach interface or base-type constraints (`: BoundOne + BoundTwo`) or a trailing variadic pack marker (`...`).

Solix implements generics through **static compile-time monomorphization** rather than type erasure or boxed runtime dictionaries. Whenever user code references or instantiates a concrete generic class such as `Box<int32>` or `Pair<string, bool>`, [`monomorphizer.rs`](../../../../../crates/solix-compilation/src/phases/binder/monomorphizer.rs) clones the registered `GenericBlueprint`, verifies arity (`E0216`) and constraint bounds (`E0297`), guards against infinite recursive instantiation (`E0318` at depth `64`), substitutes every type parameter with its concrete `Type`, and synthesizes an independent specialized `ClassDeclaration` and `ClassLayout`. Because each instantiation carries exact primitive or reference field offsets, `Box<int32>` stores an unboxed 32-bit integer inline without boxing overhead while `Box<string>` emits deterministic ARC retain/release metadata in `reference_field_offsets`.

> [!NOTE]
> Generic methods (`public static ItemType identity<ItemType>(ItemType value)`) support both explicit type arguments (`Utils::identity<int32>(42)`) and automatic call-site template argument deduction (`Utils::identity(42)`), backed by `TypeCheckingVisitor::match_method_signature` and `deduce_template_argument` in [`pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs).

Across compilation, `ParserState::parse_generic_params` parses `<...>` clauses on `class`, `interface`, and `method` declarations (while `alias` parses bare generic parameter identifiers), Pass 1 registers `GenericBlueprint` templates for generic classes and generic aliases, Pass 2 populates unspecialized interface/method generic scopes, Pass 3 triggers on-demand monomorphization on concrete `TypeAnnotation::Generic` and `new ClassName<...>(...)` expressions, and [`pipeline.rs`](../../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs) indexes and emits specialized bytecode functions for every monomorphized class and invoked generic method specialization.

## Syntax and Lexical Grammar

```ebnf
generic_params ::= "<" generic_param { "," generic_param } ">" ;
generic_param  ::= ident [ "..." ] [ ":" type_annotation { "+" type_annotation } ] ;
```

In [`parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_generic_params()` runs unconditionally after the declaration identifier inside `parse_class_declaration`, `parse_interface_declaration`, and `parse_method_declaration`, returning an empty `Vec<GenericParameter>` when no leading `<` (`TokenKind::OperatorLessThan`) is present. When `<` is matched, the parser loops over comma-separated parameters: each requires an identifier (`E0102` if missing), an optional `...` (`TokenKind::PunctuationEllipsis`) setting `is_variadic`, and an optional `:` (`TokenKind::PunctuationColon`) followed by one or more `+`-delimited `type_annotation` bounds.

Three syntax errors guard malformed generic parameter lists during parsing. If `:` is followed immediately by `>` or `,` with no bound type, the parser returns `E0188` (`MalformedTypeBound`). If a `...` variadic type parameter is followed by `,`, the parser records `E0136` (`VariadicParameterNotLast`). If the closing `>` is omitted, the parser returns `E0165` (`ExpectedCloseAngle`). Separately, [Type Alias Declaration](alias.md) uses `parse_alias_statement`, which accepts `<ident { "," ident }>` without `: Bound` constraints or `...` markers because constraints live on the target class or interface blueprint. Constructors, destructors, operators, fields, and enums do not declare their own `<...>` parameter lists; constructors, destructors, operators, and fields inside a generic class inherit the enclosing class's generic parameters.

## Contextual Rules, Modifiers, and Type Semantics

Generic parameters are valid on four declaration forms: `class`, `interface`, `alias`, and `method` (both class methods and top-level free functions). Within a generic declaration, declared parameter names are added to `current_class_generic_names` (for classes and interfaces) and `current_method_generic_names` (for methods) during Pass 2 and Pass 3, preventing `E0255` (`UnknownTypeInDeclaration`) inside member signatures and local declarations while still flagging undeclared type identifiers outside any active generic scope with `E0201` (`UndefinedSymbol`) or `E0255`.

Generic declarations interact with modifiers, package visibility boundaries, and type constraints under strict compile-time invariants. In [`pass2_type_hierarchy.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), Pass 2 rejects any `native` method that declares `<...>` generic parameters with `E0274` (`ConflictingModifierCombination`), because C-ABI native FFI dispatch targets fixed non-monomorphized symbols. Across package boundaries, `BinderPhase` audits every generic parameter bound in `generic_params` on `public` classes and `public` methods via `inspect_type_annotation_for_private_leak`, emitting `E0328` (`PrivateDependencyTypeLeak`) if a public constraint exposes an interface or class belonging to a `private` dependency package.

During specialization in `GenericBlueprintRegistry::monomorphize_class_inner`, the monomorphizer validates arity, constraint satisfaction, recursion bounds, and specialization identity. Supplying a different number of concrete type arguments than `blueprint.parameter_names.len()` emits `E0216` (`GenericArityMismatch`). For each `(generic_param, concrete_type)` pair, every `bound_annot` is resolved and checked against `concrete_type == &bound_type` or `concrete_type.is_assignable_to(&bound_type, ...)` (including implemented interfaces in `ClassLayout::itable_methods`), emitting `E0297` (`GenericTypeConstraintViolation`) if any bound fails. To prevent non-terminating recursive template expansion (such as self-expanding nested instantiations), `monomorphize_class` tracks `current_instantiation_depth` and halts with `E0318` (`GenericInstantiationDepthExceeded`) when depth reaches `MAXIMUM_GENERIC_INSTANTIATION_DEPTH = 64`. Because distinct specializations such as `Item<int32>` and `Item<bool>` mangle to separate nominal class identities, cross-specialization assignments emit `E0203` (`TypeMismatch`).

For generic methods and functions, `TypeCheckingVisitor::match_method_signature` in [`pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs) handles both explicit and deduced calls. If the call site supplies `<ArgType1, ...>`, the binder zips declared parameter placeholders against the explicit `generic_arguments` (returning `None` and triggering `E0215` `NoMatchingOverload` on arity mismatch). If `<...>` is omitted at the call site, `deduce_template_argument` recursively matches argument pattern types (`Type::Unresolved(name)`, arrays, tuples, and generic classes) against evaluated concrete argument types; conflicting deductions across multiple parameters (such as `choose(10, true)` when both parameters share `ItemType`) or un-deducible parameters fail matching and emit `E0215`.

> [!IMPORTANT]
> Because `monomorphizer.rs` synthesizes concrete classes with independent `ClassLayout` records, generic classes may implement interfaces (`public class Holder<ItemType> implements IContainer`), contain function-pointer fields (`ItemType(*)(ItemType)`), and nest arbitrary concrete instantiations (`Cell<Cell<int32>>`).

## Ownership, Lowering, and Runtime Behavior

During Pass 1 and Pass 3, [`monomorphizer.rs`](../../../../../crates/solix-compilation/src/phases/binder/monomorphizer.rs) maintains `GenericBlueprintRegistry`, indexing blueprints by fully qualified name (both `::` and `.` forms) and unambiguous simple names. When `monomorphize_class` specializes `<BaseName, TypeArgs>`, it mangles the concrete class name via `GenericBlueprintRegistry::mangle_name` (for example `"app::Box<int32>"`), caches the resulting `SymbolId` in `instantiated_classes` to guarantee idempotent reuse across repeated usages, strips `Modifier::Extern` on imported precompiled generic templates so body ASTs compile locally, and computes a fresh `ClassLayout` with exact byte offsets and `vtable_id`.

In `ClassLayout` generation, each substituted field is classified via `unwrapped_field_type.is_gc_managed_reference_type()`: primitives and enums pack to `field_size.max(4)` bytes without GC tracking, whereas reference fields (including reference-typed generic arguments such as `string` or class instances) register their byte offset in `reference_field_offsets` (unless marked `weak`, which goes into `weak_field_offsets`). After synthesizing all fields, methods, constructors, destructors, and operators into `BindingArtifacts::monomorphized_classes`, the monomorphizer scans every `TypeAnnotation` inside the blueprint for dependent concrete instantiations (such as `List<ValueType>` inside a generic wrapper) and recursively monomorphizes them under the depth-64 guard.

During emission in [`pipeline.rs`](../../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs), unspecialized generic class templates are excluded from concrete class emission while `artifacts.monomorphized_classes` are indexed via `index_monomorphized_class_symbols` and compiled via `compile_monomorphized_class_functions` into full `CompiledFunction` bytecode entries and `CompiledClass` runtime descriptors. Meanwhile, `collect_generic_calls_in_ast` scans call sites with explicit generic arguments to emit specialized generic method symbols (`<Class>::<method><TypeArg>`), and unspecialized non-`extern` templates retain their `.slxast` definitions via [API Export](../../../compilation/pipeline/emitter/api_export.md) so downstream packages can monomorphize imported generic classes and functions on demand. At runtime, the VM executes monomorphized classes identically to hand-written concrete classes, applying `FLAG_POD` fast-path allocation when all substituted fields are primitives and invoking [ARC](../../../runtime/memory/arc.md) `IncRef`/`DecRef` and cycle tracing only when concrete arguments are reference types.

## Verified Examples and Anti-Patterns

The valid example below declares a bounded generic class (`MetricBox<ValueType : IMeasurable>`), a multi-parameter generic pair (`KeyValuePair<KeyType, ValueType>`), and a generic static method (`select_first<ItemType>`) invoked with both explicit type arguments and implicit call-site deduction.

```solix
package app.generics_demo;

import solix.io.Console;

public interface IMeasurable {
    int32 measure();
}

public class SampleMetric implements IMeasurable {
    public int32 raw_score;

    public SampleMetric(int32 raw_score) {
        this.raw_score = raw_score;
    }

    public int32 measure() {
        return this.raw_score;
    }
}

public class MetricBox<ValueType : IMeasurable> {
    public ValueType payload;

    public MetricBox(ValueType payload) {
        this.payload = payload;
    }

    public int32 read_score() {
        return this.payload.measure();
    }
}

public class KeyValuePair<KeyType, ValueType> {
    public KeyType key_item;
    public ValueType value_item;

    public KeyValuePair(KeyType key_item, ValueType value_item) {
        this.key_item = key_item;
        this.value_item = value_item;
    }
}

public class GenericOps {
    public static ItemType select_first<ItemType>(ItemType first_item, ItemType second_item) {
        return first_item;
    }
}

public class Main {
    public static int32 main() {
        MetricBox<SampleMetric> metric_box = new MetricBox<SampleMetric>(new SampleMetric(50));
        KeyValuePair<string, int32> pair_entry = new KeyValuePair<string, int32>("score", 50);
        int32 explicit_pick = GenericOps::select_first<int32>(10, 20);
        int32 deduced_pick = GenericOps::select_first(40, 80);
        Console::println(pair_entry.key_item);
        if (metric_box.read_score() == 50 && explicit_pick == 10 && deduced_pick == 40) {
            return 0;
        }
        return 1;
    }
}
```

The anti-pattern below illustrates common generic declaration and instantiation errors: violating a `: Bound` constraint (`E0297`), supplying the wrong number of generic type arguments (`E0216`), mixing incompatible specialized classes (`E0203`), failing generic method deduction across mismatched arguments (`E0215`), combining `native` with generic parameters (`E0274`), and leaving a trailing `:` with no bound type (`E0188`).

```solix
// Anti-Pattern: bound violation, arity mismatch, specialization mismatch, bad deduction, native generic, malformed bound
package app.generics_invalid;

public interface IComparableItem {
    int32 rank();
}

public class PlainItem {
    public int32 rank() { return 1; }
}

// public class BrokenBound<ItemType :> {}              // E0188: MalformedTypeBound

public class RankedHolder<ItemType : IComparableItem> {
    public ItemType element;
    public RankedHolder(ItemType element) { this.element = element; }
}

public class PairBox<KeyType, ValueType> {
    public KeyType key_item;
    public ValueType value_item;
}

public class NativeAndDeduce {
    // public static native void bad_native<ItemType>(ItemType arg_item); // E0274: ConflictingModifierCombination
    public static ItemType pick_same<ItemType>(ItemType first_val, ItemType second_val) {
        return first_val;
    }
}

public class Main {
    public static int32 main() {
        // RankedHolder<PlainItem> invalid_holder = new RankedHolder<PlainItem>(new PlainItem()); // E0297
        // PairBox<int32> wrong_arity = null;                                                     // E0216
        // PairBox<int32, bool> mismatch = new PairBox<int32, int32>();                           // E0203
        // int32 failed_deduce = NativeAndDeduce::pick_same(10, true);                            // E0215
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Lists generic parameters among Solix's declaration constructs.
- [Static Type System](../../types.md) — Defines `TypeAnnotation::Generic`, `Type::GenericParameter`, and type substitution rules.
- [Class Declaration](class.md) — Declares generic classes and inherits class type parameters across member signatures.
- [Interface Declaration](interface.md) — Declares generic interfaces and constraint bounds validated during specialization.
- [Method & Function Declaration](method.md) — Declares generic methods and free functions supporting explicit and deduced calls.
- [Type Alias Declaration](alias.md) — Declares parameterized type aliases registered as generic blueprints in Pass 1.
- [Monomorphizer Pass](../../../compilation/pipeline/optimizer/monomorphizer.md) — Details `GenericBlueprintRegistry` specialization, name mangling, and depth-64 recursion guards (`E0318`).
- [API Export](../../../compilation/pipeline/emitter/api_export.md) — Serializes unspecialized generic templates in `.slxast` library headers for downstream monomorphization.
- [Binder Errors](../../../compilation/diagnostics/binder_errors.md) — Documents `E0203`, `E0215`, `E0216`, `E0274`, `E0297`, `E0318`, and `E0328`.
- [Parser Errors](../../../compilation/diagnostics/parser_errors.md) — Documents `E0136`, `E0165`, and `E0188`.

### Used By / Referenced From
- [Declarations Index](README.md) — Indexes generic parameters within the language declaration taxonomy.
- [Statements Index](../README.md) — Places declarations in Solix's top-level statement hierarchy.
- [Class Declaration](class.md) — Uses `<...>` generic parameter lists to define parameterized class blueprints.
- [Type Alias Declaration](alias.md) — Uses generic parameters to expose parameterized type synonyms.
- [Monomorphizer Pass](../../../compilation/pipeline/optimizer/monomorphizer.md) — Consumes `GenericParameter` blueprints and bounds to synthesize concrete AST classes.
