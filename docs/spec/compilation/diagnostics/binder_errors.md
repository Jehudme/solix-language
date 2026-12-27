# Semantic Binder Diagnostics (`E0201`–`E0299`, `E0315`–`E0329`, `E0340`–`E0353`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/diagnostics/binding.rs`](../../../../crates/solix-compilation/src/diagnostics/binding.rs) |
| **Last Verified** | `2026-12-24` |

## Summary

Semantic binder diagnostics (`E0201`–`E0299` and `E0315`–`E0329`, `E0340`–`E0353`) are emitted by `BindingError` in `crates/solix-compilation/src/diagnostics/binding.rs` during `BinderPhase` and `DependencyResolutionPhase`. After syntax parsing produces a `ProgramAst`, the semantic binder executes multi-pass resolution across symbol tables, type aliases, class and interface inheritance hierarchies, generic instantiations, method overrides, control-flow reachability, definite initialization, and cross-package dependency boundaries. Any violation of Solix's static type system, visibility model, ARC ownership rules, or package dependency isolation produces a structured `BindingError` bound to the offending `SourceSpan`.

Unlike syntax errors, semantic errors frequently span relationships between two or more declarations—such as an overridden method narrowing visibility (`E0268`), a public library API exposing a type from a `private` dependency (`E0328`), or a static field initializer cycle (`E0319`). Each `BindingError` variant implements `miette::Diagnostic` with a `solix::binder::*` identifier, contextual string parameters naming the exact symbols or types involved, and an actionable `#[help(...)]` hint. For the unified wrapper contract, see [Diagnostic Format](diagnostic_format.md); for upstream syntax diagnostics, see [Parser Errors](parser_errors.md).

> [!IMPORTANT]
> Dependency verification diagnostics (`E0289`–`E0291`, `E0325`–`E0328`) enforce Solix's supply-chain and package-isolation guarantees at compile time, preventing tampered artifacts, version conflicts, and private dependency type leaks from reaching [Emission Errors](emission_errors.md).

## Binder Error Architecture

`BindingError` enforces `#![forbid(unsafe_code)]` and exposes `error_code(&self) -> &'static str` and `source_span(&self) -> SourceSpan`, along with convenience constructors `undefined_symbol(name, span)` and `type_mismatch(expected, found, span)`. All 108 variants (`E0201`–`E0299` and `E0315`–`E0329`, `E0340`–`E0353`) carry a `SourceSpan` so IDE clients such as [LSP Diagnostics](../../toolchain/services/lsp/diagnostics_and_actions.md) can underline the exact declaration, expression, or import site.

## Thematic Lookup Tables

All 113 binder diagnostics (`E0201`–`E0299`, `E0315`–`E0329`, `E0340`–`E0353`) are grouped into seven thematic categories below, with the exact compiler pass that produces each diagnostic.

### 1. Resolution, Scope, Imports & Aliases

| Code | `BindingError` Variant | Phase / Pass | Trigger Summary |
| :--- | :--- | :--- | :--- |
| **`E0201`** | `UndefinedSymbol` | Pass 3 / Monomorphizer | Referenced identifier is not declared in lexical scope, class hierarchy, or imports. |
| **`E0202`** | `DuplicateSymbol` | Pass 1 / Pass 2 / Pass 3 | Two declarations share the same name within the same namespace or class layout. |
| **`E0224`** | `AmbiguousImport` | Pass 3 | Unqualified symbol matches multiple imported packages simultaneously. |
| **`E0230`** | `CircularAlias` | Pass 1 | `alias` definition references itself directly or transitively. |
| **`E0231`** | `UnresolvedAliasTarget` | Pass 1 | Target type named on the right-hand side of `alias` cannot be resolved. |
| **`E0232`** | `CannotResolveImport` | Pass 1 | `import` path does not match any local package or visible external dependency. |
| **`E0245`** | `DuplicateEnumVariant` | Pass 2 | Two variants in the same `enum` declaration share the same name. |
| **`E0255`** | `UnknownTypeInDeclaration` | Pass 2 / Pass 3 | Declared variable, field, parameter, or return type cannot be resolved. |
| **`E0319`** | `CyclicStaticFieldDependency` | Post-Pass (`binder.rs`) | Static field initializers form a circular initialization dependency across classes. |
| **`E0321`** | `SymbolCollidesWithPackageName` | Pass 1 | Top-level declaration name collides with an active package namespace root. |

### 2. Type Checking, Operators & Assignability

| Code | `BindingError` Variant | Phase / Pass | Trigger Summary |
| :--- | :--- | :--- | :--- |
| **`E0203`** | `TypeMismatch` | Pass 3 | Expression type is incompatible with the expected target type. |
| **`E0210`** | `CannotAssignToConst` | Pass 3 | Assignment or compound update targets a `const` variable or field. |
| **`E0220`** | `InvalidOperatorOverload` | Pass 2 / Pass 3 | Operator overload has invalid parameter arity, signature, or return type. |
| **`E0221`** | `NonIndexableType` | Pass 3 | Array/index subscript `expr[i]` applied to a non-array, non-string, non-indexable type. |
| **`E0222`** | `NonCallableType` | Pass 3 | Call syntax `expr(...)` applied to a value that is not a function, method, or lambda. |
| **`E0240`** | `FieldInitializerTypeMismatch` | Pass 3 | Class or static field initializer expression does not match the field's declared type. |
| **`E0241`** | `MemberAccessOnNonCompositeType` | Pass 3 | Field or method access attempted on a primitive or non-composite value. |
| **`E0246`** | `EnumExplicitValueNotInteger` | Pass 2 | Explicit `enum` variant discriminant expression is not an integer literal. |
| **`E0248`** | `BinaryOperatorTypeMismatch` | Pass 3 | Binary arithmetic, relational, or logical operator applied to incompatible operand types. |
| **`E0250`** | `ArrayLengthNotInteger` | Pass 3 | Size expression inside `new Type[len]` is not an integer type. |
| **`E0252`** | `TupleIndexOutOfRange` | Pass 3 | Constant tuple index `t.N` is `>=` the tuple's element count. |
| **`E0253`** | `CannotAssignToReadOnly` | Pass 3 | Assignment targets a read-only binding, property, or immutable receiver. |
| **`E0254`** | `VoidTypeNotAllowedHere` | Pass 2 / Pass 3 | `void` used as a variable, field, parameter, array element, or generic argument type. |
| **`E0269`** | `InvalidCastType` | Pass 3 | `cast(expr, TargetType)` attempts conversion between unrelated classes or incompatible primitive/reference types. |
| **`E0270`** | `InvalidTypeForInstanceOf` | Pass 3 | Right-hand side of `instanceof` is not a class or interface type. |
| **`E0286`** | `ParameterDefaultValueMismatch` | Pass 3 | Default parameter expression does not match the parameter's declared type. |
| **`E0287`** | `InvalidExpressionInConstantContext` | Pass 3 | Non-constant expression used where a compile-time constant is required. |
| **`E0288`** | `BitwiseOperatorOnNonInteger` | Pass 3 | Bitwise operator (`&`, `|`, `^`, `<<`, `>>`, `>>>`) applied to a non-integer operand. |
| **`E0299`** | `NegativeArrayLength` | Pass 3 | Constant negative integer supplied as an array allocation length in `new Type[n]`. |

### 3. Inheritance, Overrides, Constructors & Object Lifecycle

| Code | `BindingError` Variant | Phase / Pass | Trigger Summary |
| :--- | :--- | :--- | :--- |
| **`E0204`** | `CyclicInheritance` | Pass 2 | Class `extends` hierarchy forms a cycle back to itself. |
| **`E0205`** | `InvalidBaseClass` | Pass 2 | Class `extends` a non-inheritable target (e.g., enum, interface, primitive, or missing base). |
| **`E0206`** | `UnimplementedInterfaceMethod` | Pass 2 | Concrete class declares `implements I` but omits a required method from `I`. |
| **`E0207`** | `MethodOverrideMismatch` | Pass 2 | `override` method's parameter or return types do not match the superclass method. |
| **`E0217`** | `CannotInstantiateAbstractType` | Pass 3 | `new Type(...)` targets an `abstract` class or an `interface`. |
| **`E0218`** | `SuperConstructorMustBeFirst` | Pass 3 | `: super(...)` invocation appears after other statements in a constructor body. |
| **`E0228`** | `InvalidSuperCall` | Pass 3 | `super` used inside a class with no declared superclass. |
| **`E0235`** | `CannotInheritFromFinalClass` | Pass 2 | Class attempts to `extends` a class marked `final`. |
| **`E0237`** | `ImplementedTypeMustBeInterface` | Pass 2 | Type specified in an `implements` clause is not an `interface`. |
| **`E0242`** | `SuperConstructorArgumentMismatch` | Pass 3 | `: super(...)` call supplies the wrong number or types of arguments for the base constructor, or omits `: super(...)` when the base class has no zero-argument constructor. |
| **`E0264`** | `AbstractMethodInNonAbstractClass` | Pass 2 | Non-`abstract` class declares an `abstract` method. |
| **`E0265`** | `NonAbstractClassMissingAbstractImpl` | Pass 2 | Concrete (non-`abstract`) class fails to implement an inherited `abstract` method. |
| **`E0267`** | `FinalMethodOverridden` | Pass 2 | Subclass attempts to override a base method marked `final`. |
| **`E0282`** | `OverrideWithoutBaseMethod` | Pass 2 | Method marked `override` does not match any method in its superclass chain. |
| **`E0283`** | `OverrideNonVirtualMethod` | Pass 2 | Method marked `override` targets a base method not declared `virtual`. |
| **`E0284`** | `DestructorInvocationDirect` | Pass 3 | User code invokes `~ClassName()` explicitly instead of letting ARC manage destruction. |
| **`E0320`** | `VirtualCallInDestructorForbidden` | Pass 3 | Destructor calls a `virtual` or `override` method on `this` during object teardown. |
| **`E0323`** | `CyclicInterfaceInheritance` | Pass 2 | Interface superinterface hierarchy forms a cycle. |

### 4. Modifiers, Visibility & Static/Instance Dispatch

| Code | `BindingError` Variant | Phase / Pass | Trigger Summary |
| :--- | :--- | :--- | :--- |
| **`E0208`** | `PrivateAccessViolation` | Pass 3 | External scope accesses a `private` member of another class. |
| **`E0209`** | `ProtectedAccessViolation` | Pass 3 | Unrelated class accesses a `protected` member outside the declaring hierarchy. |
| **`E0226`** | `StaticAccessViaDot` | Pass 3 | Static member accessed with `.` instead of Solix's mandatory `::` scope operator. |
| **`E0227`** | `InstanceAccessViaScopeResolution` | Pass 3 | Instance member accessed with `::` instead of instance `.` member access. |
| **`E0229`** | `InvalidWeakModifier` | Pass 2 | `weak` modifier applied to a primitive or value-type field instead of a reference type. |
| **`E0260`** | `ThisUsedOutsideInstanceMethod` | Pass 3 | `this` referenced in a `static` method or package-level free function. |
| **`E0263`** | `InstanceMethodAccessViaStatic` | Pass 3 | Instance method invoked statically via `Class::method()` without an object receiver. |
| **`E0268`** | `NarrowingVisibilityInOverride` | Pass 2 | Overriding method reduces access visibility relative to the base method. |
| **`E0274`** | `ConflictingModifierCombination` | Pass 2 | Mutually exclusive modifiers combined (e.g., `abstract` + `final`, `static` + `virtual`). |
| **`E0275`** | `ModifierNotApplicableToDeclaration` | Pass 2 | Modifier cannot be applied to the target declaration kind. |
| **`E0276`** | `VirtualOnNonMethod` | Pass 2 | `virtual` applied to a field, class, or free function instead of a class method. |
| **`E0277`** | `OverrideOnNonMethod` | Pass 2 | `override` applied to a declaration other than a class method. |
| **`E0278`** | `NativeOnNonMethodOrFunction` | Pass 2 | `native` applied to a declaration other than a function or method. |

### 5. Control Flow, Dataflow, Switch & Exceptions

| Code | `BindingError` Variant | Phase / Pass | Trigger Summary |
| :--- | :--- | :--- | :--- |
| **`E0211`** | `ReturnOutsideFunction` | Pass 3 | `return` statement appears outside any function, method, constructor, or lambda. |
| **`E0212`** | `MissingReturn` | Pass 3 | Non-`void` function or method has a reachable path that exits without `return`/`throw`. |
| **`E0213`** | `ReturnTypeMismatch` | Pass 3 | `return` expression type does not match the enclosing function's return type. |
| **`E0219`** | `BreakOrContinueOutsideLoop` | Pass 3 | `break` or `continue` appears outside any enclosing loop (or `switch` for `break`). |
| **`E0225`** | `NonConstantCaseValue` | Pass 3 | `switch` `case` expression cannot be evaluated as a compile-time constant. |
| **`E0243`** | `MainMethodSignatureInvalid` | Post-Pass (`binder.rs`) | Entry point `main` does not return `void`/`int32` or has params other than `()` / `(string[])` / `(char[][])`. |
| **`E0244`** | `MultipleMainMethodsFound` | Post-Pass (`binder.rs`) | More than one `main` entry point declared across the package. |
| **`E0272`** | `UninitializedVariableUsed` | Pass 3 | Local variable read before being definitely initialized on all incoming paths. |
| **`E0292`** | `SwitchClassMissingEqualityOperator` | Pass 3 | `switch` on a class instance uses value cases without `operator ==` or `operator !=`. |
| **`E0293`** | `IncompatibleSwitchCaseType` | Pass 3 | `case` expression type is incompatible with the `switch` discriminant type. |
| **`E0294`** | `DuplicateSwitchCaseConstant` | Pass 3 | Two `case` arms in the same `switch` match the same constant value. |
| **`E0295`** | `InvalidSwitchPatternTarget` | Pass 3 | `case instanceof T:` target is not a class, interface, or tuple type. |
| **`E0296`** | `TupleArityMismatchInCase` | Pass 3 | Tuple destructuring `case` pattern arity does not match the discriminant tuple arity. |
| **`E0298`** | `CannotThrowNull` | Pass 3 | `throw null;` attempts to throw a null literal. |
| **`E0315`** | `CatchTypeNotException` | Pass 3 | `catch (T e)` type `T` does not inherit from `solix.core.Exception`. |
| **`E0316`** | `ThrowTypeNotException` | Pass 3 | `throw expr;` operand type does not inherit from `solix.core.Exception`. |
| **`E0317`** | `AssertMessageNotString` | Pass 3 | Optional second message argument of `assert(cond, msg)` is not `string`. |
| **`E0322`** | `InexhaustiveEnumSwitch` | Pass 3 | `switch` over an `enum` neither covers every variant nor supplies a `default:` branch. |
| **`E0324`** | `InvalidExpressionStatement` | Pass 3 | Pure side-effect-free expression (e.g., `tick;` or `a + b;`) used as a standalone statement. |
| **`E0329`** | `UncatchableExceptionType` | Pass 3 | `catch` clause targets an uncatchable fatal error type such as `solix.core.ThreadAbortError`. |

### 6. Generics, Overloads & Call Resolution

| Code | `BindingError` Variant | Phase / Pass | Trigger Summary |
| :--- | :--- | :--- | :--- |
| **`E0214`** | `OverloadAmbiguity` | Pass 3 | Multiple overload candidates match the call's argument types equally well. |
| **`E0215`** | `NoMatchingOverload` | Pass 3 | No declared overload matches the supplied argument count and types. |
| **`E0216`** | `GenericArityMismatch` | Monomorphizer | Generic class/interface/function instantiated with the wrong number of type arguments. |
| **`E0238`** | `ArgumentCountMismatch` | Pass 3 | Call supplies fewer or more arguments than the callee's parameter list allows. |
| **`E0239`** | `ArgumentTypeMismatch` | Pass 3 | Specific positional argument type does not match the callee's parameter type. |
| **`E0297`** | `GenericTypeConstraintViolation` | Monomorphizer | Type argument fails to satisfy the generic parameter's interface/class constraint. |
| **`E0318`** | `GenericInstantiationDepthExceeded` | Monomorphizer | Recursive generic instantiation exceeds the monomorphizer's maximum nesting depth. |

### 7. Dependencies, Package Ownership & Supply Chain

| Code | `BindingError` Variant | Phase / Pass | Trigger Summary |
| :--- | :--- | :--- | :--- |
| **`E0289`** | `IncompatibleDependencyVersion` | Dependency Phase | Installed package versions do not satisfy the required SemVer major/medium/minor bound. |
| **`E0290`** | `ExternalPackageNotFound` | Dependency Phase | Declared dependency or `extern import` package is not found in the local package store. |
| **`E0291`** | `DependencyChecksumMismatch` | Dependency Phase | Resolved dependency `.slxb` SHA-256 digest does not match the pinned hash. |
| **`E0325`** | `DependencyMissingExportedAst` | Dependency Phase | Imported `.slxb`/`.slxp` dependency lacks embedded `SLXAST01` / export AST metadata. |
| **`E0326`** | `PackageOwnershipMismatch` | Pass 1 | File's `package` declaration does not match or reside under the manifest's root package. |
| **`E0327`** | `VisiblePackageConflict` | Dependency Phase | Two differing builds or major versions of the same package are simultaneously visible. |
| **`E0328`** | `PrivateDependencyTypeLeak` | Post-Pass (`binder.rs`) | Public member of a `TargetKind::Library` exposes a type from a `private` dependency. |

## Notable Semantic Diagnostics & Minimal Examples

The subsections below provide minimal failing `.slx` snippets and fixes for subtle semantic errors.

### `E0204` — `CyclicInheritance`

Pass 2 topologically sorts class hierarchies before calculating `ClassLayout` field offsets and `vtable` slots. Any cycle in `extends` makes instance size unbounded and fails immediately.

```solix
class A extends B {}   // E0204: Cyclic inheritance detected in class 'A'
class B extends A {}
```

**Fix:** Break the cycle using composition or a shared `interface`.

### `E0214` — `OverloadAmbiguity`

When two overloads are equally specific for a call's argument types (such as a `null` literal matching two unrelated reference overloads), the binder refuses to guess.

```solix
class Printer {
    public void print(string message) {}
    public void print(int32[] nums) {}
}

void demo(Printer printer) {
    printer.print(null);                // E0214: ambiguous between print(string) and print(int32[])
    printer.print(cast(null, string));  // OK: explicit target type disambiguates overload
}
```

### `E0226` & `E0227` — Strict `::` vs `.` Dispatch Separation

Solix strictly separates static lookup (`::`) from instance member access (`.`) so readers can distinguish class-level storage/dispatch from heap-instance dereferences without inspecting declarations.

```solix
class Counter {
    public static int32 total = 0;
    public int32 value = 1;
}

void demo(Counter counter) {
    int32 total_count = counter.total;   // E0226: StaticAccessViaDot -> use Counter::total
    int32 current_val = Counter::value;  // E0227: InstanceAccessViaScopeResolution -> use counter.value
}
```

### `E0272` — `UninitializedVariableUsed`

Pass 3 tracks `tracked_locals` and `initialized_locals` across control-flow branches. Reading a local that is only assigned along one branch of an `if` without an `else` triggers `E0272`.

```solix
int32 compute(bool flag) {
    int32 result;
    if (flag) {
        result = 10;
    }
    return result;   // E0272: 'result' may be uninitialized when flag == false
}
```

**Fix:** Initialize `int32 result = 0;` at declaration or assign `result` in every branch (including `else`).

### `E0292` — `SwitchClassMissingEqualityOperator`

Value-matching `case` arms in a `switch` over a class instance lower to `operator ==` comparisons. Classes that do not define `operator ==` (or `operator !=`) cannot be matched by value in `switch`.

```solix
class Point { public int32 coord_x; }

void classify(Point point, Point origin) {
    switch (point) {
        case origin: { break; }  // E0292: Point lacks 'operator ==' / 'operator !='
        default: { break; }
    }
}
```

**Fix:** Implement `public bool operator ==(Point other)` on `Point`, or use type-pattern cases (`case instanceof SubPoint:`).

### `E0319` — `CyclicStaticFieldDependency`

After Pass 3, `validate_static_field_dependencies` builds a dependency graph of `Class::field` references inside static field initializers so runtime `@init` order is well-defined.

```solix
class Alpha { public static int32 seed_a = Beta::seed_b + 1; }  // E0319: cycle Alpha::seed_a -> Beta::seed_b -> Alpha::seed_a
class Beta { public static int32 seed_b = Alpha::seed_a + 1; }
```

**Fix:** Initialize at least one static field with a constant or defer initialization into an explicit init method.

### `E0322` — `InexhaustiveEnumSwitch`

Switching on an `enum` value requires either an explicit `case` for every variant declared by the `enum` or a `default:` branch.

```solix
enum Color { Red, Green, Blue }

int32 code(Color c) {
    switch (c) {
        case Color::Red:   { return 1; }
        case Color::Green: { return 2; }
        // E0322: missing Color::Blue and no 'default:' branch
    }
}
```

### `E0327` — `VisiblePackageConflict`

During Phase 1 dependency expansion, if two `public` dependency chains expose incompatible major versions or differing SHA-256 builds of the same package name in `CompilationContext::visible_packages`, the compiler emits `E0327`. See the diamond-graph diagram in [Package Version Solver](../dependency_system/solver.md).

**Fix:** Keep internal transitive dependencies `visibility: private` (the default) in `manifest.yaml`, or align both upstream libraries onto a single compatible version of the shared dependency.

### `E0328` — `PrivateDependencyTypeLeak`

When compiling a `TargetKind::Library` package, every type appearing in a `public` class's `extends`/`implements` clauses, `public` fields, or `public` method signatures is audited by `validate_library_public_api_visibility`.

```solix
// In manifest.yaml: internal-codec has default visibility: private
import internal_codec::Token;

public class ApiClient {
    public Token parse(string raw) {   // E0328: public signature leaks private dep 'internal_codec'
        return Token::from(raw);
    }
}
```

**Fix:** Either promote `internal-codec` to `visibility: public` in `manifest.yaml` (via `solix add internal-codec --visibility public`), or restrict `parse` / wrap `Token` behind a `private` helper so the public library API only exposes owned or `public`-dependency types.

### `E0329` — `UncatchableExceptionType`

Stage 2 thread cancellation (`solix.core.ThreadAbortError`) is uncatchable by design so runaway `catch` / `finally` blocks cannot suppress forced VM shutdown. Any `catch (ThreadAbortError ...)` clause is rejected at compile time during Pass 3.

```solix
try {
    do_work();
} catch (ThreadAbortError err) {   // E0329: ThreadAbortError is uncatchable
    // unreachable
}
```

**Fix:** Catch `solix.core.ThreadInterruptedException` for cooperative Stage 1 cleanup instead of `ThreadAbortError`.

### 8. Attribute Annotations & Entry Point Validation (`E0340`–`E0353`)

| Code | `BindingError` Variant | Phase / Pass | Trigger Summary |
| :--- | :--- | :--- | :--- |
| **`E0340`** | `NotAnAttribute` | Post-Pass (`attributes.rs`) | Annotation target class does not extend `solix.core.Attribute`. |
| **`E0341`** | `AttributeMustBeAbstract` | Post-Pass (`attributes.rs`) | Subclass of `Attribute` is missing the `abstract` modifier. |
| **`E0342`** | `InvalidAttributeTarget` | Post-Pass (`attributes.rs`) | Annotation violates `@Target` constraints on the declaration kind. |
| **`E0343`** | `DuplicateAttribute` | Post-Pass (`attributes.rs`) | Attribute with `max == 1` applied more than once to the same declaration. |
| **`E0344`** | `UnknownAttributeArgument` | Post-Pass (`attributes.rs`) | Named, excess, or duplicate argument does not match any attribute field. |
| **`E0345`** | `MissingAttributeArgument` | Post-Pass (`attributes.rs`) | Required attribute field (no default value) was omitted. |
| **`E0346`** | `NonConstantAttributeArg` | Post-Pass (`attributes.rs`) | Attribute argument or field default is not a compile-time constant expression. |
| **`E0347`** | `InvalidAttributeFieldType` | Post-Pass (`attributes.rs`) | Attribute field type is not constant-compatible (after generic substitution). |
| **`E0348`** | `CyclicMetaAttribute` | Post-Pass (`attributes.rs`) | Cycle detected among meta-attributes on attribute classes. |
| **`E0349`** | `ConflictingAttributes` | Post-Pass (`attributes.rs`) | Two attributes linked by `@ConflictsWith<T>` are applied together. |
| **`E0350`** | `MissingRequiredAttribute` | Post-Pass (`attributes.rs`) | Attribute requires another attribute via `@Requires<T>` that is absent. |
| **`E0351`** | `AttributeCountOutOfRange` | Post-Pass (`attributes.rs`) | Attribute occurrence count violates `@Repeatable(min, max)` bounds (`min > 0` or `max > 1`). |
| **`E0352`** | `InvalidAttributeTypeArg` | Post-Pass (`attributes.rs`) | Invalid, missing, or conflicting generic type argument on an attribute. |
| **`E0353`** | `InvalidEntryPointSignature` | Post-Pass (`attributes.rs`) | `@EntryPoint` method is non-public, non-static (in a class), or has invalid return/parameter types. |

See [Attribute Annotations](../../language/attributes/README.md) and [Built-in Attributes](../../language/attributes/builtins.md) for full rules and examples.

---

## References

### Uses / Redirects To
- [Diagnostics Index](README.md) — Lists all compiler diagnostic categories and code ranges.
- [Diagnostic Format](diagnostic_format.md) — Specifies `CompilationDiagnostic::Bind`, `SourceSpan` mapping, and `Display` hygiene rules.
- [Parser Errors](parser_errors.md) — Documents upstream syntax and literal validation errors (`E0101`–`E0200`).
- [Emission Errors](emission_errors.md) — Documents downstream bytecode emission and container errors (`E0301`–`E0314`, `E9001`).
- [Binder Index](../pipeline/binder/README.md) — Maps Pass 1, Pass 2, Pass 3, and post-pass checks to the diagnostics in this catalog.

### Used By / Referenced From
- [Diagnostics Index](README.md) — Indexes `E0201`–`E0299` and `E0315`–`E0329`, `E0340`–`E0353` under the semantic binder subsystem.
- [Visibility Rules](../project_config/visibility_rules.md) — References `E0327` and `E0328` for transitive package visibility enforcement.
- [LSP Diagnostics](../../toolchain/services/lsp/diagnostics_and_actions.md) — Maps `E0201`–`E0328` codes to IDE diagnostic entries and documentation links.
