# Semantic Binder Diagnostics (`E0201`–`E0299`, `E0315`–`E0328`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/diagnostics/binding.rs`](../../../../crates/solix-compilation/src/diagnostics/binding.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Semantic binder diagnostics (`E0201`–`E0299` and `E0315`–`E0328`) are emitted by `BindingError` in `crates/solix-compilation/src/diagnostics/binding.rs` during `BinderPhase`. After syntax parsing produces a `ProgramAst`, the semantic binder executes multi-pass resolution across symbol tables, type aliases, class and interface inheritance hierarchies, generic instantiations, method overrides, control-flow reachability, definite initialization, and cross-package dependency boundaries. Any violation of Solix's static type system, visibility model, ARC ownership rules, or package dependency isolation produces a structured `BindingError` bound to the offending `SourceSpan`.

Unlike syntax errors, semantic errors frequently span relationships between two or more declarations—such as an overridden method narrowing visibility (`E0268`), a public library API exposing a type from a `private` dependency (`E0328`), or a static field initializer cycle (`E0319`). Each `BindingError` variant implements `miette::Diagnostic` with a `solix::binder::*` identifier, contextual string parameters naming the exact symbols or types involved, and an actionable `#[help(...)]` hint. For the unified wrapper contract, see [Diagnostic Format](diagnostic_format.md); for upstream syntax diagnostics, see [Parser Errors](parser_errors.md).

> [!IMPORTANT]
> Dependency verification diagnostics (`E0289`–`E0291`, `E0325`–`E0328`) enforce Solix's supply-chain and package-isolation guarantees at compile time, preventing tampered artifacts, version conflicts, and private dependency type leaks from reaching [Emission Errors](emission_errors.md).

## Binder Error Architecture

`BindingError` enforces `#![forbid(unsafe_code)]` and exposes `error_code(&self) -> &'static str` and `source_span(&self) -> SourceSpan`, along with convenience constructors `undefined_symbol(name, span)` and `type_mismatch(expected, found, span)`. All 113 variants (`E0201`–`E0299` and `E0315`–`E0328`) carry a `SourceSpan` so IDE clients such as [LSP Diagnostics](../../toolchain/services/lsp/diagnostics.md) can underline the exact declaration, expression, or import site.

## Error Code Catalog

### `E0201` — UndefinedSymbol

`E0201` (`solix::binder::undefined_symbol`) is emitted when an identifier cannot be resolved in the current lexical scope, enclosing class hierarchy, or imported package symbols. Static name resolution requires every referenced variable, type, or function to be declared or imported before use. To resolve `E0201`, declare the symbol in scope, fix any typo, or add the required `import` statement.

### `E0202` — DuplicateSymbol

`E0202` (`solix::binder::duplicate_symbol`) is emitted when two top-level declarations or namespace members share the same identifier within the same scope. Unique symbol names are required to prevent ambiguous linkage and symbol-table collisions. To resolve `E0202`, rename one of the declarations or remove the duplicate definition.

### `E0203` — TypeMismatch

`E0203` (`solix::binder::type_mismatch`) is emitted when an expression's resolved type is incompatible with the expected target type in an assignment, initialization, or typed context. Solix does not perform implicit narrowing or unrelated conversions. To resolve `E0203`, supply an expression of the expected type or apply an explicit `cast(expr, TargetType)` when a valid conversion exists.

### `E0204` — CyclicInheritance

`E0204` (`solix::binder::cyclic_inheritance`) is emitted when a class's `extends` chain forms a cycle back to itself. Cyclic class inheritance makes vtable construction and field layout size calculation impossible. To resolve `E0204`, break the cycle in the `extends` hierarchy.

### `E0205` — InvalidBaseClass

`E0205` (`solix::binder::invalid_base_class`) is emitted when a `class` attempts to extend a type that is not a valid inheritable class (such as an interface, enum, or primitive), accompanied by a diagnostic `reason`. Classes may only extend concrete or abstract classes via `extends`. To resolve `E0205`, extend a valid class or use `implements` for interfaces.

### `E0206` — UnimplementedInterfaceMethod

`E0206` (`solix::binder::unimplemented_interface_method`) is emitted when a concrete class declares `implements InterfaceName` without implementing every required method signature from that interface. All non-abstract classes must fulfill their interface contracts. To resolve `E0206`, implement the missing `{method_signature}` in the class.

### `E0207` — MethodOverrideMismatch

`E0207` (`solix::binder::override_mismatch`) is emitted when an `override` method's parameter types or return type do not match the superclass method signature. Virtual dispatch requires signature compatibility across the vtable slot. To resolve `E0207`, align the overriding method's parameters and return type with the superclass definition.

### `E0208` — PrivateAccessViolation

`E0208` (`solix::binder::private_access_violation`) is emitted when code outside `{owner_class}` attempts to read, write, or invoke a `private` member. `private` encapsulates internal state strictly within the declaring class. To resolve `E0208`, access the member through a `public` or `protected` accessor, or widen its visibility if intended.

### `E0209` — ProtectedAccessViolation

`E0209` (`solix::binder::protected_access_violation`) is emitted when code outside `{owner_class}` and its subclasses attempts to access a `protected` member. `protected` restricts access to the declaring class hierarchy. To resolve `E0209`, access the member from within a subclass or expose a `public` API.

### `E0210` — CannotAssignToConst

`E0210` (`solix::binder::assign_to_const`) is emitted when an assignment or mutating operation targets an immutable or `const` variable. `const` bindings are read-only after initialization. To resolve `E0210`, remove `const` if mutation is required, or assign to a mutable variable.

### `E0211` — ReturnOutsideFunction

`E0211` (`solix::binder::return_outside_function`) is emitted during semantic binding when a `return` statement appears outside any function, method, constructor, or lambda context. To resolve `E0211`, move the `return` statement inside a callable body.

### `E0212` — MissingReturn

`E0212` (`solix::binder::missing_return`) is emitted when a non-`void` function or method has at least one reachable control-flow path that exits without returning a value of `{expected_type}`. Control-flow analysis guarantees every non-`void` call produces a typed return value. To resolve `E0212`, ensure all branches end with a `return` statement or `throw`.

### `E0213` — ReturnTypeMismatch

`E0213` (`solix::binder::return_type_mismatch`) is emitted when a `return` statement's expression type does not match the enclosing function's declared return type (including returning a value from a `void` function or omitting a value in a non-`void` function). To resolve `E0213`, return an expression compatible with `{expected}`.

### `E0214` — OverloadAmbiguity

`E0214` (`solix::binder::overload_ambiguity`) is emitted when a call to an overloaded method or function matches multiple candidate signatures equally well for `{argument_types}`. Solix refuses to guess between equally specific overloads. To resolve `E0214`, disambiguate the arguments using explicit `cast(...)` conversions.

### `E0215` — NoMatchingOverload

`E0215` (`solix::binder::no_matching_overload`) is emitted when no overload of `{method_name}` is compatible with the supplied `{argument_types}`. To resolve `E0215`, check the argument count and types against the available method signatures.

### `E0216` — GenericArityMismatch

`E0216` (`solix::binder::generic_arity_mismatch`) is emitted when a generic class, interface, or function `{template_name}` is instantiated with `{found}` type arguments instead of the declared `{expected}` count. To resolve `E0216`, pass the exact number of type arguments required by the generic definition.

### `E0217` — CannotInstantiateAbstractType

`E0217` (`solix::binder::instantiate_abstract`) is emitted when `new TypeName(...)` targets an `abstract` class or an `interface`. Abstract types and interfaces have incomplete implementations and cannot be instantiated directly. To resolve `E0217`, instantiate a concrete subclass that implements all abstract and interface methods.

### `E0218` — SuperConstructorMustBeFirst

`E0218` (`solix::binder::super_must_be_first`) is emitted when a `: super(...)` invocation is placed after other statements in a constructor body. Base-class fields must be initialized before subclass logic executes. To resolve `E0218`, ensure `: super(...)` runs before any subclass statements.

### `E0219` — BreakOrContinueOutsideLoop

`E0219` (`solix::binder::break_outside_loop`) is emitted when `break` or `continue` appears outside any enclosing `for`, `while`, `do-while`, or (for `break`) `switch` statement. To resolve `E0219`, remove the statement or place it inside an enclosing loop or switch.

### `E0220` — InvalidOperatorOverload

`E0220` (`solix::binder::invalid_operator_overload`) is emitted when an `operator` overload violates arity or signature rules (for example, a binary operator not taking `1` parameter or a unary operator not taking `0` parameters). To resolve `E0220`, adjust the operator parameter list to match its arity.

### `E0221` — NonIndexableType

`E0221` (`solix::binder::non_indexable_type`) is emitted when subscript indexing `target[index]` is applied to `{found}`, which is neither an array, tuple, nor a class overloading `operator []`. To resolve `E0221`, index only indexable types or implement `operator []`.

### `E0222` — NonCallableType

`E0222` (`solix::binder::non_callable_type`) is emitted when call syntax `target(...)` is applied to an expression of type `{found}` that is not a function, method, closure, or function pointer. To resolve `E0222`, invoke only callable targets.

### `E0223` — CannotInferType

`E0223` (`solix::binder::cannot_infer_type`) is emitted when local `var` or lambda parameter type inference lacks sufficient context to determine a concrete static type. To resolve `E0223`, add an explicit type annotation.

### `E0224` — AmbiguousImport

`E0224` (`solix::binder::ambiguous_import`) is emitted when an unqualified symbol `{symbol_name}` matches multiple imported declarations across `candidates`. Solix rejects ambiguous unqualified lookups to prevent silent shadowing. To resolve `E0224`, qualify the reference with its full `package::Symbol` path.

### `E0225` — NonConstantCaseValue

`E0225` (`solix::binder::non_constant_case_value`) is emitted when a `switch` `case` label expression cannot be evaluated as a compile-time constant or valid pattern. To resolve `E0225`, use literal constants or enum variants in `case` labels.

### `E0226` — StaticAccessViaDot

`E0226` (`solix::binder::static_access_via_dot`) is emitted when a `static` member or enum variant is accessed via `.` instead of `::`. Solix enforces `::` for static and namespace access and `.` for instance access. To resolve `E0226`, replace `.` with `::`.

### `E0227` — InstanceAccessViaScopeResolution

`E0227` (`solix::binder::instance_access_via_scope_resolution`) is emitted when an instance field or method is accessed via `::` instead of `.`. Instance members require a receiver object with `.`. To resolve `E0227`, replace `::` with `.`.

### `E0228` — InvalidSuperCall

`E0228` (`solix::binder::invalid_super_call`) is emitted when `: super(...)` is used in a constructor of a class that has no explicit `extends` superclass. To resolve `E0228`, remove `: super(...)` or declare a base class with `extends`.

### `E0229` — InvalidWeakModifier

`E0229` (`solix::binder::invalid_weak_modifier`) is emitted when the `weak` reference modifier is applied to a non-reference value type `{found}` (such as `int32` or `bool`). `weak` exists solely to break ARC reference cycles on heap-allocated class or interface references. To resolve `E0229`, remove `weak` or change the type to a class or interface reference.

### `E0230` — CircularAlias

`E0230` (`solix::binder::circular_alias`) is emitted when `alias` declarations form a cycle back to `{alias_name}`. Type aliases must resolve to a concrete underlying type in finite steps. To resolve `E0230`, break the cyclic alias chain.

### `E0231` — UnresolvedAliasTarget

`E0231` (`solix::binder::unresolved_alias_target`) is emitted when the target type `{target_name}` of an `alias` declaration cannot be resolved in scope. To resolve `E0231`, ensure the target type is declared or imported.

### `E0232` — CannotResolveImport

`E0232` (`solix::binder::cannot_resolve_import`) is emitted when an `import` path references a package or symbol that does not exist in the workspace or resolved dependency graph. To resolve `E0232`, verify the package name, dependency entry in `manifest.yaml`, and symbol spelling.

### `E0233` — DuplicateLocalVariable

`E0233` (`solix::binder::duplicate_local_variable`) is emitted when a local variable `{name}` is redeclared in the same lexical scope. Preventing duplicate local bindings avoids accidental shadowing bugs. To resolve `E0233`, rename one of the local variables.

### `E0234` — DuplicateParameterName

`E0234` (`solix::binder::duplicate_parameter_name`) is emitted when a function, method, or constructor declares two parameters with the same `{name}`. To resolve `E0234`, give every parameter a unique identifier.

### `E0235` — CannotInheritFromFinalClass

`E0235` (`solix::binder::cannot_inherit_from_final_class`) is emitted when a class attempts to `extends` a class marked `final`. `final` classes seal their implementation against subclassing. To resolve `E0235`, remove `final` from the base class or use composition instead of inheritance.

### `E0236` — SuperclassMustBeClass

`E0236` (`solix::binder::superclass_must_be_class`) is emitted when an `extends` clause names a type `{found}` that is not a class (such as an `interface` or `enum`). To resolve `E0236`, use a class after `extends`, or use `implements` for interfaces.

### `E0237` — ImplementedTypeMustBeInterface

`E0237` (`solix::binder::implemented_type_must_be_interface`) is emitted when an `implements` clause names a type `{found}` that is not an `interface`. To resolve `E0237`, list only interfaces in `implements`, and use `extends` for a superclass.

### `E0238` — ArgumentCountMismatch

`E0238` (`solix::binder::argument_count_mismatch`) is emitted when a function or method call supplies `{found}` arguments but the target signature requires `{expected}` arguments. To resolve `E0238`, pass the exact number of required arguments.

### `E0239` — ArgumentTypeMismatch

`E0239` (`solix::binder::argument_type_mismatch`) is emitted when argument `{parameter_index}` has type `{found}` which is incompatible with the parameter's declared `{expected}` type. To resolve `E0239`, pass a compatible value or use an explicit `cast(...)` if valid.

### `E0240` — FieldInitializerTypeMismatch

`E0240` (`solix::binder::field_initializer_type_mismatch`) is emitted when a class field's default initializer expression evaluates to `{found}` rather than the field's declared `{expected}` type. To resolve `E0240`, update the initializer expression or the field type so they match.

### `E0241` — MemberAccessOnNonCompositeType

`E0241` (`solix::binder::member_access_on_non_composite_type`) is emitted when `.member_name` is accessed on a primitive or non-composite type `{found}` that has no instance fields or methods. To resolve `E0241`, access members only on class, interface, or composite values.

### `E0242` — SuperConstructorArgumentMismatch

`E0242` (`solix::binder::super_constructor_argument_mismatch`) is emitted when `: super(...)` passes `{found}` arguments but no base-class constructor accepts that count (expected `{expected}`). To resolve `E0242`, match the argument list of a declared superclass constructor.

### `E0243` — MainMethodSignatureInvalid

`E0243` (`solix::binder::main_method_signature_invalid`) is emitted when the configured entry point function (default `main`, or overridden via `profiles.<profile>.entrypoint` or `--entry`) has an invalid signature. Entry points must return `int32` or `void` and accept `()` or `(string[]` / `char[][])`. To resolve `E0243`, update the entry point signature to match one of the supported forms.

### `E0244` — MultipleMainMethodsFound

`E0244` (`solix::binder::multiple_main_methods_found`) is emitted when `{count}` candidate `main` entry point functions are discovered across the package without an explicit disambiguating `profiles.<profile>.entrypoint` or `--entry` setting. To resolve `E0244`, keep a single `main` entry point or select one explicitly.

### `E0245` — DuplicateEnumVariant

`E0245` (`solix::binder::duplicate_enum_variant`) is emitted when an `enum` declares two variants with the same `{variant_name}`. Variant identifiers must be unique within an enum. To resolve `E0245`, rename or remove the duplicate variant.

### `E0246` — EnumExplicitValueNotInteger

`E0246` (`solix::binder::enum_explicit_value_not_integer`) is emitted when an explicit discriminant value assigned to `{variant_name}` evaluates to `{found}` instead of an integer constant. Enum variants are backed by integer discriminants. To resolve `E0246`, supply a compile-time integer expression.

### `E0247` — UnaryOperatorTypeMismatch

`E0247` (`solix::binder::unary_operator_type_mismatch`) is emitted when a unary operator (`-`, `!`, `~`, `++`, `--`) is applied to an incompatible `{operand_type}`. To resolve `E0247`, apply the operator only to a supported operand type.

### `E0248` — BinaryOperatorTypeMismatch

`E0248` (`solix::binder::binary_operator_type_mismatch`) is emitted when a binary operator cannot operate on `{left_type}` and `{right_type}` (and no matching operator overload exists). To resolve `E0248`, convert one or both operands to compatible types or implement the appropriate operator overload.

### `E0249` — LogicalConditionNotBoolean

`E0249` (`solix::binder::logical_condition_not_boolean`) is emitted when the condition of an `if`, `while`, `do-while`, `for`, or ternary `? :` expression evaluates to `{found}` instead of `bool`. Solix forbids implicit truthiness coercions from integers or pointers. To resolve `E0249`, use a boolean expression or explicit comparison.

### `E0250` — ArrayLengthNotInteger

`E0250` (`solix::binder::array_length_not_integer`) is emitted when the size expression in `new Type[len]` evaluates to `{found}` instead of an integer type. To resolve `E0250`, supply an integer expression for the array length.

### `E0251` — IndexExpressionNotInteger

`E0251` (`solix::binder::index_expression_not_integer`) is emitted when an array subscript `arr[idx]` uses an index of type `{found}` rather than an integer type (when no custom `operator []` accepts `{found}`). To resolve `E0251`, pass an integer index expression.

### `E0252` — TupleIndexOutOfRange

`E0252` (`solix::binder::tuple_index_out_of_range`) is emitted when a tuple element access uses `{index}` greater than or equal to the tuple's element count `{size}`. Tuple indices are zero-based and statically bounds-checked. To resolve `E0252`, use an index in `0..size`.

### `E0253` — CannotAssignToReadOnly

`E0253` (`solix::binder::cannot_assign_to_read_only`) is emitted when an assignment writes to a read-only target `{name}` such as an immutable property, loop variable, or fixed binding. To resolve `E0253`, avoid mutating `{name}` or assign to a mutable variable.

### `E0254` — VoidTypeNotAllowedHere

`E0254` (`solix::binder::void_type_not_allowed_here`) is emitted when `void` is used as the type of a variable, parameter, field, array element, or cast target. `void` is valid solely as a callable return type. To resolve `E0254`, replace `void` with a concrete value or reference type.

### `E0255` — UnknownTypeInDeclaration

`E0255` (`solix::binder::unknown_type_in_declaration`) is emitted when a declaration references `{type_name}` which cannot be resolved in the current scope or imports. To resolve `E0255`, verify the type name spelling or add the required `import`.

### `E0256` — DuplicateFieldDeclaration

`E0256` (`solix::binder::duplicate_field_declaration`) is emitted when `{class_name}` declares two fields with the same `{field_name}`. Field names must be unique within a class. To resolve `E0256`, rename or remove the duplicate field.

### `E0257` — DuplicateMethodDeclaration

`E0257` (`solix::binder::duplicate_method_declaration`) is emitted when `{class_name}` declares two methods with identical `{method_signature}` (name and parameter types). Overloads must differ in parameter arity or parameter types. To resolve `E0257`, remove the duplicate method or distinguish its parameter list.

### `E0258` — DuplicateConstructorDeclaration

`E0258` (`solix::binder::duplicate_constructor_declaration`) is emitted when a class declares two constructors with identical `{constructor_signature}`. Constructor overloads must have distinct parameter lists. To resolve `E0258`, remove the duplicate constructor or change its parameters.

### `E0259` — ConstructorChainingCycle

`E0259` (`solix::binder::constructor_chaining_cycle`) is emitted when `: this(...)` delegations between constructors of a class form a cycle. Circular constructor chaining would cause infinite recursion during object initialization. To resolve `E0259`, break the `: this(...)` delegation cycle.

### `E0260` — ThisUsedOutsideInstanceMethod

`E0260` (`solix::binder::this_used_outside_instance_method`) is emitted when `this` is referenced inside a `static` method or package-level free function where no receiver instance exists. To resolve `E0260`, remove `this` or make the method an instance method.

### `E0261` — SuperUsedOutsideSubclass

`E0261` (`solix::binder::super_used_outside_subclass`) is emitted when `super` is referenced inside a class that has no declared superclass via `extends`. To resolve `E0261`, remove `super` or extend a base class.

### `E0262` — StaticMethodAccessViaInstance

`E0262` (`solix::binder::static_method_access_via_instance`) is emitted when a `static` method is invoked on an instance expression using `.` instead of `ClassName::method()`. To resolve `E0262`, invoke the static method via `ClassName::method()`.

### `E0263` — InstanceMethodAccessViaStatic

`E0263` (`solix::binder::instance_method_access_via_static`) is emitted when an instance method is invoked statically using `ClassName::method()` without an object receiver. To resolve `E0263`, invoke the method on an instance variable using `.`.

### `E0264` — AbstractMethodInNonAbstractClass

`E0264` (`solix::binder::abstract_method_in_non_abstract_class`) is emitted when a concrete class declares an `abstract` method without marking the class itself `abstract`. Concrete classes must be fully instantiable. To resolve `E0264`, mark `{class_name}` as `abstract` or provide a method body.

### `E0265` — NonAbstractClassMissingAbstractImpl

`E0265` (`solix::binder::non_abstract_class_missing_abstract_impl`) is emitted when a concrete subclass inherits an `abstract` method `{missing_method}` from a base class without implementing it. To resolve `E0265`, implement `{missing_method}` or mark `{class_name}` as `abstract`.

### `E0266` — InterfaceFieldNotConstant

`E0266` (`solix::binder::interface_field_not_constant`) is emitted when a field declared in an `interface` is not a `const` compile-time constant. Interfaces cannot hold mutable per-instance state. To resolve `E0266`, declare the field `const` with a compile-time literal initializer.

### `E0267` — FinalMethodOverridden

`E0267` (`solix::binder::final_method_overridden`) is emitted when a subclass attempts to override a method marked `final` in `{base_class}`. `final` explicitly prevents subclass overrides. To resolve `E0267`, remove the override or remove `final` from the base method.

### `E0268` — NarrowingVisibilityInOverride

`E0268` (`solix::binder::narrowing_visibility_in_override`) is emitted when an overriding method reduces visibility relative to the base method (for example, overriding a `public` method with `private` or `protected`). Narrowing visibility breaks Liskov substitutability through base-class references. To resolve `E0268`, keep the visibility at least as permissive as `{original_visibility}`.

### `E0269` — InvalidCastType

`E0269` (`solix::binder::invalid_cast_type`) is emitted when `cast(expr, TargetType)` attempts to convert between unrelated `{source_type}` and `{target_type}` with no inheritance or numeric conversion path. To resolve `E0269`, cast only between related class/interface hierarchies or compatible numeric primitives.

### `E0270` — InvalidTypeForInstanceOf

`E0270` (`solix::binder::invalid_type_for_instance_of`) is emitted when the right-hand operand of `instanceof` is `{found}` rather than a nominal `class` or `interface` type. Primitive and non-nominal types have no runtime class tag for `instanceof`. To resolve `E0270`, use a class or interface type on the right-hand side of `instanceof`.

### `E0271` — DeadCodeAfterReturnOrThrow

`E0271` (`solix::binder::dead_code_after_return_or_throw`) is emitted when statements follow an unconditional `return` or `throw` in the same block. Unreachable code often indicates a control-flow mistake. To resolve `E0271`, remove the unreachable statements.

### `E0272` — UninitializedVariableUsed

`E0272` (`solix::binder::uninitialized_variable_used`) is emitted when definite-assignment analysis detects a read of local variable `{variable_name}` before it has been assigned on all incoming paths. Solix forbids reading uninitialized stack slots. To resolve `E0272`, initialize `{variable_name}` at declaration or along every branch before reading it.

### `E0273` — DuplicateAccessModifier

`E0273` (`solix::binder::duplicate_access_modifier`) is emitted during semantic modifier validation when an access modifier (`public`, `private`, `protected`, or `internal`) is specified more than once. To resolve `E0273`, remove the duplicate modifier.

### `E0274` — ConflictingModifierCombination

`E0274` (`solix::binder::conflicting_modifier_combination`) is emitted when incompatible modifiers (such as `abstract` and `final`, or `static` and `virtual`) are combined on a single declaration. To resolve `E0274`, remove one of `{modifier1}` or `{modifier2}`.

### `E0275` — ModifierNotApplicableToDeclaration

`E0275` (`solix::binder::modifier_not_applicable_to_declaration`) is emitted when `{modifier}` is applied to a `{declaration_kind}` that does not support it. To resolve `E0275`, remove `{modifier}` from the declaration.

### `E0276` — VirtualOnNonMethod

`E0276` (`solix::binder::virtual_on_non_method`) is emitted when `virtual` is applied to a field, free function, or non-method declaration. Only class instance methods participate in vtable dispatch. To resolve `E0276`, remove `virtual`.

### `E0277` — OverrideOnNonMethod

`E0277` (`solix::binder::override_on_non_method`) is emitted when `override` is applied to a declaration other than a class method. To resolve `E0277`, remove `override`.

### `E0278` — NativeOnNonMethodOrFunction

`E0278` (`solix::binder::native_on_non_method_or_function`) is emitted when `native` is applied to a field, class, or non-callable declaration. `native` binds callable declarations to host FFI functions. To resolve `E0278`, remove `native`.

### `E0279` — InlineOnNonMethodOrFunction

`E0279` (`solix::binder::inline_on_non_method_or_function`) is emitted when `inline` is applied to a non-callable declaration. Only functions and methods can be inlined. To resolve `E0279`, remove `inline`.

### `E0280` — StaticOnConstructorOrDestructor

`E0280` (`solix::binder::static_on_constructor_or_destructor`) is emitted when `static` is applied to a constructor or destructor. Constructors and destructors always operate on an instance lifecycle. To resolve `E0280`, remove `static`.

### `E0281` — VisibilityOnDestructor

`E0281` (`solix::binder::visibility_on_destructor`) is emitted when an access modifier (`public`, `private`, `protected`, or `internal`) is placed on a destructor. Destructors are invoked solely by ARC cleanup and have no caller-facing visibility. To resolve `E0281`, remove the access modifier from `~ClassName()`.

### `E0282` — OverrideWithoutBaseMethod

`E0282` (`solix::binder::override_without_base_method`) is emitted when a method marked `override` does not match any method in its superclass chain. Requiring `override` to match an existing base method catches silent typos in method names or signatures. To resolve `E0282`, fix the signature to match the base method or remove `override`.

### `E0283` — OverrideNonVirtualMethod

`E0283` (`solix::binder::override_non_virtual_method`) is emitted when a subclass attempts to `override` a method `{method_name}` in `{base_class}` that was not declared `virtual`. Solix requires explicit opt-in with `virtual` on base methods. To resolve `E0283`, mark the base method `virtual` or remove `override`.

### `E0284` — DestructorInvocationDirect

`E0284` (`solix::binder::destructor_invocation_direct`) is emitted when user code attempts to call a `~ClassName()` destructor directly. Direct destructor calls would violate ARC lifetime invariants and risk double-destruction. To resolve `E0284`, remove the explicit destructor call and let ARC manage object cleanup.

### `E0285` — ExternSymbolMissingSignature

`E0285` (`solix::binder::extern_symbol_missing_signature`) is emitted when an `extern` function or variable omits explicit parameter or value types. FFI linkage cannot infer types across binary boundaries. To resolve `E0285`, specify explicit types for the `extern` symbol.

### `E0286` — ParameterDefaultValueMismatch

`E0286` (`solix::binder::parameter_default_value_mismatch`) is emitted when a default parameter expression's type `{found}` does not match the parameter's declared `{expected}` type. To resolve `E0286`, update the default value expression to match `{expected}`.

### `E0287` — InvalidExpressionInConstantContext

`E0287` (`solix::binder::invalid_expression_in_constant_context`) is emitted when a `const` initializer, enum value, or constant-folded context contains a runtime-only expression (such as a non-constant call or mutable variable). To resolve `E0287`, use only literal constants, basic arithmetic, and `const` references.

### `E0288` — BitwiseOperatorOnNonInteger

`E0288` (`solix::binder::bitwise_operator_on_non_integer`) is emitted when a bitwise operator (`&`, `|`, `^`, `<<`, `>>`, `~`) is applied to a non-integer type `{found}` (such as `bool` or `float64`). To resolve `E0288`, apply bitwise operators only to integer operands.

### `E0289` — IncompatibleDependencyVersion

`E0289` (`solix::binder::incompatible_dependency_version`) is emitted when dependency resolution finds conflicting version requirements for package `{name}` that cannot be unified under Solix's semver compatibility rules (same major version and compatible minimum). To resolve `E0289`, align the version constraints in `manifest.yaml`.

### `E0290` — ExternalPackageNotFound

`E0290` (`solix::binder::external_package_not_found`) is emitted when a declared dependency `{name}` cannot be located in the local package store or configured paths. To resolve `E0290`, run `solix install` or verify the package name and path in `manifest.yaml`.

### `E0291` — DependencyChecksumMismatch

`E0291` (`solix::binder::dependency_checksum_mismatch`) is emitted when a resolved dependency artifact's SHA-256 digest (`{actual_sha256}`) does not match the pinned compile-time digest (`{expected_sha256}`). This security gate detects mutated, corrupted, or tampered packages. To resolve `E0291`, restore or re-fetch the authentic package artifact (or pass `--no-verify` only when intentionally testing locally modified dependencies).

### `E0292` — SwitchClassMissingEqualityOperator

`E0292` (`solix::binder::switch_class_missing_equality_operator`) is emitted when a `switch` statement matches class instances using equality cases, but `{class_name}` implements neither `operator ==` nor `operator !=`. To resolve `E0292`, implement `operator ==` or `operator !=` on `{class_name}`.

### `E0293` — IncompatibleSwitchCaseType

`E0293` (`solix::binder::incompatible_switch_case_type`) is emitted when a `case` value of type `{case_type}` is incompatible with the `switch` discriminant of type `{discriminant_type}`. To resolve `E0293`, ensure every `case` expression matches or is assignable to `{discriminant_type}`.

### `E0294` — DuplicateSwitchCaseConstant

`E0294` (`solix::binder::duplicate_switch_case_constant`) is emitted when two `case` branches in the same `switch` evaluate to the same constant `{case_value}`. Duplicate case constants create unreachable or ambiguous branches. To resolve `E0294`, remove or merge the duplicate `case`.

### `E0295` — InvalidSwitchPatternTarget

`E0295` (`solix::binder::invalid_switch_pattern_target`) is emitted when a `case instanceof <Type>` pattern targets `{found}`, which is not a class, interface, or tuple type. To resolve `E0295`, use a nominal class, interface, or tuple type in `case instanceof`.

### `E0296` — TupleArityMismatchInCase

`E0296` (`solix::binder::tuple_arity_mismatch_in_case`) is emitted when a tuple `case` pattern has `{case_arity}` elements while the `switch` discriminant tuple has `{disc_arity}` elements. To resolve `E0296`, match the element count of the discriminant tuple.

### `E0297` — GenericTypeConstraintViolation

`E0297` (`solix::binder::generic_type_constraint_violation`) is emitted when a type argument `{actual}` passed for generic parameter `{type_param}` does not satisfy its `{expected}` bound (class inheritance or interface implementation). To resolve `E0297`, pass a type argument that implements or extends `{expected}`.

### `E0298` — CannotThrowNull

`E0298` (`solix::binder::cannot_throw_null`) is emitted when `throw null;` is written. Exception unwinding requires a non-null `solix::core::Exception` instance. To resolve `E0298`, throw a constructed `Exception` instance.

### `E0299` — NegativeArrayLength

`E0299` (`solix::binder::negative_array_length`) is emitted when a constant-folded array allocation size evaluates to a negative integer. Array capacities cannot be negative. To resolve `E0299`, specify a non-negative integer length.

### `E0315` — CatchTypeNotException

`E0315` (`solix::binder::catch_type_not_exception`) is emitted when a `catch` clause parameter `{catch_type}` does not inherit from `solix::core::Exception`. Structured exception handling restricts caught types to the `Exception` hierarchy. To resolve `E0315`, catch `solix::core::Exception` or a subclass of it.

### `E0316` — ThrowTypeNotException

`E0316` (`solix::binder::throw_type_not_exception`) is emitted when a `throw` expression has type `{throw_type}` that does not inherit from `solix::core::Exception`. To resolve `E0316`, throw an instance of a class extending `solix::core::Exception`.

### `E0317` — AssertMessageNotString

`E0317` (`solix::binder::assert_message_not_string`) is emitted when the optional failure message expression in `assert(condition, message)` has type `{found}` instead of `string`. To resolve `E0317`, pass a `string` expression for the assertion message.

### `E0318` — GenericInstantiationDepthExceeded

`E0318` (`solix::binder::generic_instantiation_depth_exceeded`) is emitted when recursive generic type instantiation exceeds `{maximum_depth}` for `{class_name}`. Bounding instantiation depth prevents non-terminating monomorphization on infinitely recursive generic types. To resolve `E0318`, break the self-referential generic expansion.

### `E0319` — CyclicStaticFieldDependency

`E0319` (`solix::binder::cyclic_static_field_dependency`) is emitted when static field initializers reference one another in a cycle (`{cycle_path}`). Static initialization order must be acyclic to guarantee deterministic startup state. To resolve `E0319`, break the circular dependency between static field initializers.

### `E0320` — VirtualCallInDestructorForbidden

`E0320` (`solix::binder::virtual_call_in_destructor_forbidden`) is emitted when a destructor calls a `virtual` or `override` method on `this`. During destruction, subclass state may already be torn down, making virtual dispatch unsafe. To resolve `E0320`, call only non-virtual, `private`, or `static` helpers inside destructors.

### `E0321` — SymbolCollidesWithPackageName

`E0321` (`solix::binder::symbol_collides_with_package_name`) is emitted when a top-level declaration `{symbol_name}` has the same name as a segment of `{package_name}`, creating an ambiguous `::` path. To resolve `E0321`, rename the top-level declaration.

### `E0322` — InexhaustiveEnumSwitch

`E0322` (`solix::binder::inexhaustive_enum_switch`) is emitted when a `switch` over `{enum_name}` omits an explicit `default:` branch. Because enum values can arise from casts or external inputs, Solix requires an explicit `default:` fallback. To resolve `E0322`, add a `default:` branch to the `switch`.

### `E0323` — CyclicInterfaceInheritance

`E0323` (`solix::binder::cyclic_interface_inheritance`) is emitted when an `interface`'s superinterface graph contains a cycle involving `{interface_name}`. To resolve `E0323`, break the cyclic inheritance chain between interfaces.

### `E0324` — InvalidExpressionStatement

`E0324` (`solix::binder::invalid_expression_statement`) is emitted when a standalone expression statement has no side effects (for example, referencing a function name `tick;` without calling `tick()`, or writing `a + b;` without assigning it). Rejecting pure expressions in statement position catches common missing-parenthesis bugs. To resolve `E0324`, add `()` for a call, assign the result, or remove the statement.

### `E0325` — DependencyMissingExportedAst

`E0325` (`solix::binder::dependency_missing_exported_ast`) is emitted when a project attempts to import a compiled dependency `{name}` whose `.slxb` or `.slxp` artifact was built without embedded export AST metadata. Type checking against compiled libraries requires exported AST signatures. To resolve `E0325`, recompile `{name}` as a library (`kind: library` or `--kind library`) or enable `embed_ast: true` / `--embed-ast`.

### `E0326` — PackageOwnershipMismatch

`E0326` (`solix::binder::package_ownership_mismatch`) is emitted when a source file declares `package {declared_package};` that does not match or reside under the project's `{root_package}` namespace. Enforcing package ownership prevents projects from hijacking foreign namespaces. To resolve `E0326`, declare `package {root_package};` or a subpackage `{root_package}.<submodule>;`.

### `E0327` — VisiblePackageConflict

`E0327` (`solix::binder::visible_package_conflict`) is emitted when two distinct content-addressed builds or versions (`{existing_identity}` and `{conflicting_identity}`) of package `{name}` are both exposed in the visible-package dictionary. Allowing two incompatible builds of the same visible package would break type identity across modules. To resolve `E0327`, mark differing transitive dependencies as `visibility: private` (the default) or align their versions.

### `E0328` — PrivateDependencyTypeLeak

`E0328` (`solix::binder::private_dependency_type_leak`) is emitted when a `public` library API member `{member_name}` exposes a type `{type_name}` originating from a `private` dependency `{referenced_package}`. Downstream consumers of the library cannot resolve types from private transitive dependencies. To resolve `E0328`, mark `{referenced_package}` as `visibility: public` in `manifest.yaml` (or `--deps ...:public`), or restrict `{member_name}` to non-public visibility.

---

## References

### Uses / Redirects To
- [Diagnostics Index](README.md) — Lists all compiler diagnostic categories and code ranges.
- [Diagnostic Format](diagnostic_format.md) — Specifies `CompilationDiagnostic::Bind`, `SourceSpan` mapping, and `Display` hygiene rules.
- [Parser Errors](parser_errors.md) — Documents upstream syntax and literal validation errors (`E0101`–`E0200`).
- [Emission Errors](emission_errors.md) — Documents downstream bytecode emission and container errors (`E0301`–`E0314`, `E9001`).

### Used By / Referenced From
- [Diagnostics Index](README.md) — Indexes `E0201`–`E0299` and `E0315`–`E0328` under the semantic binder subsystem.
- [LSP Diagnostics](../../toolchain/services/lsp/diagnostics.md) — Maps `E0201`–`E0328` codes to IDE diagnostic entries and documentation links.
