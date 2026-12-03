# Parser Diagnostics (`E0101`–`E0200`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/diagnostics/parsing.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Complete catalog of syntax parsing errors emitted by `ParsingError`.

| Code | Rust Variant | Message Template | Remediation |
| :--- | :--- | :--- | :--- |
| **`E0101`** | `ExpectedSemicolon` | Expected semicolon ';' after statement | Add a semicolon ';' to terminate this statement. |
| **`E0102`** | `ExpectedIdentifier` | Expected identifier name | Provide a valid symbol identifier name. |
| **`E0103`** | `ExpectedExpression` | Expected expression | Provide a valid expression (literal, identifier, calculation, or function call). |
| **`E0104`** | `ExpectedClosingDelimiter` | Expected closing delimiter | Add the matching closing delimiter (')', '}}', or ']') to balance the expression. |
| **`E0105`** | `ExpectedTypeName` | Expected type name | Provide a valid primitive or user-defined type name (e.g. int32, string, void). |
| **`E0106`** | `InvalidAssignmentTarget` | Invalid assignment target | Fix source or configuration mismatch. |
| **`E0107`** | `InvalidIncrementTarget` | Invalid operand for increment or decrement operator | Fix source or configuration mismatch. |
| **`E0108`** | `ArrayAllocationRequiresSize` | Array allocation requires size expression | Provide an array length expression between brackets, e.g. 'new int32[10]'. |
| **`E0109`** | `ExpectedLambdaArrow` | Expected '=>' arrow in lambda expression | Lambda expressions must use '=>' between parameters and body, e.g. '(x) => x + 1'. |
| **`E0110`** | `ExpectedTypeInCast` | Expected type name in cast expression | Cast expressions require a destination type: 'cast(expr, TargetType)'. |
| **`E0111`** | `PackageStatementNotFirst` | 'package' statement must be the very first statement in the file | Fix source or configuration mismatch. |
| **`E0112`** | `DuplicatePackageStatement` | Only one 'package' statement is allowed per file | Remove duplicate package statement. |
| **`E0113`** | `ImportAfterDeclaration` | Import statements must appear before class, interface, or enum declarations | Move all 'import' statements to the top of the file before type declarations. |
| **`E0114`** | `ClassInLocalScope` | Classes cannot be declared inside a function or method body | Move class declarations to the top level of the compilation unit. |
| **`E0115`** | `EnumInLocalScope` | Enums cannot be declared inside a function or method body | Move enum declarations to the top level of the compilation unit. |
| **`E0116`** | `InterfaceInLocalScope` | Interfaces cannot be declared inside a function or method body | Move interface declarations to the top level of the compilation unit. |
| **`E0117`** | `ModifierOnLocalVariable` | Access modifiers are not allowed on local variables | Fix source or configuration mismatch. |
| **`E0118`** | `OperatorOutsideClass` | Operator overloads can only be declared inside a class body | Move this operator overload inside a class definition. |
| **`E0119`** | `ConstructorOutsideClass` | Constructors can only be declared inside a class body | Move this constructor inside a class definition. |
| **`E0120`** | `SolitaryDeclarationInBranchOrLoop` | SolitaryDeclarationInBranchOrLoop | Inspect compiler/manifest diagnostics. |
| **`E0121`** | `CaseLabelNotConstant` | Case label must be a constant literal | Case labels in switch statements must be integer, character, or string literals. |
| **`E0122`** | `StatementBeforeCaseInSwitch` | Statement without a preceding case in switch | Move statement inside a 'case' or 'default' branch. |
| **`E0123`** | `MethodInsideMethod` | Methods cannot be declared inside another method | Move method declaration to class or file level, or use a lambda closure instead. |
| **`E0124`** | `ReturnOutsideFunction` | 'return' statement outside of function or method body | Return statements can only be executed inside functions, methods, or lambdas. |
| **`E0125`** | `InterfaceDestructor` | Interfaces cannot declare destructors | Fix source or configuration mismatch. |
| **`E0126`** | `InterfaceField` | Interfaces must not declare instance fields | Fix source or configuration mismatch. |
| **`E0127`** | `InterfaceMethodWithBody` | Interface methods cannot have a body | Replace the method body with a semicolon ';'. |
| **`E0128`** | `StatementDirectlyInClass` | Executable statements or bare blocks are not allowed directly in class body | Move statements inside a method or constructor. |
| **`E0129`** | `MultipleDestructorsInClass` | Class cannot declare multiple destructors | A class can only have at most one destructor '~ClassName()'. |
| **`E0130`** | `InvalidDestructorModifier` | Destructors cannot have static, virtual, override, or abstract modifiers | Remove invalid modifiers from destructor declaration. |
| **`E0131`** | `DestructorNameMismatch` | Destructor name does not match enclosing class name | The destructor name must exactly match the enclosing class name prefixed with '~'. |
| **`E0132`** | `DestructorParameters` | Destructors cannot accept parameters | Remove parameters; destructors must have an empty parameter list '()'. |
| **`E0133`** | `ConstructorNameMismatch` | Constructor name does not match enclosing class name | The constructor name must exactly match the enclosing class name. |
| **`E0134`** | `ConstructorReturnType` | Constructors must not specify a return type | Remove return type from constructor declaration. |
| **`E0135`** | `InvalidOperatorOverload` | Operator cannot be overloaded | Only standard arithmetic, comparison, and indexing operators can be overloaded. |
| **`E0136`** | `VariadicParameterNotLast` | Variadic parameter must be the last parameter in parameter list | Move the variadic pack parameter to the end of the parameter list. |
| **`E0137`** | `ExternWithBody` | Extern function or method cannot have a body implementation | Fix source or configuration mismatch. |
| **`E0138`** | `AbstractOrNativeMethodWithBody` | Abstract or native method cannot have a body | Replace the method body with a semicolon ';'. |
| **`E0139`** | `ExpectedBlock` | Expected block enclosed in braces '{{ ... }}' | Provide a block statement enclosed in curly braces '{{ ... }}'. |
| **`E0140`** | `TryMissingCatchOrFinally` | 'try' statement must have at least one 'catch' or 'finally' clause | Add a 'catch' block or 'finally' block after the 'try' statement. |
| **`E0141`** | `MalformedCatchParameter` | Malformed catch parameter clause | Fix source or configuration mismatch. |
| **`E0142`** | `MalformedSwitch` | Malformed switch statement condition | Fix source or configuration mismatch. |
| **`E0143`** | `MalformedForLoop` | Malformed for-loop statement | For loops require three semicolon-separated clauses: 'for (init; cond; step)'. |
| **`E0144`** | `MalformedWhileCondition` | Malformed while-loop condition | Enclose while loop condition in parentheses: 'while (condition)'. |
| **`E0145`** | `MalformedDoWhile` | Malformed do-while loop statement | Do-while loops require 'while (condition);' after the statement body. |
| **`E0146`** | `MalformedAlias` | Malformed alias statement | Alias statements must follow the pattern: 'alias NewName = TargetType;'. |
| **`E0147`** | `UnexpectedToken` | Unexpected token | Remove or replace this unexpected token with valid Solix grammar. |
| **`E0148`** | `ExpressionNestingDepthExceeded` | Expression nesting depth exceeded maximum limit of 512 | Simplify the expression by breaking it into intermediate variables. |
| **`E0149`** | `RequiredParameterAfterDefaultParameter` | Required parameter cannot follow optional parameter with default value | Move optional parameters with default values after all required parameters. |
| **`E0150`** | `IntegerLiteralOverflow` | Integer literal exceeds 64-bit capacity | Reduce the integer literal value to fit within 64 bits (<= 18446744073709551615). |
| **`E0151`** | `InvalidEscapeSequence` | Invalid escape sequence in literal | Fix source or configuration mismatch. |
| **`E0152`** | `EmptyCharacterLiteral` | Empty character literal | Character literals must contain exactly one character: 'a'. |
| **`E0153`** | `MultiCharacterLiteral` | Character literal contains multiple characters | Fix source or configuration mismatch. |
| **`E0154`** | `ExternWithInitializer` | Extern variable declaration cannot have an initializer | Remove the initializer expression from the extern variable declaration. |
| **`E0155`** | `ExternInsideFunction` | Extern modifier is not allowed inside a local function or block | Move the extern declaration to package or module scope. |
| **`E0156`** | `InvalidExternModifier` | Extern modifier cannot be combined with '{modifier}' | Remove either 'extern' or the conflicting modifier. |
| **`E0157`** | `DotNotAllowedInTypePath` | Dot '.' is not allowed in type paths; use '::' instead | Fix source or configuration mismatch. |
| **`E0158`** | `UnknownControlFlowKeyword` | Unknown statement or identifier '{identifier}' | Did you mean '{suggestion}'? |
| **`E0159`** | `SourceLimitExceeded` | Compilation source file limit exceeded (maximum 65,536 sources) | Fix source or configuration mismatch. |
| **`E0160`** | `ExpectedOpenParen` | Expected opening parenthesis '(' | Add an opening parenthesis '(' to group the expression or argument list. |
| **`E0161`** | `ExpectedCloseBrace` | Expected closing brace '}}' | Add a closing brace '}}' to terminate this block or body. |
| **`E0162`** | `ExpectedOpenBrace` | Expected opening brace '{{' | Add an opening brace '{{' to begin this block or body. |
| **`E0163`** | `ExpectedCloseBracket` | Expected closing bracket ']' | Add a closing bracket ']' to terminate the array index or dimension. |
| **`E0164`** | `ExpectedOpenBracket` | Expected opening bracket '[' | Add an opening bracket '[' to begin the array dimension. |
| **`E0165`** | `ExpectedCloseAngle` | Expected closing angle bracket '>' | Add a closing angle bracket '>' to close the type argument list. |
| **`E0166`** | `ExpectedColonInTernary` | Expected ':' in ternary conditional expression | Fix source or configuration mismatch. |
| **`E0167`** | `ExpectedColonInCase` | Expected ':' after case or default label in switch | Add a ':' after the case value or default label. |
| **`E0168`** | `ExpectedColonAfterSuper` | Expected ':' before super constructor invocation | Add a ':' before 'super(...)' constructor delegation. |
| **`E0169`** | `ExpectedCommaInCast` | Expected ',' between expression and target type in cast expression | Cast expression syntax requires: 'cast(expression, TargetType)'. |
| **`E0170`** | `ExpectedConstructorCallOrSize` | Expected constructor call or array size expression after 'new' | Fix source or configuration mismatch. |
| **`E0171`** | `UnexpectedQuestionOperator` | Unexpected '?' operator | Remove or properly form the ternary conditional expression. |
| **`E0172`** | `DuplicateModifierOnDeclaration` | Duplicate modifier '{modifier}' on declaration | Remove the redundant modifier. |
| **`E0173`** | `ConflictingVisibilityModifiers` | Conflicting visibility modifiers: cannot combine '{modifier1}' and '{modifier2}' | Fix source or configuration mismatch. |
| **`E0174`** | `StaticOnFreeFunction` | The 'static' modifier is not allowed on package-level functions | Remove 'static'; top-level package functions are already package-scoped. |
| **`E0175`** | `StandaloneFieldWithAccessModifier` | Access modifier '{modifier}' is not allowed on standalone statements | Move variable declarations with access modifiers into a class definition. |
| **`E0176`** | `MalformedFunctionPointerType` | Malformed function pointer type signature | Function pointer types must follow: 'ReturnType(*)(ParamType1, ParamType2)'. |
| **`E0177`** | `ExpectedCatchOrFinallyBlock` | Expected 'catch' or 'finally' block after 'try' | A 'try' block must be followed by at least one 'catch' or 'finally' block. |
| **`E0178`** | `ExpectedIdentifierInParameter` | Expected identifier in parameter declaration | Provide a parameter name following the parameter type. |
| **`E0179`** | `ExpectedParameterList` | Expected parameter list '(...)' in function or method declaration | Add parameter list parentheses '()' after the function name. |
| **`E0180`** | `ExpectedInterfaceList` | Expected interface identifier list after 'implements' | Provide one or more comma-separated interface names after 'implements'. |
| **`E0181`** | `ExpectedSuperclassList` | Expected superclass identifier after 'extends' | Provide the superclass name after 'extends'. |
| **`E0182`** | `ExpectedEnumBrace` | Expected '{{' enclosing enum variant body | Enclose enum variants in curly braces '{{ ... }}'. |
| **`E0183`** | `ExpectedSwitchBrace` | Expected '{{' enclosing switch body | Enclose switch cases in curly braces '{{ ... }}'. |
| **`E0184`** | `DuplicateDefaultInSwitch` | Switch statement cannot contain more than one 'default' clause | Remove the redundant 'default' branch. |
| **`E0185`** | `ModifierOnModuleStatement` | Modifiers are not allowed on package or import statements | Remove modifiers from package or import statements. |
| **`E0186`** | `ExpectedExpressionInIndex` | Expected index expression inside brackets '[]' | Provide an expression between index brackets '[index]'. |
| **`E0187`** | `EmptyTupleExpression` | Empty tuple expressions '()' are not permitted; tuples require at least one element | Add at least one element to the tuple: '(item,)' or '(item1, item2)'. |
| **`E0188`** | `MalformedTypeBound` | Malformed type bound or constraint | Type bounds must follow valid generic constraint syntax. |
| **`E0189`** | `ExpectedConditionInIf` | Expected condition expression in 'if' statement | Provide a boolean condition inside parentheses: 'if (condition)'. |
| **`E0190`** | `ExpectedConditionInWhile` | Expected condition expression in 'while' loop | Provide a boolean condition inside parentheses: 'while (condition)'. |
| **`E0191`** | `EmptyEnumDeclaration` | Enum declaration must contain at least one variant | Add at least one variant inside the enum body. |
| **`E0192`** | `UnexpectedSemicolon` | Unexpected standalone semicolon outside statement context | Remove extraneous semicolon ';'. |
| **`E0193`** | `MissingOperatorInExpression` | Consecutive expressions without an intervening operator | Add an operator between adjacent expressions or sub-expressions. |
| **`E0194`** | `MalformedConstructorChaining` | Malformed constructor chaining invocation: expected 'super(...)' or 'this(...)' | Fix source or configuration mismatch. |
| **`E0195`** | `InvalidTopLevelToken` | Unexpected token at top level: '{token}' | Fix source or configuration mismatch. |
| **`E0196`** | `InvalidClassModifier` | Modifier '{modifier}' is not valid on class declarations | Fix source or configuration mismatch. |
| **`E0197`** | `InvalidInterfaceModifier` | Modifier '{modifier}' is not valid on interface declarations | Valid interface modifiers are: 'public', 'private', 'protected', 'internal'. |
| **`E0198`** | `InvalidEnumModifier` | Modifier '{modifier}' is not valid on enum declarations | Valid enum modifiers are: 'public', 'private', 'protected', 'internal'. |
| **`E0199`** | `InvalidFreeFunctionModifier` | Modifier '{modifier}' is not valid on package-level functions | Fix source or configuration mismatch. |
| **`E0200`** | `InvalidOperatorModifier` | Modifier '{modifier}' is not valid on operator overload declarations | Valid operator modifiers are: 'public', 'inline'. |

---

## References

### Uses / Redirects To
- [Diagnostics Index](README.md) — Parent diagnostics index.

### Used By / Referenced From
- [Diagnostics Index](README.md) — Parent diagnostics index.
- [LSP Diagnostics](../../toolchain/services/lsp/diagnostics.md) — IDE error links.
