# Parser Diagnostics (`E0101`–`E0200`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/diagnostics/parsing.rs`](../../../../crates/solix-compilation/src/diagnostics/parsing.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Parser diagnostics (`E0101`–`E0200`) are emitted by `ParsingError` in `crates/solix-compilation/src/diagnostics/parsing.rs` during `ParserPhase`, when the recursive-descent and Pratt expression parser transforms the token stream into a `ProgramAst`. In addition to grammar violations—such as missing delimiters, misplaced `package` or `import` statements, illegal local type declarations, and invalid modifier combinations—the parser performs deferred literal validation (`E0150`–`E0153`) and enforces structural bounds such as the 32-level expression nesting ceiling (`E0148`).

Emitting fine-grained `ParsingError` variants rather than a single generic syntax error lets the compiler pinpoint exact recovery sites, suggest misspelled control-flow keywords (`E0158`), and guide developers toward Solix-specific rules such as `::` scope resolution in type paths (`E0157`). Every variant implements `miette::Diagnostic` with a `solix::parser::*` code, a labeled `SourceSpan`, and a remediation hint. For the unified wrapper contract, see [Diagnostic Format](diagnostic_format.md); for upstream lexical errors, see [Lexer Errors](lexer_errors.md).

> [!NOTE]
> Errors `E0160`–`E0200` provide granular per-delimiter, per-clause, and per-declaration-kind diagnostics so IDE integrations such as [LSP Diagnostics](../../toolchain/services/lsp/diagnostics.md) can highlight exact missing tokens instead of failing with a generic `E0147` (`UnexpectedToken`).

## Parser Error Architecture

`ParsingError` enforces `#![forbid(unsafe_code)]` and exposes `error_code(&self) -> &'static str`, `source_span(&self) -> SourceSpan`, and `from_span(span, construct)`. Most variants carry only `span: SourceSpan`, while contextual diagnostics such as `InvalidExternModifier`, `DuplicateModifierOnDeclaration`, `ConflictingVisibilityModifiers`, `StandaloneFieldWithAccessModifier`, `InvalidTopLevelToken`, `InvalidClassModifier`, `InvalidInterfaceModifier`, `InvalidEnumModifier`, `InvalidFreeFunctionModifier`, `InvalidOperatorModifier`, and `UnknownControlFlowKeyword` embed owned `String` fields for the offending token, modifier, or Levenshtein-matched keyword suggestion.

## Error Code Catalog

### `E0101` — ExpectedSemicolon

`E0101` (`solix::parser::expected_semicolon`) is emitted when a statement, declaration, or expression statement ends without a terminating `;`. Solix requires explicit semicolons to separate statements unambiguously without newline-sensitivity heuristics. To resolve `E0101`, add a semicolon `;` at the end of the statement.

### `E0102` — ExpectedIdentifier

`E0102` (`solix::parser::expected_identifier`) is emitted when the parser expects a symbol identifier—such as a variable, class, method, field, or package segment name—but encounters a keyword, literal, or punctuation token instead. Identifiers cannot collide with reserved keywords. To resolve `E0102`, provide a valid non-keyword identifier name.

### `E0103` — ExpectedExpression

`E0103` (`solix::parser::expected_expression`) is emitted when an expression position—such as the right-hand side of an assignment, a return value, or a binary operator operand—contains a token that cannot start a valid expression. Requiring a well-formed expression prevents downstream AST nodes from containing null placeholders. To resolve `E0103`, supply a valid literal, identifier, call, or sub-expression.

### `E0104` — ExpectedClosingDelimiter

`E0104` (`solix::parser::expected_closing_delimiter`) is emitted when a grouped expression, block, or bracketed construct lacks its matching closing delimiter (`)`, `}`, or `]`). Balanced delimiters are required to bound scopes and operator precedence unambiguously. To resolve `E0104`, insert the matching closing delimiter.

### `E0105` — ExpectedTypeName

`E0105` (`solix::parser::expected_type_name`) is emitted when a variable declaration, parameter, return type, or generic argument position lacks a valid type name. Solix is statically typed at declaration boundaries unless `var` inference is explicitly used. To resolve `E0105`, provide a valid primitive or user-defined type name (such as `int32`, `string`, or `void`).

### `E0106` — InvalidAssignmentTarget

`E0106` (`solix::parser::invalid_assignment_target`) is emitted when the left-hand side of an assignment (`=` or compound assignment) is not a valid l-value, such as a literal, binary expression, or function call result. Only assignable storage locations can receive writes. To resolve `E0106`, assign to a mutable variable, field, or indexed element.

### `E0107` — InvalidIncrementTarget

`E0107` (`solix::parser::invalid_increment_target`) is emitted when `++` or `--` is applied to an expression that is not a mutable l-value. Increment and decrement mutate storage in place and cannot operate on r-values or constants. To resolve `E0107`, apply `++` or `--` only to mutable variables or fields.

### `E0108` — ArrayAllocationRequiresSize

`E0108` (`solix::parser::array_allocation_requires_size`) is emitted when an array allocation `new Type[]` omits the length expression inside the brackets. Solix fixed-capacity array allocations must know their element count at allocation time unless initialized with an array literal. To resolve `E0108`, provide an integer size expression inside the brackets, such as `new int32[10]`.

### `E0109` — ExpectedLambdaArrow

`E0109` (`solix::parser::expected_lambda_arrow`) is emitted when a lambda parameter list is not followed by the `=>` arrow token. The `=>` separator distinguishes lambda expressions from parenthesized expressions or tuple literals. To resolve `E0109`, place `=>` between the lambda parameter list and its body.

### `E0110` — ExpectedTypeInCast

`E0110` (`solix::parser::expected_type_in_cast`) is emitted when a `cast(expr, TargetType)` expression omits or provides an invalid target type after the comma. Explicit casts require a statically resolvable destination type. To resolve `E0110`, supply a valid target type name as the second argument of `cast(...)`.

### `E0111` — PackageStatementNotFirst

`E0111` (`solix::parser::package_statement_not_first`) is emitted when a `package` declaration appears after an `import` or top-level declaration. Placing `package` first establishes the compilation unit's namespace before any symbol resolution occurs. To resolve `E0111`, move the `package` statement to the very top of the file.

### `E0112` — DuplicatePackageStatement

`E0112` (`solix::parser::duplicate_package_statement`) is emitted when a single source file contains more than one `package` statement. Each `.slx` file belongs to exactly one package namespace. To resolve `E0112`, remove the duplicate `package` declaration.

### `E0113` — ImportAfterDeclaration

`E0113` (`solix::parser::import_after_declaration`) is emitted when an `import` statement appears after a `class`, `interface`, `enum`, or function declaration. Requiring all imports at the top of the file keeps file-level dependencies explicit and scannable. To resolve `E0113`, move all `import` statements above top-level declarations.

### `E0114` — ClassInLocalScope

`E0114` (`solix::parser::class_in_local_scope`) is emitted when a `class` declaration is nested inside a function or method body. Solix nominal types are declared at package top level to keep vtable layout and symbol tables flat. To resolve `E0114`, move the `class` declaration to the top level of the file.

### `E0115` — EnumInLocalScope

`E0115` (`solix::parser::enum_in_local_scope`) is emitted when an `enum` declaration appears inside a function or method body. Like classes, enums are package-level nominal types. To resolve `E0115`, move the `enum` declaration to top-level scope.

### `E0116` — InterfaceInLocalScope

`E0116` (`solix::parser::interface_in_local_scope`) is emitted when an `interface` declaration appears inside a function or method body. Interfaces define package-level contracts and cannot be scoped locally. To resolve `E0116`, move the `interface` declaration to top-level scope.

### `E0117` — ModifierOnLocalVariable

`E0117` (`solix::parser::modifier_on_local_variable`) is emitted when a local variable inside a block or function is annotated with an access modifier (`public`, `private`, `protected`, or `internal`). Local variables are strictly lexical and have no cross-scope visibility. To resolve `E0117`, remove the access modifier from the local variable declaration.

### `E0118` — OperatorOutsideClass

`E0118` (`solix::parser::operator_outside_class`) is emitted when an `operator` overload is declared outside a `class` body. Operator overloads in Solix are instance members bound to a receiver class. To resolve `E0118`, move the operator overload inside the target `class` definition.

### `E0119` — ConstructorOutsideClass

`E0119` (`solix::parser::constructor_outside_class`) is emitted when a constructor declaration appears at package scope outside any `class` body. Constructors initialize class instances and have no meaning outside a class. To resolve `E0119`, move the constructor inside its `class` body.

### `E0120` — SolitaryDeclarationInBranchOrLoop

`E0120` (`solix::parser::solitary_declaration_in_branch_or_loop`) is emitted when a variable declaration appears directly as the unbraced body of an `if`, `else`, `while`, `for`, or `do` statement. Without a block `{ ... }`, a solitary declaration would introduce an ambiguous lexical scope that cannot be referenced by subsequent statements. To resolve `E0120`, wrap the variable declaration in curly braces `{ ... }`.

### `E0121` — CaseLabelNotConstant

`E0121` (`solix::parser::case_label_not_constant`) is emitted when a `switch` `case` label uses an invalid non-literal or malformed pattern token during parsing. Switch labels must be literals, enum variants, or valid pattern forms so jump dispatch remains well-structured. To resolve `E0121`, use an integer, character, string, or valid constant pattern in the `case` label.

### `E0122` — StatementBeforeCaseInSwitch

`E0122` (`solix::parser::statement_before_case_in_switch`) is emitted when a statement appears inside a `switch { ... }` block before the first `case` or `default` label. Code directly inside `switch` without a branch label is unreachable. To resolve `E0122`, move the statement inside a `case` or `default` branch.

### `E0123` — MethodInsideMethod

`E0123` (`solix::parser::method_inside_method`) is emitted when a named method or function declaration is nested inside another method or function body. Solix does not support nested named function declarations; closures use lambda syntax instead. To resolve `E0123`, move the declaration to class or package scope, or rewrite it as a lambda expression.

### `E0124` — ReturnOutsideFunction

`E0124` (`solix::parser::return_outside_function`) is emitted when a `return` statement appears at top-level or class-body scope outside any function, method, constructor, or lambda. Returning has no control-flow target outside a callable body. To resolve `E0124`, move the `return` statement inside a function or method.

### `E0125` — InterfaceDestructor

`E0125` (`solix::parser::interface_destructor`) is emitted when an `interface` declares a `~Name()` destructor. Interfaces define abstract behavioral contracts and hold no instance state or cleanup logic. To resolve `E0125`, remove the destructor from the interface.

### `E0126` — InterfaceField

`E0126` (`solix::parser::interface_field`) is emitted when an `interface` declares an instance field. Interfaces cannot store per-instance mutable state because multiple inheritance of state is disallowed. To resolve `E0126`, remove the instance field or move it to an implementing class.

### `E0127` — InterfaceMethodWithBody

`E0127` (`solix::parser::interface_method_with_body`) is emitted when a method declared inside an `interface` provides a `{ ... }` implementation body. Interface methods are pure signatures implemented by concrete classes. To resolve `E0127`, replace the method body with a semicolon `;`.

### `E0128` — StatementDirectlyInClass

`E0128` (`solix::parser::statement_directly_in_class`) is emitted when an executable statement or bare `{ ... }` block appears directly inside a `class` body rather than inside a method, constructor, or destructor. Class bodies may only contain member declarations. To resolve `E0128`, move the statements into a method or constructor.

### `E0129` — MultipleDestructorsInClass

`E0129` (`solix::parser::multiple_destructors_in_class`) is emitted when a `class` declares more than one destructor. Under Solix's deterministic ARC model, each class has a single destructor invoked when its reference count reaches zero. To resolve `E0129`, consolidate cleanup logic into a single `~ClassName()` destructor.

### `E0130` — InvalidDestructorModifier

`E0130` (`solix::parser::invalid_destructor_modifier`) is emitted when a destructor is annotated with `static`, `virtual`, `override`, or `abstract`. Destructors are automatically dispatched by the runtime along the inheritance chain and cannot carry dispatch modifiers. To resolve `E0130`, remove the invalid modifiers from the destructor.

### `E0131` — DestructorNameMismatch

`E0131` (`solix::parser::destructor_name_mismatch`) is emitted when a destructor's `~Name()` identifier does not match the enclosing class name. Matching names prevent copy-paste bugs when renaming classes. To resolve `E0131`, rename the destructor to `~<EnclosingClassName>()`.

### `E0132` — DestructorParameters

`E0132` (`solix::parser::destructor_parameters`) is emitted when a destructor declares one or more parameters. Because destructors are invoked automatically by ARC without caller arguments, their parameter list must be empty. To resolve `E0132`, remove all parameters so the signature is `~ClassName()`.

### `E0133` — ConstructorNameMismatch

`E0133` (`solix::parser::constructor_name_mismatch`) is emitted when a constructor-like declaration's name does not match the enclosing class name. Constructors must share the exact class identifier. To resolve `E0133`, rename the constructor to match the enclosing class, or add a return type if you intended a regular method.

### `E0134` — ConstructorReturnType

`E0134` (`solix::parser::constructor_return_type`) is emitted when a constructor declaration specifies a return type (including `void`). Constructors implicitly construct and initialize the class instance. To resolve `E0134`, remove the return type from the constructor signature.

### `E0135` — InvalidOperatorOverload

`E0135` (`solix::parser::invalid_operator_overload`) is emitted when an `operator` declaration attempts to overload an operator symbol that Solix does not permit to be overloaded. Only standard arithmetic, comparison, and indexing operators are overloadable. To resolve `E0135`, overload a supported operator or use a named method instead.

### `E0136` — VariadicParameterNotLast

`E0136` (`solix::parser::variadic_parameter_not_last`) is emitted when a variadic parameter appears before another parameter in a function or method parameter list. A variadic pack consumes all trailing arguments, so subsequent parameters would be unreachable. To resolve `E0136`, move the variadic parameter to the end of the parameter list.

### `E0137` — ExternWithBody

`E0137` (`solix::parser::extern_with_body`) is emitted when an `extern` function or method declaration includes a `{ ... }` body. `extern` declarations bind to symbols provided by external native libraries rather than Solix bytecode. To resolve `E0137`, remove the body and terminate the declaration with `;`.

### `E0138` — AbstractOrNativeMethodWithBody

`E0138` (`solix::parser::abstract_or_native_method_with_body`) is emitted when an `abstract` or `native` method includes a `{ ... }` implementation body. Abstract methods are implemented by subclasses, and native methods are implemented in host C/Rust FFI libraries. To resolve `E0138`, replace the body with a semicolon `;`.

### `E0139` — ExpectedBlock

`E0139` (`solix::parser::expected_block`) is emitted when a construct that mandates a `{ ... }` block—such as a function body, `try` clause, `catch` clause, or `finally` clause—is missing its opening brace. Requiring braces prevents dangling-statement ambiguities. To resolve `E0139`, enclose the body in `{ ... }`.

### `E0140` — TryMissingCatchOrFinally

`E0140` (`solix::parser::try_missing_catch_or_finally`) is emitted when a `try { ... }` block is not followed by at least one `catch` or `finally` clause. A bare `try` block with no handler or cleanup clause serves no exception-handling purpose. To resolve `E0140`, add a `catch (...) { ... }` or `finally { ... }` block after `try`.

### `E0141` — MalformedCatchParameter

`E0141` (`solix::parser::malformed_catch_parameter`) is emitted when a `catch (...)` clause fails to specify both an exception type and a binding identifier (for example `catch (Exception err)`). Typed exception binding is required for unwinding table matching. To resolve `E0141`, write the catch clause as `catch (ExceptionType identifier)`.

### `E0142` — MalformedSwitch

`E0142` (`solix::parser::malformed_switch`) is emitted when a `switch` statement omits parentheses around its discriminant expression. Parenthesized conditions keep `switch` syntax uniform with `if` and `while`. To resolve `E0142`, write `switch (discriminant) { ... }`.

### `E0143` — MalformedForLoop

`E0143` (`solix::parser::malformed_for_loop`) is emitted when a `for` loop header does not contain the required parenthesized structure with three semicolon-separated clauses (`init; condition; step`). Well-formed loop headers are necessary for unambiguous loop-variable scoping. To resolve `E0143`, format the loop as `for (init; condition; step) { ... }`.

### `E0144` — MalformedWhileCondition

`E0144` (`solix::parser::malformed_while_condition`) is emitted when a `while` loop condition is not enclosed in parentheses. Parenthesizing conditions avoids ambiguity before the loop body. To resolve `E0144`, write `while (condition) { ... }`.

### `E0145` — MalformedDoWhile

`E0145` (`solix::parser::malformed_do_while`) is emitted when a `do { ... } while (condition);` loop is missing the trailing `while (condition)` clause or its terminating semicolon. To resolve `E0145`, ensure `while (condition);` immediately follows the `do` body.

### `E0146` — MalformedAlias

`E0146` (`solix::parser::malformed_alias`) is emitted when a type `alias` statement does not match `alias NewName = TargetType;`. Explicit `=` assignment syntax distinguishes aliases from variable declarations. To resolve `E0146`, rewrite the declaration as `alias NewName = TargetType;`.

### `E0147` — UnexpectedToken

`E0147` (`solix::parser::unexpected_token`) is emitted as the fallback syntax diagnostic when a token appears in a grammar position where no specific expectation rule applies. It highlights the exact unexpected token span. To resolve `E0147`, remove or replace the unexpected token with valid Solix syntax.

### `E0148` — ExpressionNestingDepthExceeded

`E0148` (`solix::parser::expression_nesting_depth_exceeded`) is emitted when recursive expression parsing exceeds the compiler's maximum nesting depth of `32` levels (`MAXIMUM_EXPRESSION_DEPTH = 32`). Capping expression depth protects the parser from stack overflow on pathological or machine-generated inputs. To resolve `E0148`, split deeply nested expressions into intermediate local variables.

### `E0149` — RequiredParameterAfterDefaultParameter

`E0149` (`solix::parser::required_parameter_after_default`) is emitted when a parameter without a default value follows a parameter that specifies `= defaultValue`. Positional call resolution requires all optional parameters to trail required parameters. To resolve `E0149`, move parameters with default values to the end of the parameter list.

### `E0150` — IntegerLiteralOverflow

`E0150` (`solix::parser::integer_literal_overflow`) is emitted during deferred literal validation when an integer literal exceeds 64-bit unsigned capacity (`18446744073709551615`). Solix integer primitives are bounded at 64 bits. To resolve `E0150`, reduce the literal value to fit within 64 bits.

### `E0151` — InvalidEscapeSequence

`E0151` (`solix::parser::invalid_escape_sequence`) is emitted when a string or character literal contains an unrecognized `\` escape sequence. Supported escapes are `\n`, `\t`, `\r`, `\\`, `\'`, `\"`, `\0`, `\xHH`, and `\u{H...}`. To resolve `E0151`, fix the escape sequence or escape the literal backslash as `\\`.

### `E0152` — EmptyCharacterLiteral

`E0152` (`solix::parser::empty_character_literal`) is emitted when a character literal `''` contains zero characters. A `char` value must represent exactly one scalar character. To resolve `E0152`, place a character inside the single quotes or use `'\0'` for a null character.

### `E0153` — MultiCharacterLiteral

`E0153` (`solix::parser::multi_character_literal`) is emitted when a single-quoted character literal contains more than one character (such as `'ab'`). Solix restricts `char` literals to a single character. To resolve `E0153`, use double quotes `"..."` for multi-character strings.

### `E0154` — ExternWithInitializer

`E0154` (`solix::parser::extern_with_initializer`) is emitted when an `extern` variable declaration includes an `= value` initializer. External symbols are initialized by the external host or library that defines them. To resolve `E0154`, remove the initializer from the `extern` declaration.

### `E0155` — ExternInsideFunction

`E0155` (`solix::parser::extern_inside_function`) is emitted when an `extern` declaration is placed inside a local function or block scope. External FFI bindings must have package or module linkage. To resolve `E0155`, move the `extern` declaration to package scope.

### `E0156` — InvalidExternModifier

`E0156` (`solix::parser::invalid_extern_modifier`) is emitted when `extern` is combined with an incompatible modifier such as `inline` or `abstract`. `extern` denotes an externally linked symbol that cannot be inlined or overridden as abstract bytecode. To resolve `E0156`, remove either `extern` or the conflicting `{modifier}`.

### `E0157` — DotNotAllowedInTypePath

`E0157` (`solix::parser::dot_not_allowed_in_type_path`) is emitted when `.` is used instead of `::` in a qualified type or namespace path (such as `solix.collections.List`). Solix reserves `.` strictly for instance member access and uses `::` for namespace, static, and enum resolution. To resolve `E0157`, replace `.` with `::` in the type path.

### `E0158` — UnknownControlFlowKeyword

`E0158` (`solix::parser::unknown_control_flow_keyword`) is emitted when the parser detects a probable misspelled control-flow keyword (such as `whilje` instead of `while`) in statement position. Using edit-distance matching, the diagnostic records both the unknown `identifier` and the closest `suggestion`. To resolve `E0158`, replace the misspelled keyword with the suggested keyword.

### `E0159` — SourceLimitExceeded

`E0159` (`solix::parser::source_limit_exceeded`) is emitted if the parser encounters a source index exceeding the `65,536`-file `u16` span limit. Consolidating source files or splitting into library packages keeps source indices within range. To resolve `E0159`, reduce the number of source files in a single compilation unit.

### `E0160` — ExpectedOpenParen

`E0160` (`solix::parser::expected_open_paren`) is emitted when an opening parenthesis `(` is missing at the start of a parameter list, argument list, or grouped condition. To resolve `E0160`, add `(` at the highlighted position.

### `E0161` — ExpectedCloseBrace

`E0161` (`solix::parser::expected_close_brace`) is emitted when a closing brace `}` is missing at the end of a class, interface, enum, switch, or statement block. To resolve `E0161`, add `}` to close the open block.

### `E0162` — ExpectedOpenBrace

`E0162` (`solix::parser::expected_open_brace`) is emitted when an opening brace `{` is expected to begin a class, method, or block body. To resolve `E0162`, add `{` at the start of the body.

### `E0163` — ExpectedCloseBracket

`E0163` (`solix::parser::expected_close_bracket`) is emitted when a closing square bracket `]` is missing after an array index or dimension expression. To resolve `E0163`, add `]` to close the bracketed expression.

### `E0164` — ExpectedOpenBracket

`E0164` (`solix::parser::expected_open_bracket`) is emitted when an opening square bracket `[` is expected for an array type or index expression. To resolve `E0164`, add `[` before the dimension or index.

### `E0165` — ExpectedCloseAngle

`E0165` (`solix::parser::expected_close_angle`) is emitted when a closing angle bracket `>` is missing at the end of a generic type parameter or argument list. To resolve `E0165`, add `>` to close the type argument list.

### `E0166` — ExpectedColonInTernary

`E0166` (`solix::parser::expected_colon_in_ternary`) is emitted when a `?` ternary conditional expression lacks the `:` separating the true and false branches. To resolve `E0166`, add `:` between the two branch expressions.

### `E0167` — ExpectedColonInCase

`E0167` (`solix::parser::expected_colon_in_case`) is emitted when a `case` or `default` label inside a `switch` statement is not followed by `:`. To resolve `E0167`, add `:` immediately after the case value or `default`.

### `E0168` — ExpectedColonAfterSuper

`E0168` (`solix::parser::expected_colon_after_super`) is emitted when constructor delegation syntax omits `:` before `super(...)`. Solix uses C#-style `: super(...)` chaining after the constructor parameter list. To resolve `E0168`, add `:` before `super(...)`.

### `E0169` — ExpectedCommaInCast

`E0169` (`solix::parser::expected_comma_in_cast`) is emitted when a `cast(expression, TargetType)` expression omits the comma between the source expression and the target type. To resolve `E0169`, insert `,` between the expression and target type.

### `E0170` — ExpectedConstructorCallOrSize

`E0170` (`solix::parser::expected_constructor_call_or_size`) is emitted when `new Type` is not followed by either `(...)` constructor arguments or `[...]` array size brackets. To resolve `E0170`, supply `(...)` for object instantiation or `[size]` for array allocation.

### `E0171` — UnexpectedQuestionOperator

`E0171` (`solix::parser::unexpected_question_operator`) is emitted when a stray `?` token appears in an invalid expression position outside a well-formed ternary conditional. To resolve `E0171`, remove the stray `?` or complete the ternary expression.

### `E0172` — DuplicateModifierOnDeclaration

`E0172` (`solix::parser::duplicate_modifier_on_declaration`) is emitted when the same modifier (such as `public public`) is repeated on a single declaration. Redundant modifiers are rejected at parse time to keep declaration headers clean. To resolve `E0172`, remove the duplicate modifier.

### `E0173` — ConflictingVisibilityModifiers

`E0173` (`solix::parser::conflicting_visibility_modifiers`) is emitted when a declaration specifies more than one visibility modifier (such as `public private`). Each declaration has exactly one visibility level. To resolve `E0173`, keep only one of `public`, `private`, `protected`, or `internal`.

### `E0174` — StaticOnFreeFunction

`E0174` (`solix::parser::static_on_free_function`) is emitted when a package-level free function is marked `static`. Top-level functions already have package-level linkage without an enclosing class instance. To resolve `E0174`, remove `static` from the free function.

### `E0175` — StandaloneFieldWithAccessModifier

`E0175` (`solix::parser::standalone_field_with_access_modifier`) is emitted when a standalone variable statement outside a class is prefixed with an access modifier (`public`, `private`, `protected`, or `internal`). Access modifiers apply only to class members and top-level type/function declarations. To resolve `E0175`, remove the access modifier or move the field inside a `class`.

### `E0176` — MalformedFunctionPointerType

`E0176` (`solix::parser::malformed_function_pointer_type`) is emitted when a function pointer type fails to match `ReturnType(*)(ParamType1, ParamType2)`. Exact parenthesization around `(*)` is required to disambiguate function pointers from calls. To resolve `E0176`, format the type as `ReturnType(*)(ParamTypes...)`.

### `E0177` — ExpectedCatchOrFinallyBlock

`E0177` (`solix::parser::expected_catch_or_finally_block`) is emitted when a `try` block is followed by a token other than `catch` or `finally`. To resolve `E0177`, add a `catch` or `finally` block immediately after the `try` block.

### `E0178` — ExpectedIdentifierInParameter

`E0178` (`solix::parser::expected_identifier_in_parameter`) is emitted when a parameter declaration specifies a type but omits the parameter name. Named parameters are required in function, method, and constructor definitions. To resolve `E0178`, provide an identifier after the parameter type.

### `E0179` — ExpectedParameterList

`E0179` (`solix::parser::expected_parameter_list`) is emitted when a function or method declaration omits its `(...)` parameter list parentheses. Even zero-argument functions require `()`. To resolve `E0179`, add `(...)` after the function name.

### `E0180` — ExpectedInterfaceList

`E0180` (`solix::parser::expected_interface_list`) is emitted when a class `implements` clause is not followed by at least one interface identifier. To resolve `E0180`, provide one or more comma-separated interface names after `implements`.

### `E0181` — ExpectedSuperclassList

`E0181` (`solix::parser::expected_superclass_list`) is emitted when a class `extends` clause is not followed by a superclass identifier. To resolve `E0181`, specify the superclass name after `extends`.

### `E0182` — ExpectedEnumBrace

`E0182` (`solix::parser::expected_enum_brace`) is emitted when an `enum Name` declaration is not followed by `{` to open its variant list. To resolve `E0182`, enclose the enum variants in `{ ... }`.

### `E0183` — ExpectedSwitchBrace

`E0183` (`solix::parser::expected_switch_brace`) is emitted when a `switch (expr)` header is not followed by `{` to open its case list. To resolve `E0183`, enclose the switch cases in `{ ... }`.

### `E0184` — DuplicateDefaultInSwitch

`E0184` (`solix::parser::duplicate_default_in_switch`) is emitted when a `switch` statement contains more than one `default:` branch. Multiple fallback branches are ambiguous. To resolve `E0184`, remove the redundant `default:` branch.

### `E0185` — ModifierOnModuleStatement

`E0185` (`solix::parser::modifier_on_module_statement`) is emitted when `package` or `import` statements are preceded by visibility or storage modifiers. Module directives do not carry member modifiers. To resolve `E0185`, remove all modifiers before `package` or `import`.

### `E0186` — ExpectedExpressionInIndex

`E0186` (`solix::parser::expected_expression_in_index`) is emitted when an indexing operation `target[]` has empty brackets with no index expression. To resolve `E0186`, provide an index expression inside `[...]`.

### `E0187` — EmptyTupleExpression

`E0187` (`solix::parser::empty_tuple_expression`) is emitted when `()` appears in an expression position where an empty tuple is disallowed. Solix uses `void` rather than unit `()` tuples, so tuples must contain at least one element. To resolve `E0187`, add at least one element such as `(item,)` or `(first, second)`.

### `E0188` — MalformedTypeBound

`E0188` (`solix::parser::malformed_type_bound`) is emitted when a generic type parameter constraint fails to parse valid bound syntax. Generic bounds must name valid interface or class constraints. To resolve `E0188`, fix the generic constraint syntax.

### `E0189` — ExpectedConditionInIf

`E0189` (`solix::parser::expected_condition_in_if`) is emitted when an `if ()` statement has an empty or missing condition expression. To resolve `E0189`, provide a boolean condition inside `if (condition)`.

### `E0190` — ExpectedConditionInWhile

`E0190` (`solix::parser::expected_condition_in_while`) is emitted when a `while ()` loop has an empty or missing condition expression. To resolve `E0190`, provide a boolean condition inside `while (condition)`.

### `E0191` — EmptyEnumDeclaration

`E0191` (`solix::parser::empty_enum_declaration`) is emitted when an `enum` body `{}` declares zero variants. An enum with no variants has no representable values. To resolve `E0191`, declare at least one variant inside the enum body.

### `E0192` — UnexpectedSemicolon

`E0192` (`solix::parser::unexpected_semicolon`) is emitted when a standalone `;` appears in a top-level or declaration context where an empty statement is not valid. To resolve `E0192`, remove the extraneous `;`.

### `E0193` — MissingOperatorInExpression

`E0193` (`solix::parser::missing_operator_in_expression`) is emitted when two adjacent expressions appear without an intervening binary operator. Adjacent operands cannot be juxtaposed in Solix expressions. To resolve `E0193`, insert the intended operator between the expressions.

### `E0194` — MalformedConstructorChaining

`E0194` (`solix::parser::malformed_constructor_chaining`) is emitted when `: ` after a constructor parameter list is not followed by `super(...)` or `this(...)`. Constructor chaining is restricted to superclass or sibling-constructor delegation. To resolve `E0194`, use `: super(...)` or `: this(...)`.

### `E0195` — InvalidTopLevelToken

`E0195` (`solix::parser::invalid_top_level_token`) is emitted when a token that cannot begin a `package`, `import`, `alias`, `class`, `interface`, `enum`, or function declaration appears at file top level. Bare executable statements are forbidden at top level. To resolve `E0195`, move executable code inside a function or `main` method.

### `E0196` — InvalidClassModifier

`E0196` (`solix::parser::invalid_class_modifier`) is emitted when a `class` declaration carries a modifier outside the allowed set (`public`, `private`, `protected`, `internal`, `abstract`, `final`). To resolve `E0196`, remove the unsupported `{modifier}` from the class declaration.

### `E0197` — InvalidInterfaceModifier

`E0197` (`solix::parser::invalid_interface_modifier`) is emitted when an `interface` declaration carries a modifier outside `public`, `private`, `protected`, and `internal`. Modifiers such as `final` or `static` are meaningless on interfaces. To resolve `E0197`, remove the invalid `{modifier}`.

### `E0198` — InvalidEnumModifier

`E0198` (`solix::parser::invalid_enum_modifier`) is emitted when an `enum` declaration carries a modifier outside `public`, `private`, `protected`, and `internal`. To resolve `E0198`, remove the invalid `{modifier}` from the enum declaration.

### `E0199` — InvalidFreeFunctionModifier

`E0199` (`solix::parser::invalid_free_function_modifier`) is emitted when a package-level free function carries a modifier outside `public`, `private`, `internal`, `native`, `inline`, and `extern`. Dispatch modifiers such as `virtual`, `override`, `abstract`, and `protected` apply only to class methods. To resolve `E0199`, remove the invalid `{modifier}`.

### `E0200` — InvalidOperatorModifier

`E0200` (`solix::parser::invalid_operator_modifier`) is emitted when an `operator` overload carries a modifier outside `public` and `inline`. To resolve `E0200`, remove the invalid `{modifier}` from the operator overload.

---

## References

### Uses / Redirects To
- [Diagnostics Index](README.md) — Lists all compiler diagnostic categories and code ranges.
- [Diagnostic Format](diagnostic_format.md) — Specifies `CompilationDiagnostic::Parse`, `SourceSpan` mapping, and `Display` hygiene rules.
- [Lexer Errors](lexer_errors.md) — Documents upstream lexical tokenization errors (`E0000`, `E0011`–`E0018`).
- [Binder Errors](binder_errors.md) — Documents downstream semantic analysis errors (`E0201`–`E0300`, `E0315`–`E0328`).

### Used By / Referenced From
- [Diagnostics Index](README.md) — Indexes `E0101`–`E0200` under the parser subsystem.
- [LSP Diagnostics](../../toolchain/services/lsp/diagnostics.md) — Maps `E0101`–`E0200` codes to IDE diagnostic entries and documentation links.
