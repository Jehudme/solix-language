# Parser Diagnostics (`E0101`–`E0200`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/diagnostics/parsing.rs`](../../../../crates/solix-compilation/src/diagnostics/parsing.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Parser diagnostics (`E0101`–`E0200`) are emitted by `ParsingError` in `crates/solix-compilation/src/diagnostics/parsing.rs` during `ParserPhase`, when the recursive-descent and precedence-climbing expression parser transforms token streams into `ProgramAst` trees. In addition to grammar violations—such as missing delimiters, misplaced `package` or `import` statements, illegal local type declarations, and invalid modifier combinations—the parser performs deferred literal validation (`E0150`–`E0153`) and enforces structural bounds such as the expression nesting depth ceiling (`E0148`) and the `u16` source buffer limit (`E0159`).

Emitting fine-grained `ParsingError` variants rather than a single generic syntax error lets the compiler pinpoint exact recovery sites, suggest misspelled control-flow keywords via Levenshtein distance (`E0158`), and guide developers toward Solix-specific rules such as `::` scope resolution in type paths (`E0157`). Every variant implements `miette::Diagnostic` with a `solix::parser::*` code, a labeled `SourceSpan`, and a remediation hint. For the unified wrapper contract, see [Diagnostic Format](diagnostic_format.md); for upstream lexical errors, see [Lexer Errors](lexer_errors.md).

> [!NOTE]
> Errors `E0160`–`E0200` provide granular per-delimiter, per-clause, and per-declaration-kind diagnostics so IDE integrations such as [LSP Diagnostics](../../toolchain/services/lsp/diagnostics.md) can highlight exact missing tokens instead of failing with a generic `E0147` (`UnexpectedToken`).

## Parser Error Architecture

`ParsingError` enforces `#![forbid(unsafe_code)]` and exposes `error_code(&self) -> &'static str`, `source_span(&self) -> SourceSpan`, and `from_span(span, construct)`. Most variants carry only `span: SourceSpan`, while contextual diagnostics such as `InvalidExternModifier`, `DuplicateModifierOnDeclaration`, `ConflictingVisibilityModifiers`, `StandaloneFieldWithAccessModifier`, `InvalidTopLevelToken`, `InvalidClassModifier`, `InvalidInterfaceModifier`, `InvalidEnumModifier`, `InvalidFreeFunctionModifier`, `InvalidOperatorModifier`, and `UnknownControlFlowKeyword` embed owned `String` fields for the offending token, modifier, or typo suggestion.

## Thematic Lookup Tables

All 100 parser diagnostics (`E0101`–`E0200`) are organized into six thematic groups below.

### 1. Delimiters, Punctuation & Token Recovery

| Code | `ParsingError` Variant | Parse Context | Trigger Summary |
| :--- | :--- | :--- | :--- |
| **`E0101`** | `ExpectedSemicolon` | Statements / Declarations | Missing terminating `;` after a statement or declaration. |
| **`E0102`** | `ExpectedIdentifier` | Declarations / Paths | Keyword, literal, or punctuation found where an identifier is required. |
| **`E0103`** | `ExpectedExpression` | Expressions | Token cannot begin a valid expression in an expression position. |
| **`E0104`** | `ExpectedClosingDelimiter` | Grouped / Bracketed Forms | Generic missing matching closing delimiter (`)`, `}`, or `]`). |
| **`E0105`** | `ExpectedTypeName` | Type Annotations | Missing or invalid primitive/nominal type name where a type is required. |
| **`E0139`** | `ExpectedBlock` | Statements / Bodies | Expected a brace-enclosed `{ ... }` block. |
| **`E0147`** | `UnexpectedToken` | General Recovery | Catch-all unexpected token when no narrower diagnostic applies. |
| **`E0159`** | `SourceLimitExceeded` | `ParserPhase::run` | Compilation unit exceeds the 65,536 (`u16::MAX + 1`) source buffer ceiling. |
| **`E0160`** | `ExpectedOpenParen` | Calls / Conditions / Params | Missing opening `(` delimiter. |
| **`E0161`** | `ExpectedCloseBrace` | Blocks / Type Bodies | Missing closing `}` delimiter. |
| **`E0162`** | `ExpectedOpenBrace` | Blocks / Type Bodies | Missing opening `{` delimiter. |
| **`E0163`** | `ExpectedCloseBracket` | Indexing / Array Types | Missing closing `]` delimiter. |
| **`E0164`** | `ExpectedOpenBracket` | Indexing / Array Types | Missing opening `[` delimiter. |
| **`E0165`** | `ExpectedCloseAngle` | Generic Parameter / Arg Lists | Missing closing `>` delimiter in generic `<...>` syntax. |
| **`E0166`** | `ExpectedColonInTernary` | Ternary (`? :`) | Missing `:` separator between true and false ternary branches. |
| **`E0167`** | `ExpectedColonInCase` | `switch` Labels | Missing `:` after `case <pattern>` or `default`. |
| **`E0168`** | `ExpectedColonAfterSuper` | Constructor Chaining | Missing `:` introducing a constructor chaining clause before `super(...)`. |
| **`E0169`** | `ExpectedCommaInCast` | `cast(expr, Type)` | Missing `,` between source expression and destination type in `cast(...)`. |
| **`E0182`** | `ExpectedEnumBrace` | `enum` Declaration | Missing `{` opening an `enum` variant list. |
| **`E0183`** | `ExpectedSwitchBrace` | `switch` Statement | Missing `{` opening a `switch` body. |
| **`E0192`** | `UnexpectedSemicolon` | Top Level / Class Body | Stray standalone `;` outside a valid statement context. |
| **`E0195`** | `InvalidTopLevelToken` | Top-Level Loop | Stray token (`}`, `)`, `]`, `catch`, `finally`, `case`, `default`, etc.) at file top level. |

### 2. Module Structure & Scope Placement

| Code | `ParsingError` Variant | Parse Context | Trigger Summary |
| :--- | :--- | :--- | :--- |
| **`E0111`** | `PackageStatementNotFirst` | File Header | `package` declaration appears after an `import`, `alias`, or declaration. |
| **`E0112`** | `DuplicatePackageStatement` | File Header | More than one `package` statement declared in the same `.slx` file. |
| **`E0113`** | `ImportAfterDeclaration` | File Header | `import` or `extern import` appears after a top-level declaration. |
| **`E0114`** | `ClassInLocalScope` | Block Statement | `class` declared inside a function or method body instead of package scope. |
| **`E0115`** | `EnumInLocalScope` | Block Statement | `enum` declared inside a function or method body instead of package scope. |
| **`E0116`** | `InterfaceInLocalScope` | Block Statement | `interface` declared inside a function or method body instead of package scope. |
| **`E0118`** | `OperatorOutsideClass` | Top Level | `operator` overload declared outside any `class` body. |
| **`E0119`** | `ConstructorOutsideClass` | Top Level | Constructor syntax appears at top level outside any `class` body. |
| **`E0123`** | `MethodInsideMethod` | Block Statement | Nested method/function declaration inside another method body. |
| **`E0124`** | `ReturnOutsideFunction` | Top Level / Class Body | `return` statement appears outside any callable body. |
| **`E0128`** | `StatementDirectlyInClass` | Class Body | Bare executable statement or `{ ... }` block written directly in a class body. |
| **`E0146`** | `MalformedAlias` | File Header | `alias Name = TargetType;` is missing its identifier, `=`, or target type. |
| **`E0155`** | `ExternInsideFunction` | Block Statement | `extern` modifier used inside a local function or statement block. |

### 3. Expressions, Operators & Literals

| Code | `ParsingError` Variant | Parse Context | Trigger Summary |
| :--- | :--- | :--- | :--- |
| **`E0106`** | `InvalidAssignmentTarget` | Assignment (`=`, `+=`, ...) | Left-hand side of an assignment is not an assignable l-value. |
| **`E0107`** | `InvalidIncrementTarget` | Prefix / Postfix `++`, `--` | Operand of `++` or `--` is not a mutable variable, field, or indexed element. |
| **`E0108`** | `ArrayAllocationRequiresSize` | `new Type[size]` | Array allocation `new Type[]` omits the element count expression inside `[]`. |
| **`E0109`** | `ExpectedLambdaArrow` | Lambda Expression | Lambda parameter list is not followed by the `=>` arrow token. |
| **`E0110`** | `ExpectedTypeInCast` | `cast(expr, Type)` | Missing or invalid destination type name as the second argument to `cast(...)`. |
| **`E0148`** | `ExpressionNestingDepthExceeded` | `parse_expression` | Expression recursion exceeds the parser's maximum nesting depth ceiling. |
| **`E0150`** | `IntegerLiteralOverflow` | Primary Literal | Integer literal magnitude overflows 64-bit integer capacity. |
| **`E0151`** | `InvalidEscapeSequence` | String / Char Literal | Unrecognized escape sequence inside a string or character literal. |
| **`E0152`** | `EmptyCharacterLiteral` | Char Literal | Character literal `''` contains zero characters. |
| **`E0153`** | `MultiCharacterLiteral` | Char Literal | Character literal contains more than one Unicode scalar character. |
| **`E0157`** | `DotNotAllowedInTypePath` | Type Path | Qualified type path uses `.` instead of `::` (e.g., `std.List` instead of `std::List`). |
| **`E0170`** | `ExpectedConstructorCallOrSize` | `new` Expression | Type after `new` is followed by neither constructor arguments `(...)` nor array size `[n]`. |
| **`E0171`** | `UnexpectedQuestionOperator` | Expression | Stray `?` token that does not form a valid ternary conditional expression. |
| **`E0176`** | `MalformedFunctionPointerType` | Type Annotation | Function pointer type `fn(...) -> R` has invalid parameter list or return syntax. |
| **`E0186`** | `ExpectedExpressionInIndex` | Indexing (`arr[i]`) | Empty brackets `arr[]` with no index expression. |
| **`E0187`** | `EmptyTupleExpression` | Primary / Tuple | Empty `()` used as a tuple expression; tuples require at least one element. |
| **`E0188`** | `MalformedTypeBound` | Generic Declaration | Invalid generic constraint syntax after `:` in `<T: Bound>`. |
| **`E0193`** | `MissingOperatorInExpression` | Expression | Two consecutive primary expressions appear with no binary operator between them. |

### 4. Control Flow, Loops, Switch & Exception Clauses

| Code | `ParsingError` Variant | Parse Context | Trigger Summary |
| :--- | :--- | :--- | :--- |
| **`E0120`** | `SolitaryDeclarationInBranchOrLoop` | `if` / `else` / Loops | Unbraced single-statement branch or loop body contains a variable declaration. |
| **`E0121`** | `CaseLabelNotConstant` | `switch` Case | `case` label expression is not a syntactically constant literal/pattern. |
| **`E0122`** | `StatementBeforeCaseInSwitch` | `switch` Body | Executable statement appears inside `switch { ... }` before any `case` or `default`. |
| **`E0140`** | `TryMissingCatchOrFinally` | `try` Statement | `try { ... }` has neither a `catch` clause nor a `finally` clause. |
| **`E0141`** | `MalformedCatchParameter` | `catch (...)` | Invalid exception type or variable identifier inside `catch (...)`. |
| **`E0142`** | `MalformedSwitch` | `switch (...)` | Missing or malformed discriminant expression in `switch (...)`. |
| **`E0143`** | `MalformedForLoop` | `for (...; ...; ...)` | Missing semicolons, clauses, or delimiters in a `for` loop header. |
| **`E0144`** | `MalformedWhileCondition` | `while (...)` | Malformed condition clause in a `while` loop header. |
| **`E0145`** | `MalformedDoWhile` | `do { ... } while (...);` | Missing `while`, malformed condition, or missing trailing `;` in `do..while`. |
| **`E0158`** | `UnknownControlFlowKeyword` | Statement Dispatch | Unrecognized keyword/identifier in statement position (includes Levenshtein typo hint). |
| **`E0177`** | `ExpectedCatchOrFinallyBlock` | `try` Statement | Missing `{ ... }` block after `catch (...)` or `finally`. |
| **`E0184`** | `DuplicateDefaultInSwitch` | `switch` Body | More than one `default:` clause inside the same `switch` statement. |
| **`E0189`** | `ExpectedConditionInIf` | `if (...)` | Empty or missing condition expression inside `if (...)`. |
| **`E0190`** | `ExpectedConditionInWhile` | `while (...)` | Empty or missing condition expression inside `while (...)`. |

### 5. Classes, Interfaces, Enums, Constructors, Destructors & Parameters

| Code | `ParsingError` Variant | Parse Context | Trigger Summary |
| :--- | :--- | :--- | :--- |
| **`E0125`** | `InterfaceDestructor` | Interface Body | Destructor `~Name()` declared inside an `interface`. |
| **`E0126`** | `InterfaceField` | Interface Body | Instance field declared inside an `interface`. |
| **`E0127`** | `InterfaceMethodWithBody` | Interface Body | Interface method declares a `{ ... }` body instead of terminating with `;`. |
| **`E0129`** | `MultipleDestructorsInClass` | Class Body | Class declares more than one destructor `~ClassName()`. |
| **`E0130`** | `InvalidDestructorModifier` | Destructor | Destructor carries `static`, `virtual`, `override`, or `abstract`. |
| **`E0131`** | `DestructorNameMismatch` | Destructor | Destructor `~Name()` does not match the enclosing class name. |
| **`E0132`** | `DestructorParameters` | Destructor | Destructor parameter list is non-empty. |
| **`E0133`** | `ConstructorNameMismatch` | Constructor | Constructor identifier does not match the enclosing class name. |
| **`E0134`** | `ConstructorReturnType` | Constructor | Explicit return type specified on a constructor declaration. |
| **`E0135`** | `InvalidOperatorOverload` | Class Body | Operator token following `operator` is not an overloadable Solix operator. |
| **`E0136`** | `VariadicParameterNotLast` | Parameter List | Variadic `...` parameter appears before another parameter. |
| **`E0138`** | `AbstractOrNativeMethodWithBody` | Method Declaration | `abstract` or `native` method specifies a `{ ... }` body instead of `;`. |
| **`E0149`** | `RequiredParameterAfterDefaultParameter` | Parameter List | Required parameter declared after a parameter with a `= default` value. |
| **`E0178`** | `ExpectedIdentifierInParameter` | Parameter List | Missing parameter identifier after its type annotation. |
| **`E0179`** | `ExpectedParameterList` | Function / Method | Missing `(...)` parameter list after callable name. |
| **`E0180`** | `ExpectedInterfaceList` | Class / Interface Header | Missing interface name list after `implements`. |
| **`E0181`** | `ExpectedSuperclassList` | Class Header | Missing superclass name after `extends`. |
| **`E0191`** | `EmptyEnumDeclaration` | `enum` Body | `enum` body `{}` declares zero variants. |
| **`E0194`** | `MalformedConstructorChaining` | Constructor Header | Chaining clause after `:` is neither `super(...)` nor `this(...)`. |

### 6. Modifiers & `extern` Declarations

| Code | `ParsingError` Variant | Parse Context | Trigger Summary |
| :--- | :--- | :--- | :--- |
| **`E0117`** | `ModifierOnLocalVariable` | Local Variable | Access modifier (`public`, `private`, `protected`, `internal`) applied to a local variable. |
| **`E0137`** | `ExternWithBody` | `extern` Callable | `extern` function or method supplies a `{ ... }` implementation body. |
| **`E0154`** | `ExternWithInitializer` | `extern` Field | `extern` variable declaration includes an `= expr` initializer. |
| **`E0156`** | `InvalidExternModifier` | `extern` Declaration | `extern` combined with an incompatible modifier (e.g., `abstract`, `virtual`, `override`, `inline`). |
| **`E0172`** | `DuplicateModifierOnDeclaration` | Modifier Prefix | Same modifier repeated twice on one declaration (e.g., `public public`). |
| **`E0173`** | `ConflictingVisibilityModifiers` | Modifier Prefix | Two distinct access modifiers combined (e.g., `public private`). |
| **`E0174`** | `StaticOnFreeFunction` | Free Function | `static` modifier placed on a package-level free function. |
| **`E0175`** | `StandaloneFieldWithAccessModifier` | Statement / Top Level | Access modifier placed on a standalone statement. |
| **`E0185`** | `ModifierOnModuleStatement` | `package` / `import` / `alias` | Modifier placed on `package`, `import`, or `alias` (only lone `extern import` is valid). |
| **`E0196`** | `InvalidClassModifier` | `class` Declaration | Modifier outside `{public, private, protected, internal, abstract, final}` on a class. |
| **`E0197`** | `InvalidInterfaceModifier` | `interface` Declaration | Modifier outside `{public, private, protected, internal}` on an interface. |
| **`E0198`** | `InvalidEnumModifier` | `enum` Declaration | Modifier outside `{public, private, protected, internal}` on an enum. |
| **`E0199`** | `InvalidFreeFunctionModifier` | Free Function | Modifier outside `{public, private, internal, native, inline, extern}` on a free function. |
| **`E0200`** | `InvalidOperatorModifier` | `operator` Overload | Modifier outside `{public, inline}` on an operator overload. |

## Notable Parser Diagnostics & Recovery Examples

The subsections below illustrate non-obvious grammar rules, disambiguation cases, and parser recovery behavior.

### `E0108` & `E0170` — `new` Expression Disambiguation

After `new Type`, the parser must immediately see either constructor arguments `(...)` or an array length `[size]`. Omitting both triggers `E0170`; writing empty brackets `new Type[]` triggers `E0108`.

```solix
var items = new int32[];       // E0108: ArrayAllocationRequiresSize (use new int32[10] or [1, 2])
var user = new User;           // E0170: ExpectedConstructorCallOrSize (use new User())
```

### `E0109` & `E0187` — Parenthesized Expressions, Tuples & Lambdas

Because `(...)` introduces grouping, tuple literals, and lambda parameter lists, empty `()` without a trailing `=>` is rejected as an empty tuple (`E0187`), and a typed parameter list without `=>` triggers `E0109`.

```solix
var empty = ();                          // E0187: EmptyTupleExpression
var bad = (int32 value) { return value; }; // E0109: ExpectedLambdaArrow -> use (int32 value) => { return value; }
```

### `E0120` — Solitary Variable Declaration in Branch or Loop

Solix forbids declaring a variable directly as the unbraced single-statement body of `if`, `else`, `while`, or `for`, because the declared binding would be immediately unreachable outside that branch.

```solix
if (flag)
    int32 temp = 42;       // E0120: wrap in braces: if (flag) { int32 temp = 42; }
```

### `E0157` — `::` Required in Qualified Type Paths

In Solix, `.` is reserved for instance member access and `package`/`import` path syntax; qualified type names in annotations, `extends`, `implements`, and `new` expressions must use `::`.

```solix
std.List<int32> xs = new std.List<int32>();   // E0157: DotNotAllowedInTypePath
std::List<int32> ys = new std::List<int32>(); // OK
```

### `E0158` — Control-Flow Typo Recovery (`UnknownControlFlowKeyword`)

When a statement begins with an unrecognized identifier that is not a valid expression statement, `ParserState` computes ASCII Levenshtein distances against control-flow keywords (`if`, `else`, `while`, `for`, `switch`, `return`, `break`, `continue`, `try`, `throw`) and embeds a "did you mean" suggestion in `E0158` before synchronizing to the next statement boundary.

```solix
retrun 0;   // E0158: Unknown statement or identifier 'retrun' (help: did you mean 'return'?)
```

### `E0165` — Nested Generic Closing Angle Brackets (`>>` Splitting)

`TokenCursor` splits `TokenKind::OperatorShiftRight` (`>>`) into two `>` tokens when parsing nested generic arguments such as `List<List<int32>>`. If a generic argument list is left unclosed before a delimiter such as `(` or `;`, the parser emits `E0165` (`ExpectedCloseAngle`).

```solix
List<Map<string, int32> items;  // E0165: missing second '>' before 'items'
List<Map<string, int32>> ok;    // OK (TokenCursor splits '>>' into '>' + '>')
```

### `E0193` — Consecutive Expressions Without an Operator

Inside expression parsing, encountering two adjacent primary expressions with no intervening binary operator emits `E0193` instead of cascading into unrelated statement errors.

```solix
int32 total = base bonus;   // E0193: MissingOperatorInExpression (missing '+' or '*')
```

---

## References

### Uses / Redirects To
- [Diagnostics Index](README.md) — Lists all compiler diagnostic categories and code ranges.
- [Diagnostic Format](diagnostic_format.md) — Specifies `CompilationDiagnostic::Parse`, `SourceSpan` mapping, and `Display` hygiene rules.
- [Lexer Errors](lexer_errors.md) — Documents upstream lexical tokenization errors (`E0000`, `E0011`–`E0018`).
- [Binder Errors](binder_errors.md) — Documents downstream semantic analysis errors (`E0201`–`E0299`, `E0315`–`E0328`).
- [Syntax Parsing & Recovery Phase](../pipeline/parser.md) — Documents `TokenCursor`, `>>` splitting, and resilient LSP synchronization rules.

### Used By / Referenced From
- [Diagnostics Index](README.md) — Indexes `E0101`–`E0200` under the parser subsystem.
- [Syntax Parsing & Recovery Phase](../pipeline/parser.md) — Links to this catalog for all `E0101`–`E0200` parser errors.
- [LSP Diagnostics](../../toolchain/services/lsp/diagnostics.md) — Maps `E0101`–`E0200` codes to IDE diagnostic entries and documentation links.
