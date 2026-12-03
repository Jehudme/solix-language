# Instance Member Access (`.`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The instance member access operator (`.`) reads or mutates an instance field, inspects built-in instance properties such as `.length` on strings, arrays, and tuples, or binds an instance method receiver in [`Expression::MemberAccess`](../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs) with `is_scope_resolution: false`. Rather than overloading a single dot operator across both runtime instance state and compile-time namespace or static paths, Solix reserves `.` exclusively for operations against an evaluated runtime receiver value while dedicating `::` ([Static Scope Resolution (`::`)](scope_resolution.md)) to namespace, class-static, and enum-variant lookups.

During parsing, `.` participates in the postfix precedence chain immediately after primary atoms and binds left-to-right alongside index subscripts (`[]`) and call argument lists (`(...)`). Notably, [`lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs) inspects the byte following `.` on numeric literals so integer receivers like `42.abs()` tokenize `.` separately rather than scanning a malformed float, keeping postfix method chaining consistent across both primitives and reference instances. When a dot-accessed member is followed directly by argument parentheses, the parser folds the chain into `Expression::MethodCall` so [`call_normalization.md`](../../compilation/pipeline/binder/call_normalization.md) and [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) can distinguish receiver-bound method invocations from bare field loads.

During semantic checking in [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), the binder evaluates the receiver expression first, verifies that the target type permits instance member selection, and enforces the strict `.` versus `::` operator boundary. Attempting to read a `static` field or invoke a `static` method through an instance dot triggers `E0226` (`StaticAccessViaDot`) or `E0262` (`StaticMethodAccessViaInstance`), and the language server automatically offers a `.` to `::` quick-fix rewrite in [`code_actions.rs`](../../../../crates/solix-lsp/src/code_actions.rs).

> [!IMPORTANT]
> Instance member access requires an already-evaluated runtime receiver. Using `.` inside type annotations triggers `E0157` (`DotNotAllowedInTypePath`), while accessing `static` fields, `static` methods, or enum variants via `.` triggers `E0226` or `E0262`; consult [Static Scope Resolution (`::`)](scope_resolution.md) and [Binder Errors](../../compilation/diagnostics/binder_errors.md) for the exact diagnostic rules.

---

## Syntax and Lexical Grammar

Postfix member selection binds tighter than every unary and binary operator, associating left-to-right so chained projections (`order.customer.address`) parse as nested `MemberAccess` nodes whose inner `object` is evaluated before the outer field load.

```ebnf
member_access ::= postfix_expr "." identifier ;
```

Because `is_scope_resolution` is stored explicitly as `false` on the AST node, downstream passes never have to re-inspect token punctuation to distinguish `instance.field` from `Type::field`. When an invocation immediately follows (`receiver.method(arg_one)`), the parser constructs `Expression::MethodCall` instead while preserving the exact `is_scope_resolution: false` flag so static-versus-instance checks remain identical across fields and methods.

---

## Contextual Rules, Modifiers, and Type Semantics

Semantic validation in [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs) resolves member access according to the receiver's canonical `Type`. For `Type::Class` receivers, lookup walks the inheritance chain in `SymbolTable` honoring member visibility modifiers (`public`, `private`, `protected`, and `internal` defined under the [Modifiers Index](../modifiers/README.md)), rejecting inaccessible fields or methods at compile time. Attempting to read a `static` field through an instance dot emits `E0226` (`StaticAccessViaDot`), and calling a `static` method on an instance receiver emits `E0262` (`StaticMethodAccessViaInstance`).

For built-in aggregates, `.` exposes intrinsic read-only `.length` access on `Type::Array`, `Type::Tuple`, and `std.string` (`string`) values, evaluating to `int32` array/string/tuple length; writing to `.length` is rejected because it is not a mutable field l-value. On `weak` object fields, reading a field directly yields a strong or weak handle according to the field's declared type, while `const` instance fields forbid reassignment through `.` via [Assignment Expressions](assignment.md).

---

## Ownership, Lowering, and Runtime Behavior

In the compiler backend ([Bytecode Emitter](../../compilation/pipeline/emitter/bytecode_emitter.md)), the receiver expression is always evaluated strictly first into a temporary register before any field load or store instruction runs. For user class fields, the emitter reads the precomputed byte offset from [Class Memory Layout](../../compilation/pipeline/binder/layout.md) (always aligned at byte offset `>= 8` past the 8-byte runtime `BlockHeader`) and emits `GetField` or `SetField`, whereas `.length` lowers to `ArrayLen` or string-length intrinsic opcodes.

If the loaded instance field is an ARC-managed reference type, loading it into a register increments its strong reference count via [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md) unless consumed in a borrowed read, and overwriting an ARC reference field via `receiver.field = next_value` releases the previous field target atomically inside the VM ([ARC Memory](../../runtime/memory/arc.md)). Attempting to dereference a `null` receiver at runtime traps deterministically with `R0001`–band null-pointer/trap diagnostics documented in [Runtime Traps](../../runtime/errors/runtime_traps.md), rather than corrupting memory.

---

## Verified Examples and Anti-Patterns

The valid example below initializes an instance field on a `Counter` class, reads it via `.` inside an instance method, and inspects `.length` on an array receiver while keeping static `Console::println` calls on `::`.

```solix
package app.member_demo;

import solix.io.Console;

public class Counter {
    public int32 current_total;

    public Counter(int32 start_value) {
        this.current_total = start_value;
    }

    public void add_delta(int32 delta_amount) {
        this.current_total += delta_amount;
    }
}

public class Main {
    public static int32 main() {
        Counter counter_obj = new Counter(10);
        counter_obj.add_delta(5);
        int32[] samples = [counter_obj.current_total, 20];
        Console::println("Total=" + counter_obj.current_total + ", Len=" + samples.length);
        return 0;
    }
}
```

Accessing a `static` method or `static` field through an instance `.` expression violates the `.` versus `::` split and fails during semantic binding:

```solix
package app.member_anti_pattern;

public class Config {
    public static int32 default_port = 8080;
}

public class Main {
    public static int32 main() {
        Config instance_cfg = new Config();
        // Anti-Pattern: static field accessed through `.` triggers E0226 (StaticAccessViaDot)
        return instance_cfg.default_port;
    }
}
```

---

## References

### Uses / Redirects To
- [Expressions Index](README.md) — Surveys all 21 surface expression forms and their precedence hierarchy.
- [Static Scope Resolution (`::`)](scope_resolution.md) — Specifies the companion `::` operator required for namespaces, static members, and enum variants.
- [Assignment Expressions](assignment.md) — Defines mutable l-value rules when `.` appears on the left-hand side of `=`.
- [Class Memory Layout](../../compilation/pipeline/binder/layout.md) — Details aligned field byte offsets (`>= 8`) consumed by `GetField` and `SetField`.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Implements `.` vs `::` visibility and receiver validation.
- [Binder Errors](../../compilation/diagnostics/binder_errors.md) — Catalogs `E0226` (`StaticAccessViaDot`) and `E0262` (`StaticMethodAccessViaStatic`).

### Used By / Referenced From
- [Expressions Index](README.md) — Lists instance member access within postfix primary expressions.
- [Expression Statement](../statements/expression_statement.md) — Allows side-effecting method calls chained with `.` as standalone statements.
- [Language Architecture](../../../architecture/language.md) — Anchors Solix's `.` vs `::` syntactic design rule.
