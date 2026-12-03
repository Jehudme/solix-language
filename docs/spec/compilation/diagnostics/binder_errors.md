# Semantic Binder Diagnostics (`E0201`–`E0300`, `E0315`–`E0328`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/diagnostics/binding.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Complete catalog of semantic analysis, visibility, inheritance, and dependency ownership errors emitted by `BindingError`.

| Code | Rust Variant | Message Template | Remediation |
| :--- | :--- | :--- | :--- |
| **`E0201`** | `UndefinedSymbol` | Undefined symbol '{symbol_name}' | Ensure the symbol is declared or imported into the current scope. |
| **`E0202`** | `DuplicateSymbol` | Duplicate symbol declaration '{symbol_name}' | Choose a unique identifier or remove the redundant declaration. |
| **`E0203`** | `TypeMismatch` | Type mismatch: expected '{expected}', found '{found}' | Provide an expression compatible with the expected type or use an explicit cast. |
| **`E0204`** | `CyclicInheritance` | Cyclic inheritance detected in class '{class_name}' | Break the cyclic dependency in class inheritance. |
| **`E0205`** | `InvalidBaseClass` | Invalid superclass '{base_name}': {reason} | Fix source or configuration mismatch. |
| **`E0206`** | `UnimplementedInterfaceMethod` | UnimplementedInterfaceMethod | Inspect compiler/manifest diagnostics. |
| **`E0207`** | `MethodOverrideMismatch` | Method override mismatch for '{method_name}' in superclass '{super_class}': {reason} | Fix source or configuration mismatch. |
| **`E0208`** | `PrivateAccessViolation` | PrivateAccessViolation | Inspect compiler/manifest diagnostics. |
| **`E0209`** | `ProtectedAccessViolation` | ProtectedAccessViolation | Inspect compiler/manifest diagnostics. |
| **`E0210`** | `CannotAssignToConst` | Cannot assign to immutable or const variable '{variable_name}' | Remove the 'const' modifier if this variable must be mutable. |
| **`E0211`** | `ReturnOutsideFunction` | Return statement outside function or method | Move this return statement inside a function or method body. |
| **`E0212`** | `MissingReturn` | Non-void function '{method_name}' must return a value of type '{expected_type}' | Ensure all code paths return an expression matching the declared return type. |
| **`E0213`** | `ReturnTypeMismatch` | Return type mismatch: expected '{expected}', found '{found}' | Change the returned expression to match the declared return type. |
| **`E0214`** | `OverloadAmbiguity` | Ambiguous method call '{method_name}' for arguments '({argument_types})' | Disambiguate the call with explicit type casts. |
| **`E0215`** | `NoMatchingOverload` | No matching overload for '{method_name}' with arguments '({argument_types})' | Verify method argument types or provide a suitable overload. |
| **`E0216`** | `GenericArityMismatch` | GenericArityMismatch | Inspect compiler/manifest diagnostics. |
| **`E0217`** | `CannotInstantiateAbstractType` | Cannot instantiate abstract class or interface '{type_name}' | Instantiate a concrete subclass that implements all required methods. |
| **`E0218`** | `SuperConstructorMustBeFirst` | SuperConstructorMustBeFirst | Inspect compiler/manifest diagnostics. |
| **`E0219`** | `BreakOrContinueOutsideLoop` | Break or continue statement outside of loop | Break and continue statements can only appear within loop bodies. |
| **`E0220`** | `InvalidOperatorOverload` | Invalid operator overload '{operator_name}': {reason} | Binary operators require 1 parameter; unary operators require 0 parameters. |
| **`E0221`** | `NonIndexableType` | Type '{found}' cannot be indexed with array brackets | Array subscript indexing is only valid on arrays and tuples. |
| **`E0222`** | `NonCallableType` | Type '{found}' cannot be invoked as a function | Only function pointers, methods, and closures can be invoked. |
| **`E0223`** | `CannotInferType` | Cannot infer type for expression | Provide an explicit type annotation. |
| **`E0224`** | `AmbiguousImport` | AmbiguousImport | Inspect compiler/manifest diagnostics. |
| **`E0225`** | `NonConstantCaseValue` | Case switch label must be a compile-time constant expression | Use literal constants or enum variants as case values. |
| **`E0226`** | `StaticAccessViaDot` | StaticAccessViaDot | Inspect compiler/manifest diagnostics. |
| **`E0227`** | `InstanceAccessViaScopeResolution` | InstanceAccessViaScopeResolution | Inspect compiler/manifest diagnostics. |
| **`E0228`** | `InvalidSuperCall` | Keyword 'super' cannot be used in a class with no superclass | Remove the ': super(...)' invocation or specify a base class with 'extends'. |
| **`E0229`** | `InvalidWeakModifier` | Modifier 'weak' can only be applied to reference types, found '{found}' | Remove 'weak' or change the field to a class or interface reference type. |
| **`E0230`** | `CircularAlias` | Circular alias detected in '{alias_name}' | Break the cyclic alias chain. |
| **`E0231`** | `UnresolvedAliasTarget` | Cannot resolve alias target '{target_name}' | Ensure the aliased type exists and is in scope. |
| **`E0232`** | `CannotResolveImport` | Cannot resolve import '{import_path}': package or symbol not found | Ensure the imported package and symbol exist. |
| **`E0233`** | `DuplicateLocalVariable` | Duplicate local variable declaration '{name}' | Fix source or configuration mismatch. |
| **`E0234`** | `DuplicateParameterName` | Duplicate parameter name '{name}' in parameter list | Parameter names within a declaration must be unique. |
| **`E0235`** | `CannotInheritFromFinalClass` | Cannot inherit from class '{class_name}' | Final classes cannot be extended. |
| **`E0236`** | `SuperclassMustBeClass` | Type '{found}' cannot be used as a superclass; expected a class | Only classes can be extended via 'extends'. |
| **`E0237`** | `ImplementedTypeMustBeInterface` | Type '{found}' cannot be used in 'implements' clause; expected an interface | Only interfaces can be implemented via 'implements'. |
| **`E0238`** | `ArgumentCountMismatch` | Function or method expects {expected} argument(s), but {found} were provided | Provide the exact number of required arguments. |
| **`E0239`** | `ArgumentTypeMismatch` | Argument {parameter_index} type mismatch: expected '{expected}', found '{found}' | Pass an argument matching the expected parameter type or use an explicit cast. |
| **`E0240`** | `FieldInitializerTypeMismatch` | FieldInitializerTypeMismatch | Inspect compiler/manifest diagnostics. |
| **`E0241`** | `MemberAccessOnNonCompositeType` | Cannot access member '{member_name}' on non-composite type '{found}' | Member access '.' is only valid on classes, interfaces, or structs. |
| **`E0242`** | `SuperConstructorArgumentMismatch` | Super constructor expects {expected} argument(s), but {found} were provided | Provide arguments matching the base class constructor definition. |
| **`E0243`** | `MainMethodSignatureInvalid` | Invalid entry point signature: {reason} | Fix source or configuration mismatch. |
| **`E0244`** | `MultipleMainMethodsFound` | Multiple 'main' entry point functions discovered ({count} found across package) | Fix source or configuration mismatch. |
| **`E0245`** | `DuplicateEnumVariant` | Duplicate variant '{variant_name}' in enum '{enum_name}' | Each variant identifier in an enum must be unique. |
| **`E0246`** | `EnumExplicitValueNotInteger` | Explicit value for enum variant '{variant_name}' must be an integer, found '{found}' | Enum variant values must evaluate to integer constants. |
| **`E0247`** | `UnaryOperatorTypeMismatch` | Unary operator '{operator}' cannot be applied to operand of type '{operand_type}' | Apply the unary operator to a compatible operand type. |
| **`E0248`** | `BinaryOperatorTypeMismatch` | BinaryOperatorTypeMismatch | Inspect compiler/manifest diagnostics. |
| **`E0249`** | `LogicalConditionNotBoolean` | Conditional expression must evaluate to 'bool', found '{found}' | Ensure loop or if conditions produce boolean values. |
| **`E0250`** | `ArrayLengthNotInteger` | Array size expression must evaluate to an integer type, found '{found}' | Specify array sizes using integer expressions. |
| **`E0251`** | `IndexExpressionNotInteger` | Array index expression must evaluate to an integer type, found '{found}' | Subscript index expressions must evaluate to integers. |
| **`E0252`** | `TupleIndexOutOfRange` | Tuple index {index} out of range for tuple of size {size} | Tuple indices are 0-based and must be less than the tuple element count. |
| **`E0253`** | `CannotAssignToReadOnly` | Cannot assign to read-only target '{name}' | Target is read-only and cannot be modified. |
| **`E0254`** | `VoidTypeNotAllowedHere` | Type 'void' is only valid as a return type and cannot be used here | Variables, parameters, and fields cannot be of type 'void'. |
| **`E0255`** | `UnknownTypeInDeclaration` | Unknown type '{type_name}' in declaration | Ensure the declared type name exists and is imported. |
| **`E0256`** | `DuplicateFieldDeclaration` | Duplicate field '{field_name}' in class '{class_name}' | Field names within a class must be unique. |
| **`E0257`** | `DuplicateMethodDeclaration` | Duplicate method '{method_signature}' in class '{class_name}' | Method signatures within a class must be unique. |
| **`E0258`** | `DuplicateConstructorDeclaration` | Duplicate constructor signature '{constructor_signature}' | Constructor overloads must have distinct parameter lists. |
| **`E0259`** | `ConstructorChainingCycle` | Constructor chaining cycle detected in constructor '{constructor_name}' | Avoid recursive ': this(...)' constructor delegations. |
| **`E0260`** | `ThisUsedOutsideInstanceMethod` | ThisUsedOutsideInstanceMethod | Inspect compiler/manifest diagnostics. |
| **`E0261`** | `SuperUsedOutsideSubclass` | Keyword 'super' can only be used inside subclasses with a declared superclass | Ensure the enclosing class extends a base class before using 'super'. |
| **`E0262`** | `StaticMethodAccessViaInstance` | StaticMethodAccessViaInstance | Inspect compiler/manifest diagnostics. |
| **`E0263`** | `InstanceMethodAccessViaStatic` | InstanceMethodAccessViaStatic | Inspect compiler/manifest diagnostics. |
| **`E0264`** | `AbstractMethodInNonAbstractClass` | Abstract method '{method_name}' declared in non-abstract class '{class_name}' | Declare the enclosing class 'abstract' or provide a method body. |
| **`E0265`** | `NonAbstractClassMissingAbstractImpl` | NonAbstractClassMissingAbstractImpl | Inspect compiler/manifest diagnostics. |
| **`E0266`** | `InterfaceFieldNotConstant` | Fields in interfaces must be compile-time constants | Declare interface fields 'const' with compile-time literal initializers. |
| **`E0267`** | `FinalMethodOverridden` | Cannot override final method '{method_name}' from base class '{base_class}' | Final methods cannot be overridden in derived classes. |
| **`E0268`** | `NarrowingVisibilityInOverride` | NarrowingVisibilityInOverride | Inspect compiler/manifest diagnostics. |
| **`E0269`** | `InvalidCastType` | Cannot cast expression of type '{source_type}' to '{target_type}' (unrelated types) | Ensure types are related by inheritance or numeric conversion paths. |
| **`E0270`** | `InvalidTypeForInstanceOf` | InvalidTypeForInstanceOf | Inspect compiler/manifest diagnostics. |
| **`E0271`** | `DeadCodeAfterReturnOrThrow` | Unreachable statement detected after return or throw | Remove unreachable statements after unconditional control flow divergence. |
| **`E0272`** | `UninitializedVariableUsed` | Local variable '{variable_name}' used before being initialized | Initialize local variables before reading their value. |
| **`E0273`** | `DuplicateAccessModifier` | Duplicate access modifier '{modifier}' | Remove duplicate access modifiers. |
| **`E0274`** | `ConflictingModifierCombination` | Cannot combine '{modifier1}' and '{modifier2}' modifiers | Remove one of the conflicting modifiers. |
| **`E0275`** | `ModifierNotApplicableToDeclaration` | Modifier '{modifier}' is not applicable to {declaration_kind} declarations | Remove modifier invalid for this declaration kind. |
| **`E0276`** | `VirtualOnNonMethod` | Modifier 'virtual' can only be applied to methods inside a class | Remove 'virtual'; only class methods can be virtual. |
| **`E0277`** | `OverrideOnNonMethod` | Modifier 'override' can only be applied to methods inside a class | Remove 'override'; only class methods can be overrides. |
| **`E0278`** | `NativeOnNonMethodOrFunction` | Modifier 'native' can only be applied to functions or methods | Remove 'native'; only callable declarations can be native. |
| **`E0279`** | `InlineOnNonMethodOrFunction` | Modifier 'inline' can only be applied to functions or methods | Remove 'inline'; only callable declarations can be inline. |
| **`E0280`** | `StaticOnConstructorOrDestructor` | Modifier 'static' cannot be applied to constructors or destructors | Constructors and destructors cannot be declared static. |
| **`E0281`** | `VisibilityOnDestructor` | Access modifiers cannot be applied to destructors | Destructors have no visibility modifier; remove 'public', 'private', etc. |
| **`E0282`** | `OverrideWithoutBaseMethod` | Method '{method_name}' marked 'override' does not override any base class method | Ensure the method signature matches a virtual method in a superclass. |
| **`E0283`** | `OverrideNonVirtualMethod` | OverrideNonVirtualMethod | Inspect compiler/manifest diagnostics. |
| **`E0284`** | `DestructorInvocationDirect` | Destructors cannot be invoked directly; they are managed automatically | Remove explicit destructor call; ARC cleans up objects automatically. |
| **`E0285`** | `ExternSymbolMissingSignature` | Extern symbol '{symbol_name}' is missing an explicit type signature | Provide explicit types for extern functions and variables. |
| **`E0286`** | `ParameterDefaultValueMismatch` | ParameterDefaultValueMismatch | Inspect compiler/manifest diagnostics. |
| **`E0287`** | `InvalidExpressionInConstantContext` | Expression cannot be evaluated in a constant context: {reason} | Fix source or configuration mismatch. |
| **`E0288`** | `BitwiseOperatorOnNonInteger` | Bitwise operator '{operator}' can only be applied to integer types, found '{found}' | Fix source or configuration mismatch. |
| **`E0289`** | `IncompatibleDependencyVersion` | Incompatible dependency version for package '{name}': {reason} | Fix source or configuration mismatch. |
| **`E0290`** | `ExternalPackageNotFound` | External package '{name}' not found: {reason} | Install the package using 'solix install' or verify the package name. |
| **`E0291`** | `DependencyChecksumMismatch` | DependencyChecksumMismatch | Inspect compiler/manifest diagnostics. |
| **`E0292`** | `SwitchClassMissingEqualityOperator` | SwitchClassMissingEqualityOperator | Inspect compiler/manifest diagnostics. |
| **`E0293`** | `IncompatibleSwitchCaseType` | IncompatibleSwitchCaseType | Inspect compiler/manifest diagnostics. |
| **`E0294`** | `DuplicateSwitchCaseConstant` | Duplicate case value '{case_value}' detected in switch statement. | Remove or combine duplicate case branches. |
| **`E0295`** | `InvalidSwitchPatternTarget` | InvalidSwitchPatternTarget | Inspect compiler/manifest diagnostics. |
| **`E0296`** | `TupleArityMismatchInCase` | TupleArityMismatchInCase | Inspect compiler/manifest diagnostics. |
| **`E0297`** | `GenericTypeConstraintViolation` | GenericTypeConstraintViolation | Inspect compiler/manifest diagnostics. |
| **`E0298`** | `CannotThrowNull` | Cannot throw 'null' literal | Throw expressions must evaluate to a non-null instance of an Exception class. |
| **`E0299`** | `NegativeArrayLength` | Array dimension length cannot be negative | Array length expressions must evaluate to a non-negative integer. |
| **`E0315`** | `CatchTypeNotException` | Catch clause type '{catch_type}' does not inherit from 'solix.core.Exception' | Catch clauses can only target classes that extend 'solix.core.Exception'. |
| **`E0316`** | `ThrowTypeNotException` | Throw statement type '{throw_type}' does not inherit from 'solix.core.Exception' | Throw statements can only throw classes that extend 'solix.core.Exception'. |
| **`E0317`** | `AssertMessageNotString` | Assertion message expression must be of type 'string', found '{found}' | Fix source or configuration mismatch. |
| **`E0318`** | `GenericInstantiationDepthExceeded` | GenericInstantiationDepthExceeded | Inspect compiler/manifest diagnostics. |
| **`E0319`** | `CyclicStaticFieldDependency` | Cyclic dependency detected in static field initializers: {cycle_path} | Break the circular dependency between static field initializers. |
| **`E0320`** | `VirtualCallInDestructorForbidden` | VirtualCallInDestructorForbidden | Inspect compiler/manifest diagnostics. |
| **`E0321`** | `SymbolCollidesWithPackageName` | SymbolCollidesWithPackageName | Inspect compiler/manifest diagnostics. |
| **`E0322`** | `InexhaustiveEnumSwitch` | Inexhaustive switch on enum '{enum_name}' requires an explicit 'default' branch | Provide an explicit 'default' case to safely handle arbitrary or cast enum values. |
| **`E0323`** | `CyclicInterfaceInheritance` | Cyclic inheritance detected in interface '{interface_name}' | Break the cyclic dependency in interface inheritance. |
| **`E0324`** | `InvalidExpressionStatement` | {message} | Fix source or configuration mismatch. |
| **`E0325`** | `DependencyMissingExportedAst` | DependencyMissingExportedAst | Inspect compiler/manifest diagnostics. |
| **`E0326`** | `PackageOwnershipMismatch` | PackageOwnershipMismatch | Inspect compiler/manifest diagnostics. |
| **`E0327`** | `VisiblePackageConflict` | VisiblePackageConflict | Inspect compiler/manifest diagnostics. |
| **`E0328`** | `PrivateDependencyTypeLeak` | PrivateDependencyTypeLeak | Inspect compiler/manifest diagnostics. |

---

## References

### Uses / Redirects To
- [Diagnostics Index](README.md) — Parent diagnostics index.

### Used By / Referenced From
- [Diagnostics Index](README.md) — Parent diagnostics index.
- [LSP Diagnostics](../../toolchain/services/lsp/diagnostics.md) — IDE error links.
