# Language Architecture

| Field | Value |
| :--- | :--- |
| **Tier** | Architecture |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/tokens.rs`](../../crates/solix-common/src/tokens.rs), [`crates/solix-common/src/types.rs`](../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/lexing/`](../../crates/solix-compilation/src/phases/lexing/), [`crates/solix-compilation/src/phases/parser/`](../../crates/solix-compilation/src/phases/parser/), [`crates/solix-compilation/src/phases/binder/`](../../crates/solix-compilation/src/phases/binder/) |
| **Last Verified** | `2026-12-03` |

## Summary

The Solix Language Architecture defines the complete surface syntax, lexical token vocabulary, static nominal and structural type system, orthogonal modifier composition model, compilation-unit layout constraints, statement semantics, and expression evaluation rules of the Solix programming language. Implemented across [`solix-common`](../../crates/solix-common/src/lib.rs) and the front-end phases of [`solix-compilation`](../../crates/solix-compilation/src/pipeline.rs), the language enforces explicit package boundaries, an unambiguous syntactic separation between static namespace resolution (`::`) and instance member access (`.`), deterministic resource lifetimes, and strict static type checking prior to register bytecode emission.

At its core, Solix combines single-inheritance classes and multi-interface polymorphism with unboxed machine-width scalars, first-class heterogeneous tuples, homogeneous multidimensional arrays, C-style typed function pointers, and lexical closures. Rather than permitting bare top-level scripts or implicit dynamic dispatch everywhere, every `.slx` compilation unit declares an optional `package` header, ordered `import` and `extern import` bindings, optional compile-time `alias` declarations, and top-level type or package-function definitions. Class methods opt explicitly into polymorphic dispatch through `virtual` and `override`, reference cycles in object graphs are broken deterministically using `weak` fields, and each class may declare at most one parameter-free, modifier-free `~ClassName()` destructor triggered immediately when its strong reference count drops to zero.

Memory safety, determinism, and diagnostic clarity anchor the boundaries between language semantics, compiler lowering, and virtual machine execution. The entire front-end—tokenization, recursive-descent parsing, multi-pass semantic binding, and bytecode emission—executes inside `#![forbid(unsafe_code)]`, transforming UTF-8 source text into span-indexed `Token` streams, resilient `ProgramAst` trees, and verified `BindingArtifacts` containing symbol tables, vtable/itable `ClassLayout` descriptors, and monomorphized generic instantiations. Side-effect-free expression statements, uninitialized local variable reads, missing return paths, non-exhaustive enum switches, narrowing override visibility, and virtual calls inside destructors fail statically with structured `E0000`–`E0328` diagnostics before any bytecode container is emitted.

Language semantics delegate cleanly across Solix's two downstream domain boundaries: the [Compilation Architecture](compilation.md) and the [Runtime VM Architecture](runtime.md). Compile-time passes normalize default and variadic arguments, monomorphize generic blueprints, insert lexical `IncRef` and `DecRef` ARC barriers, synthesize closure environments, and emit zero-cost `ExceptionHandlerEntry` unwind tables; the runtime VM then verifies container invariants and executes 64-bit tagged `Value` registers over a segregated `VirtualHeap` with deterministic ARC deallocation, bounded synchronous cycle collection, Cranelift JIT native codegen, and typed C/Rust FFI bridges.

> [!IMPORTANT]
> Solix enforces a strict operator split across every grammar production: type paths and static or enum lookups **MUST** use `::` (`solix::io::Console::println`), whereas instance fields, instance properties, and instance methods **MUST** use `.` (`account.greet()`). Using `.` inside a type annotation triggers `E0157` (`DotNotAllowedInTypePath`), while mixing `.` and `::` on static or instance members triggers `E0226`, `E0227`, `E0262`, or `E0263`.

---

## End-to-End Language Pipeline & Surface Overview

A Solix program traverses an ordered sequence of representation transforms from raw UTF-8 source text down to 8-byte register instructions and runtime object descriptors. Each stage narrows the set of legal inputs: lexical scanning guarantees valid terminal token boundaries, recursive-descent parsing enforces syntactic structure, operator precedence, and modifier placement, multi-pass binding proves symbol visibility, type soundness, and class memory layouts, and emission lowers high-level constructs into constant pools, register instructions, and metadata tables.

```mermaid
flowchart LR
    Src["UTF-8 Source Buffer (.slx)"] --> Lex["LexingPhase (tokens.rs / lexer.rs)"]
    Lex --> Parse["ParserPhase (ProgramAst / Statements / Expressions)"]
    Parse --> P1["Binder Pass 1: Symbol Discovery & Imports"]
    P1 --> P2["Binder Pass 2: Hierarchy, VTable & ClassLayout"]
    P2 --> Norm["Call Normalizer (Defaults & Variadics)"]
    Norm --> P3["Binder Pass 3: Type Checking & Monomorphizer"]
    P3 --> Emit["Emitter & Optimizer (ARC, Closures, Unwind Tables)"]
    Emit --> VM["Runtime VM (Value, VirtualHeap, JIT, NativeRegistry)"]
```

Every AST node produced by [`crates/solix-compilation/src/phases/parser/`](../../crates/solix-compilation/src/phases/parser/) carries a zero-copy `Span` recording its `source_id`, byte start offset, and byte end offset, allowing the parser and binder to slice identifier lexemes directly from `source_text` without allocating per-token heap strings. Because the parser also supports resilient error recovery via `parse_context_resilient` and the binder records `node_types`, `resolved_symbols`, and `local_symbols`, the same front-end pipeline powers batch compilation (`solix build`), static checking (`solix check`), and interactive language-server intelligence (`solix lsp`) in the [Toolchain Architecture](toolchain.md) without grammar drift.

For readers seeking focused formal contracts on individual syntactic rules, bit widths, or operator precedence tables, the [Language Specifications Index](../spec/language/README.md) partitions the language surface into six normative specification trees covering lexical tokens, static typing, built-in primitives, declaration modifiers, statement forms, and expressions. Companion hands-on walkthroughs beginning with the [Hello World Tutorial](../guide/03_hello_world.md) demonstrate these rules on runnable project templates.

---

## Lexical Grammar & Token Architecture

Lexical analysis in [`tokenize_source`](../../crates/solix-compilation/src/phases/lexing/lexer.rs) scans UTF-8 source text byte by byte while tracking exact byte spans in each [`Token`](../../crates/solix-common/src/tokens.rs). When a file begins with a UTF-8 Byte Order Mark (`0xEF 0xBB 0xBF`), the lexer skips the three-byte BOM prefix before emitting tokens, and if a compilation context registers more than `65,536` (`u16::MAX + 1`) sources, `lex_context` aborts immediately with `E0018` (`SourceLimitExceeded`). ASCII spaces, horizontal tabs (`\t`), carriage returns (`\r`), and line feeds (`\n`) act as token separators, and both single-line (`// ...`) and block (`/* ... */`) comments are skipped cleanly without appearing in the parser's token stream; an unclosed block comment reaching EOF emits `E0013` (`UnterminatedBlockComment`).

Identifiers follow ASCII lexical rules: an initial ASCII alphabetic byte or underscore (`_`) followed by zero or more ASCII alphanumeric or underscore bytes. Once scanned, the identifier slice is looked up in the immutable `LazyLock<HashMap<&'static str, TokenKind>>` keyword table (`KEYWORDS` in [`tokens.rs`](../../crates/solix-common/src/tokens.rs)), which registers exactly `58` reserved words: `14` primitive type keywords (`void`, `bool`, `int8`, `int16`, `int32`, `int64`, `uint8`, `uint16`, `uint32`, `uint64`, `float32`, `float64`, `char`, `tuple`) and `44` language keywords spanning control flow, declarations, modifiers, and intrinsic expressions.

```ebnf
input_unit       ::= [ utf8_bom ] { whitespace | line_comment | block_comment | token } ;
identifier       ::= ( ASCII_ALPHA | "_" ) { ASCII_ALPHANUMERIC | "_" } ;
hex_literal      ::= "0" ( "x" | "X" ) hex_digits [ "L" | "l" ] ;
binary_literal   ::= "0" ( "b" | "B" ) bin_digits [ "L" | "l" ] ;
decimal_literal  ::= dec_digits [ "." dec_digits ] [ ( "e" | "E" ) [ "+" | "-" ] dec_digits ] [ "f" | "F" | "L" | "l" ] ;
string_literal   ::= '"' { escape_seq | non_newline_char } '"' ;
char_literal     ::= "'" ( escape_seq | non_newline_char ) "'" ;
```

Numeric tokenization in `handle_number` resolves bases, digit underscores, suffixes, and method-call dots in a single deterministic pass. Hexadecimal (`0x` / `0X`) and binary (`0b` / `0B`) integer literals require at least one valid radix digit and reject leading, trailing, or consecutive underscores (`E0014`, `E0015`), optionally accepting an `L` or `l` integer suffix. Multi-digit decimal integers beginning with `0` are rejected (`E0016` `LeadingZeroIntegerLiteral`), and invalid underscore placement or missing exponent digits trigger `E0017` (`MalformedNumericLiteral`). When the scanner encounters a `.` immediately after decimal digits, it checks subsequent bytes so fractional/exponent forms (`1.0`, `1.f`, `1.e5`) scan as a single `TokenKind::Number`, whereas `value.to_string()` or `42.abs()` leaves `.` separate for postfix member resolution.

String literals (`"..."`) and character literals (`'...'`) are strictly single-line: hitting `\n`, `\r`, or EOF before the closing quote emits `E0011` (`UnterminatedStringLiteral`) or `E0012` (`UnterminatedCharacterLiteral`). Escape sequence decoding and range validation are deferred intentionally to the parser (`parse_numeric_literal`, `parse_string_literal`, `parse_char_literal`) so tokenization performs zero heap allocations; the parser validates escapes `\n`, `\t`, `\r`, `\\`, `\'`, `\"`, `\0`, `\xHH`, and `\u{H..HHHHHH}` (`E0151`), rejects empty or multi-character `char` literals (`E0152`, `E0153`), and catches 64-bit integer literal overflow (`E0150`). Punctuation scanning encompasses arithmetic, bitwise, shift, relational, logical, compound-assignment, `=>`, `::`, `...`, and grouping tokens, collapsing adjacent `[]` into `PunctuationArrayBrackets` for array declarations while reporting unrecognized bytes as `TokenKind::Unknown` (`E0000`) as detailed in [Lexer Errors](../spec/compilation/diagnostics/lexer_errors.md).

> [!NOTE]
> The tokens `true`, `false`, `null`, `this`, `cast`, and `as` (inside `import ... as ...;`) are **not** reserved in `KEYWORDS`; `lexer.rs` emits them as `TokenKind::Identifier` and the parser interprets them contextually. Similarly, nested generic closing angles (`List<List<int32>>`) lex as `OperatorShiftRight` (`>>`), which [`TokenCursor`](../../crates/solix-compilation/src/phases/parser/parser.rs) splits seamlessly via `pending_greater_thans` so users never need artificial whitespace between closing `>` tokens. Consult [Lexical Grammar](../spec/language/lexical.md) and the [Lexer Pipeline Stage](../spec/compilation/pipeline/lexer.md) for the full lexical specification.

---

## Static Type System & Built-In Primitives

Solix enforces static typing across every binding, signature, and expression node, uniting nominal object-oriented types with structural callable types and machine-width scalar primitives. Syntactically, the parser builds a [`TypeAnnotation`](../../crates/solix-compilation/src/phases/parser/statements/types.rs) tree representing primitives, `::`-delimited named paths (`solix::collections::List`), generic instantiations (`Base<ArgOne, ArgTwo>`), multidimensional arrays (`ElemType[][]`), tuples (`tuple<First, Second>` or `(First, Second)`), and function pointers (`RetType(*)(ParamOne, ParamTwo)`). During binding, [`resolve_type_annotation`](../../crates/solix-compilation/src/phases/binder/type_resolver.rs) lowers AST annotations into canonical [`Type`](../../crates/solix-common/src/types.rs) values against the active [`SymbolTable`](../../crates/solix-compilation/src/phases/binder/symbols.rs), unwrapping type aliases recursively via `Type::unwrap_alias()` and using `Type::Error` as a poison sentinel to prevent cascading error noise after an initial diagnostic.

```ebnf
type_annotation ::= base_type [ "(*)" "(" [ type_list ] ")" ] { "[]" } ;
base_type       ::= primitive_keyword
                  | "tuple" [ "<" type_list ">" ]
                  | "(" type_list ")"
                  | qualified_path [ "<" type_list ">" ] ;
qualified_path  ::= identifier { "::" identifier } ;
type_list       ::= type_annotation { "," type_annotation } ;
```

All `16` built-in primitive types partition cleanly into stack/register value scalars, unit typing, and heap-allocated reference aggregates across [`crates/solix-common/src/types.rs`](../../crates/solix-common/src/types.rs) and the [Primitives Index](../spec/language/primitives/README.md). Twelve scalar types store unboxed values directly inside 64-bit VM registers and cannot hold `null`: four signed two's complement integers ([`int8`](../spec/language/primitives/int8.md) at 1 byte, [`int16`](../spec/language/primitives/int16.md) at 2 bytes, [`int32`](../spec/language/primitives/int32.md) at 4 bytes, [`int64`](../spec/language/primitives/int64.md) at 8 bytes), four unsigned integers ([`uint8`](../spec/language/primitives/uint8.md) at 1 byte, [`uint16`](../spec/language/primitives/uint16.md) at 2 bytes, [`uint32`](../spec/language/primitives/uint32.md) at 4 bytes, [`uint64`](../spec/language/primitives/uint64.md) at 8 bytes), two IEEE-754 floating-point scalars ([`float32`](../spec/language/primitives/float32.md) at 4 bytes and [`float64`](../spec/language/primitives/float64.md) at 8 bytes), [`bool`](../spec/language/primitives/bool.md) (1 byte truth value strictly required by branching predicates), and [`char`](../spec/language/primitives/char.md) (1 byte ASCII character scalar). For developer convenience, `type_resolver.rs` also resolves C-family scalar aliases (`byte`, `short`, `int`, `long`, `ubyte`, `ushort`, `uint`, `ulong`, `float`, `double`) directly onto their canonical `PrimitiveKind` representations.

Four non-scalar built-ins complete the primitive set. [`void`](../spec/language/primitives/void.md) has `0`-byte width and is valid exclusively as a callable return type; using `void` for any field, parameter, or variable triggers `E0254` (`VoidTypeNotAllowedHere`). [`string`](../spec/language/primitives/string.md) behaves as an immutable UTF-8 reference type backed by `Type::Class { symbol_name: "std.string" }` and `BlockTag::String`, supporting `.length`, `char` indexing (`text[index]`), and `+` concatenation while returning `false` from `Type::is_gc_managed_reference_type()` because string byte buffers use a dedicated non-ARC allocator rather than tracing reference-field offsets. [`array`](../spec/language/primitives/array.md) (`Type::Array { element_type, depth }`) represents homogeneous, fixed-length heap arrays (`Type[]`, `Type[][]`) whose nested annotations flatten into explicit `depth` counts in `type_resolver.rs` and exhibit element covariance across matching depths. Finally, [`tuple`](../spec/language/primitives/tuple.md) provides first-class heterogeneous aggregates (`Type::Tuple(Vec<Type>)` and `PrimitiveKind::TuplePrimitive` as an 8-byte ARC handle), permitting covariant element assignability across matching arities, compile-time bounds verification on literal tuple subscripts (`E0252`), and bidirectional assignability between typed `tuple<FirstType, SecondType>` and untyped `tuple`.

Nominal user-defined types consist of classes, interfaces, and enums, whereas structural typing governs callable function pointers and tuples. Classes (`Type::Class`) support single superclass inheritance via `extends` and multiple contract implementations via `implements`; interfaces (`Type::Interface`) define abstract method contracts and support multi-interface `extends`; enums (`Type::Enum`) define discrete 64-bit integer-backed variants (`E0245`, `E0246`) that implicitly assign into signed or unsigned integer positions. Generic instantiations (`List<int32>`) enforce invariant type arguments (`source_args == target_args` in `Type::is_assignable_to`), whereas [`Type::FunctionPointer`](../spec/language/expressions/function_pointer.md) (`RetType(*)(ParamTypes)`) applies structural variance with covariant return types and contravariant parameter types. Placeholder generic parameters (`Type::GenericParameter` / `Type::Unresolved`) remain scoped strictly to their enclosing generic class, interface, or method (`E0255` via `first_unresolved_name` when referencing unknown types).

> [!IMPORTANT]
> Implicit numeric widening in `Type::is_widening_convertible_to` follows strictly lossless paths: signed `int8 -> int16 -> int32 -> int64`, unsigned `uint8 -> uint16 -> uint32 -> uint64`, unsigned-to-wider-signed (`uint8 -> int16|int32|int64`, `uint16 -> int32|int64`, `uint32 -> int64`), integer-to-float (`int8|uint8|int16|uint16 -> float32|float64`, `int32|uint32 -> float64`), and `float32 -> float64`. Notice that `int64` and `uint64` never implicitly widen to `float64` because 64-bit integers exceed 53-bit IEEE-754 significand precision; all narrowing conversions require `cast(expr, TargetType)`, while `pass3_type_checking.rs` narrows numeric literals contextually only when constant values fit cleanly within the target scalar bounds.

Detailed type-resolution algorithms, subtyping predicates, and tagged runtime encodings are documented in [Static Type System](../spec/language/types.md), the [Binder Type Resolver](../spec/compilation/pipeline/binder/type_resolver.md), the [Runtime Value Model](../spec/runtime/execution/value_model.md), and the [Variables & Types Tutorial](../guide/04_variables_and_types.md).

---

## Orthogonal Modifier Composition

Declaration and member semantics compose across `14` orthogonal qualifiers defined in [`Modifier`](../../crates/solix-compilation/src/phases/parser/statements/declarations.rs) and parsed sequentially by `parse_modifiers()`. Rather than enforcing a rigid keyword order, the grammar groups modifiers along four independent axes—access visibility, storage and ownership, polymorphic dispatch, and optimization or external linkage—while `validate_modifiers()` in [`parser.rs`](../../crates/solix-compilation/src/phases/parser/parser.rs) and Pass 2 in [`pass2_type_hierarchy.rs`](../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs) reject duplicates (`E0172`), conflicting combinations (`E0173`, `E0274`), and invalid declaration contexts (`E0196`–`E0200`, `E0275`–`E0285`).

```mermaid
flowchart TD
    Mods["14 Orthogonal Modifiers"] --> Vis["Visibility Axis: public, protected, private, internal"]
    Mods --> Stor["Storage & ARC Axis: static, const, weak"]
    Mods --> Disp["Dispatch & Hierarchy Axis: virtual, override, abstract, final"]
    Mods --> Link["Inlining & FFI Axis: inline, extern, native"]
    Vis --> Rules["Max 1 per declaration (E0173); forbidden on locals (E0117) & destructors (E0130)"]
    Disp --> VTab["Populates VTable/ITable slots (E0264-E0268, E0282-E0283)"]
    Stor --> Layout["ClassLayout offsets, @init statics & weak_field_offsets (E0229)"]
    Link --> Bridge["AstInliner / ExternalSymbolMangler / NativeRegistry (E0137, E0154-E0156)"]
```

Along the visibility axis, [`public`](../spec/language/modifiers/public.md), [`internal`](../spec/language/modifiers/internal.md), [`protected`](../spec/language/modifiers/protected.md), and [`private`](../spec/language/modifiers/private.md) are mutually exclusive (`ConflictingVisibilityModifiers` `E0173`). Top-level classes, interfaces, enums, and package functions accept only `public` or `internal` (`E0196`–`E0199`), whereas class fields, methods, and constructors accept all four (`protected` grants access to subclasses via `is_subclass_or_same` raising `E0209` otherwise, and `private` confines access strictly to `current_class` raising `E0208`). When compiling a library target (`TargetKind::Library`), [`validate_library_public_api_visibility`](../../crates/solix-compilation/src/phases/binder/binder.rs) traverses every `public` type, method, `public`/`const` field, and alias to guarantee that public API signatures never expose nominal types owned by `visibility: private` dependencies (`E0328` `PrivateDependencyTypeLeak`). Local variables disallow visibility and non-`const` qualifiers (`E0117`).

Along the storage and ownership axis, [`static`](../spec/language/modifiers/static.md) binds fields and methods to the enclosing type rather than individual object instances, placing static fields into global VM storage slots while rejecting `static` on top-level free functions (`E0174`), constructors or destructors (`E0280`), and `virtual`/`override`/`abstract` methods (`E0274`). [`const`](../spec/language/modifiers/const.md) declares immutable class fields and local bindings whose initializers must pass `is_constant_expression` (`E0287`), blocking subsequent reassignments (`E0210`, `E0253`). [`weak`](../spec/language/modifiers/weak.md) applies solely to class fields of ARC-managed reference type (`E0229` on primitive scalars), recording their byte offsets in [`ClassLayout::weak_field_offsets`](../../crates/solix-compilation/src/phases/binder/layout.rs) rather than `reference_field_offsets` so back-references in parent/child or observer graphs avoid incrementing strong reference counts and auto-nullify when the target deallocates.

Along the polymorphic dispatch axis, [`virtual`](../spec/language/modifiers/virtual.md), [`override`](../spec/language/modifiers/override.md), [`abstract`](../spec/language/modifiers/abstract.md), and [`final`](../spec/language/modifiers/final.md) govern vtable layout construction in topological class hierarchy order (superclasses before subclasses). Instance methods dispatch statically by default unless marked `virtual`, `abstract`, or implementing an interface method; overriding a superclass method requires explicit `override` (`E0207`) targeting a `virtual` or `abstract` base method (`E0282`, `E0283`) with identical parameter/return types, non-narrowing visibility (`E0268`), and a non-`final` base method (`E0267`). An `abstract` method omits any body (`E0138`), conflicts with `static`, `private`, `inline`, `native`, `extern`, and `virtual`, and requires an `abstract` enclosing class (`E0264`); instantiating an abstract class or interface fails with `E0217`, and concrete subclasses lacking required abstract or interface implementations fail with `E0265` or `E0206`. Marking a class `final` prevents subclassing (`E0235`).

Along the optimization, linkage, and FFI axis, [`inline`](../spec/language/modifiers/inline.md) hints AST/bytecode inlining on free functions, methods, constructors, and operators (`E0279` on non-callables) while conflicting with `native` and `abstract`. [`extern`](../spec/language/modifiers/extern.md) binds declarations backed by external precompiled `.slxb`/`.slxast` dependencies (`extern import`, `extern class`, `extern interface`, and `extern` fields/methods/constructors), rejecting field initializers (`E0154`), rejecting method bodies on non-generic, non-inline methods (`E0137`), rejecting local-scope usage (`E0155`), and conflicting with `native` and `abstract` (`E0156`). Finally, [`native`](../spec/language/modifiers/native.md) binds bodyless (`;`) C/Rust FFI functions (`E0138`, `E0278`), forbids generic `<TypeParam>` parameters and `abstract`/`virtual`/`override`/`inline`/`extern` combinations, and dispatches through `NativeRegistry`.

```solix
package app.modifiers_demo;

import solix.io.Console;

public interface IIdentifiable {
    string label();
}

public abstract class Entity implements IIdentifiable {
    public weak Entity parent_ref;
    protected string entity_name;

    public Entity(string name_input) {
        this.entity_name = name_input;
    }

    public virtual string describe() {
        return "Entity(" + this.entity_name + ")";
    }

    public abstract int32 priority();
}

public final class TaskNode extends Entity {
    public const int32 DEFAULT_PRIORITY = 10;

    public TaskNode(string task_name) : super(task_name) {
    }

    ~TaskNode() {
        Console::println("Releasing TaskNode: " + this.entity_name);
    }

    public override string label() {
        return this.entity_name;
    }

    public override final int32 priority() {
        return TaskNode::DEFAULT_PRIORITY;
    }
}
```

> [!WARNING]
> Destructors (`~ClassName()`) permit **zero modifiers** of any kind (`validate_modifiers(&[], "destructor")`), emitting `E0130` (`InvalidDestructorModifier`) or `E0281` (`VisibilityOnDestructor`) if any access or dispatch qualifier precedes `~`. Operator overloads permit only `public` and `inline` (`E0200`). Consult the [Modifiers Index](../spec/language/modifiers/README.md), [Binder Layout Spec](../spec/compilation/pipeline/binder/layout.md), and [Visibility Audit](../spec/compilation/pipeline/binder/visibility_audit.md) for the complete compatibility tables.

---

## Compilation Unit Layout & Scoping Rules

Every `.slx` source file parses into a [`ProgramAst`](../../crates/solix-compilation/src/phases/parser/statements/mod.rs) whose top-level grammar imposes a strict preamble followed exclusively by declarations. Solix prohibits bare executable statements, naked blocks, or unenclosed variable bindings at file top level (`E0195` `InvalidTopLevelToken`, `E0175` `StandaloneFieldWithAccessModifier`). Execution enters an application exclusively through a validated `main` function (or a custom `--entry` / `profiles.<profile>.entrypoint` symbol) defined either as a package-level function or a `static` method inside a class such as `public class Main`, returning `void` or `int32` and accepting either `()` or a single `string[]` / `char[][]` parameter (`E0243`, `E0244`).

```ebnf
compilation_unit ::= [ package_decl ] { import_decl | extern_import_decl } { alias_decl | top_declaration } ;
package_decl     ::= "package" ident { ( "." | "::" ) ident } ";" ;
import_decl      ::= [ "extern" ] "import" ident { ( "." | "::" ) ident } [ ( "." | "::" ) "*" ] [ "as" ident ] ";" ;
alias_decl       ::= "alias" qualified_path [ "<" ident { "," ident } ">" ] "=" type_annotation ";" ;
top_declaration  ::= modifiers ( class_decl | interface_decl | enum_decl | field_decl | function_decl ) ;
```

When declared, the single [`package`](../spec/language/statements/declarations/package.md) header must appear first in the file (`E0111` if preceded by imports or declarations, `E0112` if duplicated). Pass 1 (`pass1_symbol_discovery.rs`) verifies that every local file's declared package matches `manifest.yaml`'s configured root package or forms a subpackage beneath it (`<root>::<submodule>`), rejecting foreign packages via `E0326` (`PackageOwnershipMismatch`) and preventing unqualified top-level declarations from colliding with package namespace segments via `E0321` (`SymbolCollidesWithPackageName`). All [`import`](../spec/language/statements/declarations/import.md) and [`extern import`](../spec/language/statements/declarations/extern_import.md) statements must precede type and function declarations (`E0113`), supporting `.` or `::` path separators, wildcard `.*` / `::*` exports, and `as LocalAlias` renaming while rejecting non-`extern` modifiers on module directives (`E0185`). External imports require precompiled `.slxast` export metadata on dependencies (`E0325` `DependencyMissingExportedAst`), and [`alias`](../spec/language/statements/declarations/alias.md) statements declare concrete or generic type aliases verified against circularity (`E0230`) and missing target types (`E0231`).

Name resolution across files and blocks follows the six-tier precedence of [`SymbolTable::resolve_symbol`](../../crates/solix-compilation/src/phases/binder/symbols.rs): first, active lexical scopes (`scope_stack`, innermost to outermost); second, explicit single-symbol or `as`-aliased imports in the originating `source_id`; third, declarations in `active_package` or `file_packages[source_id]`; fourth, wildcard `.*` / `::*` imports (raising `E0224` `AmbiguousImport` when multiple wildcards match the same identifier); fifth, direct globally qualified lookups (`pkg::Class`), authorized via package locality, imports, or CLI `-l` linkage; and sixth, unique unqualified symbol resolution across visible packages. Inside classes, member declarations (`field`, `method`, `constructor`, `destructor`, `operator`, nested `class`/`interface`/`enum`) may appear in any order, whereas bare statements in a class body trigger `E0128`, local class/interface/enum/method declarations inside functions trigger `E0114`/`E0115`/`E0116`/`E0123`, and interface fields, bodies, or destructors trigger `E0126`/`E0127`/`E0125`. Static field initializers across classes are topologically checked in `validate_static_field_dependencies` against circular initialization cycles (`E0319`).

> [!WARNING]
> To prevent cascading parse failures on syntax mistakes, [`ParserState`](../../crates/solix-compilation/src/phases/parser/parser.rs) implements panic-mode synchronization (`synchronize`, `synchronize_after`, `synchronize_in_block`) and Levenshtein fuzzy keyword detection (`levenshtein_distance` within edit distance `2` against `while`, `if`, `for`, and `switch`, emitting `E0158` `UnknownControlFlowKeyword`). Consult [Parser Pipeline Stage](../spec/compilation/pipeline/parser.md) and [Parser Errors](../spec/compilation/diagnostics/parser_errors.md) (`E0101`–`E0200`) for recovery guarantees.

---

## Statement Families & Structured Control Flow

Executable and declarative code in Solix separates into three AST statement families modeled by [`Statement`](../../crates/solix-compilation/src/phases/parser/statements/mod.rs), [`Declaration`](../../crates/solix-compilation/src/phases/parser/statements/declarations.rs), and [`control_flow.rs`](../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs), and organized under the [Statements Index](../spec/language/statements/README.md). Every statement node tracks source spans used both for semantic diagnostics and bytecode PC-to-line debug tables.

The declaration family encompasses `14` constructs cataloged in the [Declarations Index](../spec/language/statements/declarations/README.md): the module directives (`package`, `import`, `extern import`, `alias`), the three nominal type definitions ([`class`](../spec/language/statements/declarations/class.md), [`interface`](../spec/language/statements/declarations/interface.md), [`enum`](../spec/language/statements/declarations/enum.md)), the five class/module members ([`field`](../spec/language/statements/declarations/field.md), [`method`](../spec/language/statements/declarations/method.md), [`constructor`](../spec/language/statements/declarations/constructor.md), [`destructor`](../spec/language/statements/declarations/destructor.md), [`operator`](../spec/language/statements/declarations/operator.md)), parameterized [`generic`](../spec/language/statements/declarations/generic.md) parameters (`<ParamType : BoundOne + BoundTwo>` plus variadic packs `...`), and block-scoped local [`variable`](../spec/language/statements/declarations/variable.md) declarations (`[const] Type name_one [= init_one], name_two [= init_two];`). Constructors omit return types (`E0134`), match their enclosing class identifier (`E0133`), support `: super(args)` chaining (`E0168`, `E0194`, `E0242`, `E0218`), and compile under `@ctor`. Destructors (`~ClassName() { ... }`) allow at most one instance per class (`E0129`), forbid parameters (`E0132`), modifiers (`E0130`), direct calls (`E0284`), returning values (`E0211`), and calling `virtual` or `override` methods on `this` (`E0320`), compiling under `@dtor`. Operator overloads permit `+`, `-`, `*`, `/`, `%`, `==`, `!=`, `<`, `<=`, `>`, `>=`, `&`, `~`, `!`, `++`, `--`, and `[` syntactically, with Pass 2 validating binary 1-parameter signatures (`E0220`) compiled under `@op_<token>`.

The expression-statement family wraps an expression terminated by `;` ([Expression Statement](../spec/language/statements/expression_statement.md)). Rather than ignoring unused expressions silently, `is_valid_statement_expression` in `pass3_type_checking.rs` accepts standalone expression statements strictly when they carry side effects or allocate: `MethodCall`, `Assignment`, `NewInstance`, `ArrayCreation`, `Block`, prefix/postfix `++` and `--`, or `Ternary` expressions whose both arms have side effects. Pure standalone expressions—such as referencing a function without invoking it—fail statically with `E0324` (`InvalidExpressionStatement`) alongside a corrective call-site suggestion.

The control-flow family spans `16` structured constructs documented in the [Control Flow Index](../spec/language/statements/control_flow/README.md). Compound [`block`](../spec/language/statements/control_flow/block.md) statements push a lexical scope frame, track definite assignment (`tracked_locals` vs `initialized_locals` catching uninitialized reads via `E0272`), and emit `DecRef` cleanup across every exit path. Conditional [`if`](../spec/language/statements/control_flow/if.md) and [`else`](../spec/language/statements/control_flow/else.md) statements require strict `bool` predicates (`E0203`), forbid unbraced single-statement variable declarations (`E0120`), and intersect initialized-local sets across converging branches. Loops—[`for`](../spec/language/statements/control_flow/for.md), [`while`](../spec/language/statements/control_flow/while.md), and [`do..while`](../spec/language/statements/control_flow/do_while.md)—similarly enforce `bool` predicates and gate [`break`](../spec/language/statements/control_flow/break.md) (`loop_depth > 0 || switch_depth > 0`) and [`continue`](../spec/language/statements/control_flow/continue.md) (`loop_depth > 0`) against `E0219`. Multi-way [`switch`](../spec/language/statements/control_flow/switch.md) statements support compile-time constant literals, enum variants, `null`, tuple patterns verified for arity (`E0296`) and element compatibility (`E0293`), `case instanceof <Type>` type tests (`E0295`), and class equality dispatch requiring `operator ==` or `operator !=` (`E0292`), while rejecting duplicate cases (`E0294`), duplicate `default:` branches (`E0184`), and inexhaustive `enum` switches missing `default:` (`E0322`).

```solix
package app.control_errors;

import solix.core.Exception;
import solix.core.IllegalArgumentException;
import solix.io.Console;

public enum Mode { Fast, Safe }

public class Main {
    public static int32 run_checked(Mode run_mode, int32 divisor) {
        try {
            if (divisor == 0) {
                throw new IllegalArgumentException("divisor cannot be zero");
            }
            switch (run_mode) {
                case Mode::Fast:
                    return 100 / divisor;
                case Mode::Safe:
                    return 50 / divisor;
                default:
                    return 0;
            }
        } catch (IllegalArgumentException arg_err) {
            Console::println("Recovered: " + arg_err.message);
            return -1;
        } finally {
            Console::println("Deterministic cleanup completed.");
        }
    }

    public static int32 main() {
        int32 outcome = Main::run_checked(Mode::Safe, 0);
        assert(outcome == -1, "expected fallback status");
        return 0;
    }
}
```

Function exits and runtime invariants complete the control-flow family. Non-`void`, non-`abstract`, non-`native`, non-`extern` bodies undergo recursive `block_definitely_returns` verification across `if`/`else`, `switch`, and `try`/`catch`/`finally` paths (`E0212` `MissingReturn`), while [`return`](../spec/language/statements/control_flow/return.md) checks return value compatibility (`E0213`). [`assert`](../spec/language/statements/control_flow/assertion.md) evaluates a `bool` predicate and optional `string` failure message (`E0317`), trapping with `RuntimeErrorCode::AssertionFailed` (`R0018`), and [`exit`](../spec/language/statements/control_flow/exit.md) terminates the VM cleanly with an integer exit status (`R0021` on non-zero exit). Exception handling through [`try`](../spec/language/statements/control_flow/try.md), [`catch`](../spec/language/statements/control_flow/catch.md), [`finally`](../spec/language/statements/control_flow/finally.md), and [`throw`](../spec/language/statements/control_flow/throw.md) requires thrown and caught types to be non-`null` (`E0298`) subclasses of `solix.core.Exception` (`E0315`, `E0316`), rejects shadowed `catch` clauses ordered after a broader superclass handler, and compiles into zero-overhead `try` spans paired with table-driven runtime unwinding.

> [!IMPORTANT]
> Every lexical block exit—whether via normal fallthrough, `return`, `break`, `continue`, or an unwinding exception—deterministically decrements strong ARC reference counts for registers leaving scope and executes enclosing `finally` blocks exactly once before continuing control transfer. Consult [Control Flow Emitter](../spec/compilation/pipeline/emitter/control_flow.md), [ARC Insertion Spec](../spec/compilation/pipeline/emitter/arc_insertion.md), and [Exception Unwinding](../spec/runtime/memory/unwinding.md) for the exact instruction emission and unwind-table invariants.

---

## Expression Precedence, Evaluation Order & Value Forms

Expressions parse via a `13`-level recursive-descent precedence-climbing chain in [`parser.rs`](../../crates/solix-compilation/src/phases/parser/parser.rs), bounded by `MAXIMUM_EXPRESSION_DEPTH = 32` (`E0148` `ExpressionNestingDepthExceeded`). From lowest to highest precedence, the grammar descends through right-associative assignment (`=`, `+=`, `-=`, `*=`, `/=`, `%=`), right-associative ternary conditional (`? :`), left-associative logical OR (`||`), logical AND (`&&`), bitwise OR (`|`), bitwise XOR (`^`), bitwise AND (`&`), equality (`==`, `!=`), relational comparison and runtime type test (`<`, `>`, `<=`, `>=`, `instanceof`), bit shifts (`<<`, `>>`), additive (`+`, `-`), multiplicative (`*`, `/`, `%`), prefix unary (`!`, `-`, `+`, `~`, `++`, `--`) and C-style `(Type)expr` cast, postfix chaining (`(...)`, `<TypeArgs>(...)`, `.member`, `::member`, `[index]`, `++`, `--`), and primary atoms.

Parenthesized and bracketed primaries use bounded lookahead to disambiguate overloaded surface syntax deterministically: `(...)` distinguishes empty zero-arg lambdas `() => ...`, multi-parameter lambdas `(param_one, param_two) => ...`, speculative C-style casts `(Type)expr`, multi-element tuples `(elem_one, elem_two)`, single-parameter lambdas `(item) => ...`, and parenthesized grouping `(expr)`; similarly, `[` distinguishes capture-list lambdas `[cap_one, cap_two](...) => ...` from array literals `[elem_one, elem_two]`, and `[]` distinguishes empty-capture lambdas `[]() => ...` from empty array literals `[]`. At runtime, [`emitter.rs`](../../crates/solix-compilation/src/phases/emitter/emitter.rs) guarantees strict left-to-right operand evaluation: binary operators evaluate `left` completely before `right`, and calls evaluate the callee/receiver followed strictly by positional arguments left to right after [Call Normalization](../spec/compilation/pipeline/binder/call_normalization.md) injects omitted default arguments and packs variadic trailing arguments into a `TupleCreation` bundle. Only `&&`, `||`, and ternary `?:` short-circuit via `JumpIfFalse` or `JumpIfTrue` so unevaluated branches never execute.

Across [`Expression`](../../crates/solix-compilation/src/phases/parser/statements/expressions.rs) (`19` AST variants) and the [Expressions Index](../spec/language/expressions/README.md) (`21` surface expression forms plus tuple creation), Solix organizes value-producing forms into five semantic groups:

Primary atoms and path lookups cover [Literal Expressions](../spec/language/expressions/literal.md) (`int32`/`uint32` scalars promoted automatically to `int64`/`uint64` when exceeding 32-bit bounds, `float64` floats, `string`, `char`, `bool`, and `null`), [Identifier Expressions](../spec/language/expressions/identifier.md), [`this`](../spec/language/expressions/this.md) (valid solely in instance methods, constructors, destructors, and operators; `E0260` in `static` scope), and [`super`](../spec/language/expressions/super.md) (bound to the superclass `Type::Class` and lowered to `CallDirect` or `CallExtern` to invoke overridden base methods directly; `E0228` when no superclass exists). Member lookup strictly separates [Instance Member Access (`.`)](../spec/language/expressions/member_access.md) from [Static Scope Resolution (`::`)](../spec/language/expressions/scope_resolution.md) on `Expression::MemberAccess` via `is_scope_resolution`: `::` resolves namespace paths, static fields, static methods, and enum variants, whereas `.` resolves instance fields, `.length` properties on arrays/tuples/strings, and instance methods.

Operator expressions span [Unary Expressions](../spec/language/expressions/unary.md) (requiring valid mutable l-values for prefix/postfix `++`/`--` via `E0107`, `bool` for `!`, integer operands for bitwise `~` via `E0288`, and lifting `-2147483648` / `-9223372036854775808` cleanly to signed `int32`/`int64`), [Binary Expressions](../spec/language/expressions/binary.md) (supporting string `+` concatenation, numeric promotion, enum mismatch checks, and user-defined `@op_<tok>` overload calls), [Assignment Expressions](../spec/language/expressions/assignment.md) (restricting targets to mutable identifiers, member accesses, or array subscripts via `E0106`, `E0210`, `E0253`), and [Ternary Conditional Expressions](../spec/language/expressions/ternary.md) (requiring `bool` conditions and mutually assignable branch types).

Invocation, allocation, and aggregate forms include [Function & Method Calls](../spec/language/expressions/call.md) (supporting explicit generic calls `fn<TypeArg>(args)` via `is_generic_call_lookahead` as well as automatic template deduction in `deduce_template_argument`), [Object Instantiation (`new Class(args)`)](../spec/language/expressions/instantiation.md) (forbidding `abstract` classes and interfaces via `E0217`, checking constructor overloads, monomorphizing generic classes on demand, and emitting `AllocObject` plus constructor invocation), [Array Creation](../spec/language/expressions/array_creation.md) (`new ElementType[length]`, rejecting negative constant lengths via `E0299` and non-integer lengths via `E0250`), [Array Literals](../spec/language/expressions/array_literal.md) (`[elem_one, elem_two]` or `{elem_one, elem_two}`), [Array & String Indexing](../spec/language/expressions/array_access.md) (`collection[index]`, plus static tuple bounds checking `E0252`), tuple construction (`tuple(val_one, val_two)` or `(val_one, val_two)`), and compiler-synthesized `Expression::Block` nodes generated during AST inlining.

Reflection, conversion, and callable expressions round out the expression system. [Explicit Casts](../spec/language/expressions/cast.md) accept both `cast(expr, TargetType)` and `(TargetType)expr`, validating class inheritance relationships statically (`E0269`) and emitting `ConvIToF`, `ConvFToI`, or runtime-checked `CastCheck` (`R0006` `InvalidCast`). [Instanceof Expressions](../spec/language/expressions/instanceof.md) test reference class/interface subtyping (`OpCode::Instanceof`) or tuple element runtime tags (`OpCode::TupleInstanceof`), rejecting primitive targets via `E0270`. [Sizeof Expressions (`sizeof(Type)`)](../spec/language/expressions/sizeof.md) fold at compile time into `LoadI32` constants equal to primitive byte widths or `ClassLayout::instance_size_bytes` (`8`-byte header plus aligned fields), while [Default Value Expressions (`default(Type)`)](../spec/language/expressions/default.md) materialize typed zero, `false`, or `null` constants even inside monomorphized generics. Finally, [Function Pointer Expressions](../spec/language/expressions/function_pointer.md) and [Lambda & Closure Expressions](../spec/language/expressions/lambda.md) unify callable values under `Type::FunctionPointer`: [`closures.rs`](../../crates/solix-compilation/src/phases/emitter/closures.rs) computes free-variable captures (`find_free_variables`), synthesizes `@lambda_<id>` functions prefixed with `UnpackCaptures`, and emits `PackClosure` at the lambda expression site.

```solix
package app.expressions_demo;

import solix.io.Console;

public class Box<ItemType> {
    public ItemType stored_value;

    public Box(ItemType initial_value) {
        this.stored_value = initial_value;
    }

    public ItemType get_or_default(bool use_default) {
        return use_default ? default(ItemType) : this.stored_value;
    }
}

public class Main {
    public static int32 apply_fn(int32(*mapper)(int32), int32 input_val) {
        return mapper(input_val);
    }

    public static int32 main() {
        Box<int32> number_box = new Box<int32>(21);
        int32 offset = sizeof(int64);
        int32(*add_offset)(int32) = [offset](int32 current) => current + offset;
        int32 combined = Main::apply_fn(add_offset, number_box.get_or_default(false));
        float64 widened = cast(combined, float64);
        Console::println("Result=" + widened);
        return 0;
    }
}
```

> [!TIP]
> Lambdas that capture zero outer variables—and direct references to static or package functions—encode as allocation-free `Value::FnPtr(func_id)` values via `PackClosure` without allocating on `VirtualHeap`. Only lambdas capturing outer locals allocate closure objects and insert `IncRef` guards on reassigned reference captures. Consult [Closures Emission Spec](../spec/compilation/pipeline/emitter/closures.md) and the [Functions & Lambdas Tutorial](../guide/09_functions_and_lambdas.md).

---

## Compile-Time & Runtime Cross-Domain Delegation

The Language Architecture establishes an explicit contract separating high-level syntax and static semantics from compiler lowering and virtual machine execution. Source units cross three architectural domains so every language guarantee—type soundness, generic specialization, deterministic RAII cleanup, exception unwinding, and FFI safety—holds end-to-end without circular dependencies between front-end parsing and back-end execution.

```mermaid
sequenceDiagram
    participant Source as ".slx Source + manifest.yaml"
    participant Binder as "Compilation Pipeline (Lexer/Parser/Binder)"
    participant Emitter as "Optimizer, Emitter & Bundler"
    participant VM as "Runtime VM, VirtualHeap & JIT"

    Source->>Binder: DependencyResolution + Lexing + Parsing
    Binder->>Binder: Pass 1-3, Call Normalization & Monomorphization
    Binder->>Emitter: BindingArtifacts (Layouts, VTables, NodeTypes)
    Emitter->>Emitter: AST/Bytecode Opt, ARC IncRef/DecRef, Unwind Tables
    Emitter->>VM: Verified .slxb / .slxp Container
    VM->>VM: Binary Loader, Bytecode Verifier & @init Post-Order
    VM->>VM: 64-bit Register Dispatch / Quickening / Cranelift JIT + ARC
```

Within the [Compilation Architecture](compilation.md), [`CompilationPipeline::standard`](../../crates/solix-compilation/src/pipeline.rs) chains `DependencyResolutionPhase`, `LexerPhase`, `ParserPhase`, `BinderPhase`, `AstInlinerPhase`, `EmitterPhase`, and `BytecodeOptimizerPhase` (while `Debug`/`Test` profiles skip AST inlining and bytecode optimization, and `check`/`lsp` halt after binding). Inside `BinderPhase`, generic classes and methods remain unspecialized blueprints until concrete instantiations trigger [`GenericBlueprintRegistry::monomorphize_class`](../../crates/solix-compilation/src/phases/binder/monomorphizer.rs) (guarded at recursion depth `64` via `E0318`), synthesizing concrete `ClassLayout` records with `8`-byte object headers, aligned fields, `vtable_methods`, and `itable_methods` ([Monomorphizer Spec](../spec/compilation/pipeline/optimizer/monomorphizer.md), [Binder Index](../spec/compilation/pipeline/binder/README.md)). `EmitterPhase` then prunes dead AST definitions (`ast_dce`), synthesizes the module static initializer (`@init` at function index `0`, [Static Layout Spec](../spec/compilation/pipeline/emitter/static_layout.md)), mangles external cross-package symbols with content-addressed `<pkg>#<sha256_16>::` prefixes, emits register bytecode ([Bytecode Emitter](../spec/compilation/pipeline/emitter/bytecode_emitter.md), [Object Model Spec](../spec/compilation/pipeline/emitter/object_model.md)), and packages `.slxb` sections plus `.slxast` export manifests inside `.slxp` archives.

Within the [Runtime VM Architecture](runtime.md), the binary loader validates dependency SHA-256 checksums and runs the load-time [Bytecode Verifier](../spec/runtime/loader/bytecode_verifier.md) over every instruction opcode, register index, jump target, and constant pool entry before invoking dependency `@init` initializers in topological post-order ([Static Initialization](../spec/runtime/loader/static_initialization.md)). Execution maps Solix's static types onto 64-bit tagged [`Value`](../../crates/solix-runtime/src/value/model.rs) registers (`Null`, `Bool`, `I32`, `I64`, `F64`, `Ref`, `FnPtr`) inside `32`-byte [`CallFrame`](../spec/runtime/execution/call_frames.md) register windows, dynamically [quickening](../spec/runtime/execution/quickening.md) monomorphic `CallVirtual` instructions into `CallVirtualDirect`, fusing unit-stride integer loops into `ForLoopI32` superinstructions ([ISA Spec](../spec/runtime/execution/isa.md)), and JIT-compiling eligible hot functions via Cranelift (`x86_64` and `aarch64`). Heap instances, strings, arrays, tuples, and capturing closures live inside [`VirtualHeap`](../../crates/solix-runtime/src/memory/heap.rs) behind `8`-byte `BlockHeader` metadata: [`arc.rs`](../../crates/solix-runtime/src/memory/arc.rs) executes deterministic `inc_ref`/`dec_ref` updates, triggers `@dtor` (`~ClassName()`) immediately when strong reference counts reach zero, invalidates dangling `weak` slots via `WeakTracker`, and reclaims cyclic object graphs through a bounded synchronous [Cycle Collector](../spec/runtime/memory/cycle_collector.md). Runtime faults—such as division by zero (`R0003`), out-of-bounds indexing (`R0004`), null dereferences (`R0005`), invalid downcasts (`R0006`), unhandled exceptions (`R0014`), or failed assertions (`R0018`)—raise [`RuntimeErrorCode`](../../crates/solix-runtime/src/exceptions/errors.rs) [Runtime Traps](../spec/runtime/errors/runtime_traps.md) (`R0000`–`R0027`), while `native` methods bridge into host extensions through [`NativeRegistry`](../spec/runtime/execution/native_registry.md).

> [!CAUTION]
> While front-end lexing, parsing, binding, and runtime container loading run inside `#![forbid(unsafe_code)]`, `native` FFI calls and VM/Cranelift JIT dispatch cross into `#![deny(unsafe_op_in_unsafe_fn)]` host boundaries. Bypassing verification with `--no-verify` disables compile-time and load-time SHA-256 dependency validation; consult the [Runtime Architecture](runtime.md), [Bytecode Verifier](../spec/runtime/loader/bytecode_verifier.md), and [C/Rust FFI ABI Contract](../spec/runtime/ffi/abi_contract.md) before loading untrusted packages or authoring `native` libraries.

---

## References

### Uses / Redirects To
- [Language Specifications Index](../spec/language/README.md) — Serves as the normative entrypoint to all six language specification categories covering `lexical`, `types`, `primitives`, `modifiers`, `statements`, and `expressions`.
- [Lexical Grammar](../spec/language/lexical.md) — Defines the formal character stream rules, `58` reserved keywords, numeric/string/character literals, and comment scanning tokens.
- [Static Type System](../spec/language/types.md) — Specifies type annotations, nominal and structural subtyping variance, lossless widening chains, and explicit cast validation rules.
- [Primitives Index](../spec/language/primitives/README.md) — Indexes the individual specifications for all `16` primitive scalar and built-in reference types.
- [Modifiers Index](../spec/language/modifiers/README.md) — Documents individual constraints and compatibility matrices for all `14` declaration and member modifiers.
- [Statements Index](../spec/language/statements/README.md) — Catalogs specifications for side-effecting expression statements, `14` declaration forms, and `16` structured control-flow statements.
- [Expressions Index](../spec/language/expressions/README.md) — Details all `21` surface expression forms, operator precedence tiers, `::` versus `.` resolution, and lambda closures.
- [Compilation Architecture](compilation.md) — Describes the multi-pass compiler pipeline, generic monomorphization, ARC lowering, `.slxb` binary layout, and `.slxp` packaging.
- [Runtime VM Architecture](runtime.md) — Specifies bytecode verification, 64-bit register dispatch, Cranelift JIT execution, deterministic ARC heap collection, unwinding, and native FFI bridges.
- [Solixlib Architecture](solixlib.md) — Covers the standard library packages (`solix.core`, `solix.collections`, `solix.io`) authored in Solix atop `native` bindings.
- [Toolchain Architecture](toolchain.md) — Details the CLI subcommands (`check`, `compile`, `build`, `run`, `fmt`), LSP server, and DAP debugger consuming front-end compiler artifacts.
- [Hello World Tutorial](../guide/03_hello_world.md) — Introduces Solix `package` headers, `import` directives, `Main` entrypoints, and CLI execution step by step.
- [Variables & Types Tutorial](../guide/04_variables_and_types.md) — Demonstrates primitive scalars, homogeneous arrays, tuples, `const` immutability, and explicit `cast` conversions.
- [Control Flow Tutorial](../guide/05_control_flow.md) — Demonstrates structured `if`/`else` branching, `switch` dispatch, `for` loops, `while` loops, and `do..while` loops.
- [Classes & OOP Tutorial](../guide/06_classes_and_oop.md) — Demonstrates classes, interfaces, enums, constructors, destructors, virtual overrides, and `::` versus `.` access.
- [Memory & ARC Tutorial](../guide/07_memory_and_arc.md) — Demonstrates deterministic RAII destructors (`~ClassName()`) and `weak` cycle-breaking fields on reference graphs.
- [Error Handling Tutorial](../guide/08_error_handling.md) — Demonstrates `Exception` subclasses, `throw`, `try`/`catch`/`finally` unwinding, and `assert` checks.
- [Functions & Lambdas Tutorial](../guide/09_functions_and_lambdas.md) — Demonstrates static methods, `Ret(*)(Params)` function pointers, and lexical capture closures.
- [Generics Tutorial](../guide/10_generics.md) — Demonstrates parameterized classes, type constraints, and compile-time monomorphization.

### Used By / Referenced From
- [Architectures Index](README.md) — Aggregates all six domain architecture monographs into a unified systems overview.
- [Compilation Architecture](compilation.md) — Builds its lexing, recursive-descent parsing, semantic binding, and lowering stages directly atop this language specification.
- [Runtime VM Architecture](runtime.md) — Executes the language semantics (`weak`, `~ClassName()`, `throw`, virtual dispatch, closures) emitted from these front-end contracts.
- [Solixlib Architecture](solixlib.md) — Authors standard library APIs using the generics, interfaces, exceptions, and `native` declarations defined here.
- [Specifications Hub](../spec/README.md) — Maps the `docs/spec/language/` specification hierarchy back to this domain architecture monograph.
- [Language Specifications Index](../spec/language/README.md) — Roots its six child language specification trees directly in this architecture document.
- [Source Mapping Input Specification](../spec/compilation/inputs/source_mapping.md) — Maps `.slx` compilation units formatted by these grammar rules into indexed compiler input buffers.
- [Toolchain Tools Index](../spec/toolchain/tools/README.md) — Catalogs formatter and documentation tools that inspect and link this language reference.
- [Hello World Tutorial](../guide/03_hello_world.md) — Connects learners from their first `.slx` program directly to this language architecture reference.
- [Repository Root README](../../README.md) — Links repository readers directly from the project overview to the Language Architecture monograph.
