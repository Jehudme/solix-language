# Operator Overload Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), [`crates/solix-compilation/src/phases/emitter/pipeline.rs`](../../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Operator overload declarations let classes define custom domain semantics for built-in infix operator expressions such as vector arithmetic (`+`, `-`, `*`, `/`, `%`), structural equality (`==`, `!=`), and relational ordering (`<`, `<=`, `>`, `>=`). Modeled by `OperatorDeclaration` in [`declarations.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs), an operator declaration binds a class instance receiver as `this` (`r0`), accepts a right-hand operand parameter, and lowers to a canonical member symbol prefixed by `@op_` (`solix_common::op_member_name`, such as `@op_+` or `@op_==`).

Solix constrains operator overloading to member functions on nominal classes rather than free global functions (`E0118`) and prohibits overloading short-circuit logical, assignment, or arbitrary punctuation operators (`E0135`). Dispatching operators exclusively through the left-hand class receiver preserves unambiguous left-to-right [Binary Expression](../../expressions/binary.md) evaluation, integrates cleanly with class vtable/method layouts and generic monomorphization, and allows statements such as `switch` on class instances to resolve `operator ==` and `operator !=` directly (`E0292` when absent).

> [!NOTE]
> Solix supports overloading binary arithmetic/comparison/bitwise operators (`+`, `-`, `*`, `/`, `%`, `==`, `!=`, `<`, `<=`, `>`, `>=`, `&`, `|`, `^`, `<<`, `>>` taking 1 parameter), unary operators (`~`, `!`, `++`, `--`, and unary `-`/`+` taking 0 parameters), and subscript indexing (`[]` taking 1 parameter for reads `obj[index]` or 2 parameters for writes `obj[index] = value`), resolved across class inheritance chains.

Across the compiler, `ParserState::parse_operator_declaration` parses optional return-type placement (leading `RetType operator +(...)` or trailing `operator +(...) => RetType`) and restricts modifiers to `public` and `inline`, Pass 2 registers `<Class>::@op_<token>` into `SymbolTable` and `ClassLayout`, Pass 3 resolves operator expressions and `switch` equality checks against class members, and [`emitter.rs`](../../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) lowers overloaded infix expressions to `CallDirect` (or `CallExtern` for external classes) passing `(left, right)` in a 2-register call window.

## Syntax and Lexical Grammar

```ebnf
op_decl   ::= { modifier } [ type_annotation ] "operator" op_token
              "(" [ param_list ] ")" [ "=>" type_annotation ] ( block | ";" ) ;
op_token  ::= "+" | "-" | "*" | "/" | "%" | "==" | "!=" | "<" | "<=" | ">" | ">="
            | "&" | "|" | "^" | "<<" | ">>" | "~" | "!" | "++" | "--" | "[]" ;
```

In [`parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_class_member` invokes `parse_operator_declaration` from two paths: directly when `TokenKind::KeywordOperator` follows modifiers (in which case `=> RetType` may follow the parameter list, defaulting to `void` if omitted), or after `parse_type_annotation()` when a leading return type precedes `operator` (the idiomatic `public Vector2 operator +(Vector2 rhs)` form). After consuming `operator`, the parser reads a single `operator_token` (or adjacent `[` + `]` normalized to `[]`) and checks it against the overloadable token set `{+, -, *, /, %, ==, !=, <, <=, >, >=, &, |, ^, <<, >>, ~, !, ++, --, []}`; any disallowed token such as `&&`, `||`, `=`, or `+=` immediately fails parsing with `E0135` (`InvalidOperatorOverload`).

Next, `parse_operator_declaration` calls `parse_parameter_list()`, optionally consumes `=>` (`TokenKind::OperatorFatArrow`) plus a return `type_annotation` when no leading return type was supplied, and parses either a `{ ... }` block via `parse_block()` or `;`. Declaring `operator` at file top level outside any `class` (with or without a leading return type) or inside a function body records `E0118` (`OperatorOutsideClass`). Inside an `interface` body, `parse_interface_declaration` parses only typed method signatures, so placing `operator` inside an interface fails syntax parsing.

## Contextual Rules, Modifiers, and Type Semantics

Operator declarations are valid exclusively inside `class` bodies (`ClassMember::Operator`). In `ParserState::validate_modifiers`, the allowed modifier slice for `"operator"` is strictly `[Modifier::Public, Modifier::Inline]`. Attaching `static`, `virtual`, `override`, `abstract`, `final`, `private`, `protected`, `internal`, `const`, `weak`, `native`, or `extern` emits `E0200` (`InvalidOperatorModifier`) during parsing (and Pass 2 additionally emits `E0278` for `native` or `E0275` for `extern`), while duplicate modifiers emit `E0172` (`DuplicateModifierOnDeclaration`).

During Pass 2 in [`pass2_type_hierarchy.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), the binder resolves the operator's return and parameter types (supporting class-level generic parameters inside generic classes and rejecting `void` parameters via `E0254` and unknown types via `E0255`). Pass 2 computes `op_member_name(operator_token.as_static_str())` (producing `@op_+`, `@op_==`, etc.), assigns a `vtable_methods` and `method_slots` entry on `ClassLayout`, and verifies `parameter_types.len() == 1`. Any operator declaration whose parameter count is not `1` emits semantic diagnostic `E0220` (`InvalidOperatorOverload`: `"Binary operator declared in class must take exactly 1 parameter"`). In `BinderPhase`, `public` operators on `public` classes also undergo `E0328` (`PrivateDependencyTypeLeak`) audits across both return and parameter types.

During Pass 3 in [`pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), `visit_operator_declaration` sets `current_method_return_type` to the resolved operator return type, binds formal parameters (`E0202` on duplicate names), and checks the body statements with `this` available as the left-hand receiver. At binary expression sites (`left op right`), Pass 3 inspects `left_type` to select dispatch rules by operator category. For arithmetic operators (`+`, `-`, `*`, `/`, `%`), encountering a `Type::Class` left operand resolves `@op_<op>` on the class's members and adopts its declared `return_type`, emitting `E0220` (`InvalidOperatorOverload`) if the class defines no matching overload. For equality operators (`==`, `!=`), comparisons against `null` always evaluate pointer equality as `bool` without invoking `@op_==` or `@op_!=`, whereas non-null `Type::Class` comparisons resolve `@op_==` or `@op_!=` if implemented (returning its declared return type) and fall back to reference identity `bool` comparison otherwise; inside `switch` statements, switching on a class expression requires `class_implements_equality_operator`, emitting `E0292` (`SwitchClassMissingEqualityOperator`) when neither `@op_==` nor `@op_!=` is present. For relational ordering operators (`<`, `<=`, `>`, `>=`), a `Type::Class` left operand resolves `@op_<op>` on the class members and adopts its return type, failing with `E0203` (`TypeMismatch`) when no overload exists.

> [!IMPORTANT]
> Operator resolution on `null` comparisons (`obj == null` and `obj != null`) always performs built-in reference null-checks and never invokes `operator ==` or `operator !=`, avoiding null-dereference traps (`R0005`) when guarding uninitialized instances.

## Ownership, Lowering, and Runtime Behavior

In [`pipeline.rs`](../../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs), `compile_operator` compiles each `ClassMember::Operator` into a `CompiledFunction` named `<QualifiedClass>::@op_<token>` (and registers typed keys `<Class>::@op_<token>(<ParamType>)` plus unsuffixed fallback keys `<Class>::@op_<token>` in `function_ids`, including monomorphized specializations for generic classes). Like instance methods, `compile_operator` allocates `param_count = 1 + op.parameters.len()` registers with `r0` bound to `this` and `r1` bound to the right-hand parameter, emits the body, and appends `emit_return_arc_cleanup(None)` plus `OpCode::Return` when no explicit return terminates the function.

At binary expression emission sites in [`emitter.rs`](../../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), when `left_type` is a non-null `Type::Class` and an overloaded `@op_<token>` function ID (or external class overload) resolves, the emitter evaluates `left` then `right` left-to-right, allocates a 2-register call window (`arg_base` for `this = left`, `arg_base + 1` for `right`), and emits `OpCode::CallDirect` (or `OpCode::CallExtern` for `extern` classes) rather than primitive VM arithmetic instructions. Overloaded operators execute under standard call-frame [ARC](../../../runtime/memory/arc.md) rules: local allocations inside the operator body are released on return, while a newly constructed return object (such as `new Vector2(...)`) stays retained in the caller's destination register `dst`. Notice also that [Call Normalization](../../../compilation/pipeline/binder/call_normalization.md) visits `OperatorDeclaration` bodies to normalize any nested method or constructor calls inside the overload implementation.

## Verified Examples and Anti-Patterns

The valid example below defines a `Vector2` class overloading `+`, `-`, `==`, and `<` using `public` operator declarations, illustrating chained arithmetic, structural equality, null-safe identity check, and ordering comparison in `Main::main`.

```solix
package app.operators_demo;

import solix.io.Console;

public class Vector2 {
    public int32 coord_x;
    public int32 coord_y;

    public Vector2(int32 coord_x, int32 coord_y) {
        this.coord_x = coord_x;
        this.coord_y = coord_y;
    }

    public Vector2 operator +(Vector2 right_vec) {
        return new Vector2(this.coord_x + right_vec.coord_x, this.coord_y + right_vec.coord_y);
    }

    public Vector2 operator -(Vector2 right_vec) {
        return new Vector2(this.coord_x - right_vec.coord_x, this.coord_y - right_vec.coord_y);
    }

    public bool operator ==(Vector2 right_vec) {
        return this.coord_x == right_vec.coord_x && this.coord_y == right_vec.coord_y;
    }

    public bool operator <(Vector2 right_vec) {
        int32 left_sq = (this.coord_x * this.coord_x) + (this.coord_y * this.coord_y);
        int32 right_sq = (right_vec.coord_x * right_vec.coord_x) + (right_vec.coord_y * right_vec.coord_y);
        return left_sq < right_sq;
    }
}

public class Main {
    public static int32 main() {
        Vector2 start_vec = new Vector2(3, 4);
        Vector2 delta_vec = new Vector2(1, 2);
        Vector2 sum_vec = start_vec + delta_vec;
        Vector2 diff_vec = sum_vec - delta_vec;
        if (diff_vec != null && diff_vec == start_vec && delta_vec < start_vec) {
            Console::println("Vector operators verified");
            return 0;
        }
        return 1;
    }
}
```

The anti-pattern below shows forbidden operator overload patterns: declaring an operator outside a class (`E0118`), overloading a non-overloadable token like `&&` (`E0135`), attaching `static` or `virtual` modifiers (`E0200`), and declaring a binary operator with two explicit parameters instead of one (`E0220`).

```solix
// Anti-Pattern: top-level operator, unsupported token, invalid modifiers, and wrong parameter arity
package app.operators_invalid;

// public int32 operator +(int32 left_val, int32 right_val) { return left_val + right_val; } // E0118

public class ComplexValue {
    public int32 real_part;

    public ComplexValue(int32 real_part) {
        this.real_part = real_part;
    }

    // public bool operator &&(ComplexValue right_val) { return true; }         // E0135: InvalidOperatorOverload
    // static ComplexValue operator +(ComplexValue right_val) { return this; }  // E0200: InvalidOperatorModifier
    // public ComplexValue operator +(ComplexValue left_val, ComplexValue right_val) { return left_val; } // E0220
}

public class Main {
    public static int32 main() {
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Lists operator overloads among Solix's class-member declaration forms.
- [Static Type System](../../types.md) — Specifies operand types, return annotations, and `Type::Class` resolution rules.
- [Class Declaration](class.md) — Defines the enclosing class layout and `ClassMember::Operator` ownership.
- [Binary Expression](../../expressions/binary.md) — Dispatches infix arithmetic, equality, and relational expressions on class receivers to `@op_<token>`.
- [Unary Expression](../../expressions/unary.md) — Contrasts built-in unary semantics against class operator declarations.
- [Binder Call Normalization](../../../compilation/pipeline/binder/call_normalization.md) — Traverses operator bodies and resolves call-site metadata during binding.
- [Binder Errors](../../../compilation/diagnostics/binder_errors.md) — Documents `E0220`, `E0292`, and `E0328`.
- [Parser Errors](../../../compilation/diagnostics/parser_errors.md) — Documents `E0118`, `E0135`, and `E0200`.

### Used By / Referenced From
- [Declarations Index](README.md) — Indexes operator overload declarations within the language declaration taxonomy.
- [Statements Index](../README.md) — Places declarations in Solix's top-level statement hierarchy.
- [Binary Expression](../../expressions/binary.md) — Delegates custom class infix operations to `@op_<token>` members.
- [Switch Statement](../control_flow/switch.md) — Requires `operator ==` or `operator !=` (`E0292`) when switching on class instances.
