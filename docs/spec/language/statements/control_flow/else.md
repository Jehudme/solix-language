# Else Branch Clause

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/control_flow.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/control_flow.rs`](../../../../../crates/solix-compilation/src/phases/emitter/control_flow.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The `else` clause attaches an optional fallback branch directly to a preceding [`if` statement](if.md), executing strictly when the `if` predicate evaluates to `false`. Modeling `else` as a clause on `if` keeps Solix's grammar compact—supporting `else if` ladders without a separate `elif` keyword—while deterministically resolving dangling-`else` ambiguity and enabling definite-assignment and return-completeness proofs across exhaustive branches.

## Syntax, Dangling-`else` Binding & `else if` Chaining

```ebnf
else_clause      ::= "else" branch_statement ;
branch_statement ::= block | if_stmt | statement_without_solitary_declaration ;
```

- **Dangling-`else` Rule:** An `else` clause always binds greedily to the **innermost** preceding `if` statement that does not yet have an `else` arm. To attach an `else` to an outer `if` across a nested `if`, wrap the inner `if` in a braced `{ ... }` [Block Statement](block.md).
- **`else if` Chaining:** Writing `else if (cond) ...` nests a full [`if` statement](if.md) directly as the fallback branch with no extra braces required; every chained `else if` enforces the same strict `bool` condition check (`E0203`) and evaluates sequentially top-to-bottom until the first `true` arm or terminal `else`.
- **Restrictions:** A stray `else` without an immediately preceding `if` branch is a syntax error. Placing an unbraced local variable or `const` declaration directly after `else` fails with `E0120` (`SolitaryDeclarationInBranchOrLoop`), and modifiers inside block contexts are rejected (`E0117`, `E0155`).

## Definite Assignment & Return-Path Deltas

Adding an `else` clause changes two compile-time flow analyses relative to a single-arm `if`:

- **Definite Local Initialization (`E0272`):** Assignments inside the `then` branch never carry into the `else` branch (or subsequent `else if` conditions). After an `if`/`else`, a local variable is definitely initialized if it is assigned on **both** arms, or if one arm unconditionally terminates (`return`, `throw`, or `exit`) and the surviving arm initializes it.
- **Return Completeness (`E0212`):** In a non-`void` callable, an `if` statement satisfies definite return **only** when a terminal `else` branch is present and every branch unconditionally returns, throws, or exits.

> [!NOTE]
> **Compiler & Runtime Lowering:** Condition evaluation, ARC scope cleanup for braced arms, and jump-target layout for `if`/`else` chains are specified in [If Branch Statement](if.md), [Control Flow Emitter](../../../compilation/pipeline/emitter/control_flow.md), and the [Bytecode Optimizer](../../../compilation/pipeline/optimizer/bytecode_optimizer.md).

## Verified Examples and Anti-Patterns

```solix
package app.else_demo;

public class Main {
    public static string describe_tier(int32 latency_ms) {
        string status_label;
        if (latency_ms < 0) {
            return "invalid";
        } else if (latency_ms <= 50) {
            status_label = "fast";
        } else {
            status_label = "normal";
        }
        return "tier=" + status_label; // Definitely initialized across non-returning arms
    }

    public static int32 main() {
        return Main::describe_tier(35).length;
    }
}
```

```solix
// Anti-Pattern: uninitialized read across arms, missing terminal else, and solitary declaration
package app.else_invalid;

public class Main {
    public static int32 compute_code(bool is_ready) {
        int32 computed_value;
        if (is_ready) {
            computed_value = 200;
            return computed_value;
        } else if (!is_ready) {
            // return computed_value;      // E0272: not initialized in this arm
            return 503;
        }
        // Missing final `else` triggers E0212 (MissingReturn)
        // else int32 fallback = 0;        // E0120: SolitaryDeclarationInBranchOrLoop
    }
}
```

---

## References

### Uses / Redirects To
- [If Branch Statement](if.md) — Specifies the parent `if` construct, strict `bool` condition rule, and branch scoping.
- [Block Statement](block.md) — Specifies `{ ... }` grouping for dangling-`else` disambiguation and local declarations (`E0120`).
- [Return Statement](return.md) — Interacts with exhaustive `if`/`else` chains to satisfy `E0212`.
- [Parser Errors](../../../compilation/diagnostics/parser_errors.md) — Catalogs `E0120` and branch syntax diagnostics.
- [Binder Errors](../../../compilation/diagnostics/binder_errors.md) — Catalogs `E0203`, `E0212`, and `E0272`.
