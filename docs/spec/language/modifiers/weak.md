# Modifier: `weak`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), [`crates/solix-runtime/src/memory/arc.rs`](../../../../crates/solix-runtime/src/memory/arc.rs), [`crates/solix-runtime/src/memory/heap.rs`](../../../../crates/solix-runtime/src/memory/heap.rs), [`crates/solix-runtime/src/vm/fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `weak` modifier declares a non-owning reference field inside a class so objects can hold back-pointers, parent links, or observer caches without incrementing the target object's Automatic Reference Counting (ARC) strong reference count. When the last strong owner of a `weak` target drops out of scope, the target is reclaimed deterministically and its destructor (`~ClassName()`) executes immediately, while subsequent reads of the `weak` field automatically yield `null`.

Solix uses `weak` fields alongside its Bacon & Rajan [Cycle Collector](../../runtime/memory/cycle_collector.md) to make deterministic RAII teardown predictable in tree and graph data structures. Even though the runtime includes a cycle collector for accidental strong cycles, breaking parent-child or observer-subject cycles explicitly with `weak` ensures deterministic destruction at exact scope boundaries with zero deferred collection latency.

Across compilation and runtime execution, `weak` fields receive dedicated tracking metadata. The parser restricts `weak` to class field declarations; [Binder Type Hierarchy](../../compilation/pipeline/binder/type_hierarchy.md) verifies that the field has a reference type (`E0229`), records its byte offset in `ClassLayout::weak_field_offsets`, and excludes it from `reference_field_offsets`; [Bytecode Emitter](../../compilation/pipeline/emitter/bytecode_emitter.md) tags `GetField` and `SetField` instructions with `FLAG_WEAK` (`0x01`); and [`VirtualHeap`](../../../../crates/solix-runtime/src/memory/heap.rs) validates generation tokens on every weak read so reused heap addresses never produce dangling or ABA pointers.

> [!NOTE]
> Because reading a `weak` field returns `null` after its target has been destroyed, always check `!= null` before accessing members on a value loaded from a `weak` field. See [ARC Memory Model](../../runtime/memory/arc.md).

---

## Syntax and Lexical Grammar

```ebnf
weak_field_decl  ::= { field_modifier } "weak" { field_modifier }
                     reference_type identifier [ "=" expression ] ";" ;

field_modifier   ::= "public" | "protected" | "private" | "internal"
                     | "static" | "const" | "extern" ;
```

The lexer scans `weak` as `TokenKind::KeywordWeak`, mapped by `parse_modifiers` in [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs) to `Modifier::Weak`. Inside `parse_class_member`, `validate_modifiers` admits `Modifier::Weak` on class `"field"` declarations alongside visibility modifiers, `static`, `const`, and `extern` (though an `extern` weak field may not carry an initializer, `E0154`). Repeating `weak` on the same declaration emits `E0172` (`DuplicateModifierOnDeclaration`), and pairing multiple visibility modifiers triggers `E0173` (`ConflictingVisibilityModifiers`).

Placing `weak` on any non-field declaration triggers parser rejection: `E0196` (`InvalidClassModifier`) on a `class`, `E0197` (`InvalidInterfaceModifier`) on an `interface`, `E0198` (`InvalidEnumModifier`) on an `enum`, `E0199` (`InvalidFreeFunctionModifier`) on a free top-level function, `E0200` (`InvalidOperatorModifier`) on an operator overload, and `E0130` (`InvalidDestructorModifier`) on a destructor (`~ClassName()`). Using `weak` on module-level statements (`package`, `import`, `alias`) triggers `E0185` (`ModifierOnModuleStatement`), and placing `weak` on a local variable declaration inside a function body triggers `E0117` (`ModifierOnLocalVariable`).

---

## Contextual Rules, Modifiers, and Type Semantics

Semantic validation in [`pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs) enforces strict placement and type constraints on `weak`. If `weak` appears on a top-level standalone field, interface method, free function, class, class method, or constructor, the binder emits `E0275` (`ModifierNotApplicableToDeclaration`). Within a class body, `weak` is valid exclusively on reference-typed fields—covering class types, interface types, arrays, tuples, and function/closure reference types (`unwrapped_field_type.is_reference_type()`).

Whenever a `weak` field is declared with a non-reference value type—such as `int32`, `int64`, `float64`, `bool`, `char`, or an `enum`—`pass2_type_hierarchy.rs` rejects it with `E0229` (`InvalidWeakModifier`), because primitive values live inline without heap headers or ARC reference counts. On valid reference-typed `weak` fields, the binder inserts `current_field_offset` into `class_layout.weak_field_offsets` instead of `class_layout.reference_field_offsets`. Subclasses inherit their parent's `weak_field_offsets` verbatim during layout construction.

When evaluating expressions that read or write a `weak` field, normal Solix type-checking rules apply without requiring separate `Option` wrapper syntax: reading `node.parent_node` produces a nullable reference of the field's declared class or interface type (yielding `null` if uninitialized or if the referent was destroyed), and assigning `node.parent_node = target` accepts any subtype of the field's declared type or `null`.

> [!IMPORTANT]
> `weak` fields are excluded from `ClassLayout::reference_field_offsets`. Consequently, destroying the holder object does not decrement the referent's strong reference count, and the cycle collector never traverses `weak` edges as strong ownership links.

---

## Ownership, Lowering, and Runtime Behavior

During emission in [`object_model.rs`](../../../../crates/solix-compilation/src/phases/emitter/object_model.rs) and [`pipeline.rs`](../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs), `ClassLayout::weak_field_offsets` is copied into `CompiledClass::weak_field_offsets` and serialized into the `.slxb` `Classes` table (`binary.rs`), while `Modifier::Weak` maps to `DeclarationModifier::Weak` in exported API metadata. Whenever [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) compiles a field read or write targeting a `weak` offset (checked via `is_weak_field`), it sets `FLAG_WEAK` (`0x01`) in the instruction's `flags` byte on `OpCode::GetField` and `OpCode::SetField`.

At optimization time, [Escape Analysis](../../compilation/pipeline/optimizer/escape_analysis.md) disables scalar replacement for any class whose `weak_field_offsets` is non-empty so weak-tracked heap slots retain stable addresses. Both [Bytecode Optimizer](../../compilation/pipeline/optimizer/bytecode_optimizer.md) and the Cranelift JIT (`jit/compiler.rs`) check `FLAG_WEAK` and preserve slow-path weak tracking semantics whenever the flag is set.

At runtime in [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs) and [`heap.rs`](../../../../crates/solix-runtime/src/memory/heap.rs), `weak` fields enforce generation-validated zero-on-free safety across writes, reads, and deallocations. On a **weak write** (`SetField` with `FLAG_WEAK`), `execute_set_field_slow` writes the raw value to `field_addr`, skips both `arc::inc_ref` on the new target and `release_reference_cold` on the previous value, and invokes `heap.record_weak_slot(obj_addr, field_addr, target_addr)`. If `target_addr == 0`, prior slot tracking is cleared; if the target block header is live (`tag != BlockTag::Raw && ref_count > 0`), `WeakTracker` assigns or reuses a non-zero generation token in `live_targets[target_addr]`, stores `(target_addr, target_generation)` in `slot_generations[field_addr]`, and records `field_addr` under `slots_by_owner[obj_addr]`, whereas an already-dead target receives generation `0`.

On a **weak read** (`GetField` with `FLAG_WEAK`), before returning `Value::Ref(target_addr)`, `execute_get_field_slow` invokes `heap.validate_weak_slot(field_addr, target_addr)`. Validation checks that `slot_generations[field_addr]` matches `(target_addr, recorded_gen)` with `recorded_gen != 0`, that `live_targets.get(&target_addr) == Some(&recorded_gen)`, and that the target's `BlockHeader` still has `tag != BlockTag::Raw && ref_count > 0`. If any check fails—including when the freed address has been reused by a new allocation—`validate_weak_slot` removes the stale entry, `execute_get_field_slow` lazily writes `Value::TAG_NULL` back to `field_addr`, and the instruction returns `Value::Null`. Finally, on **target or holder destruction** (`invalidate_weak_on_free_cold`), freeing any heap object at `freed_addr` removes `freed_addr` from `live_targets` (invalidating every weak slot pointing to it) and clears every weak slot owned by `freed_addr` in `slots_by_owner`.

> [!WARNING]
> Do not assume a weak reference remains dangling-free without VM validation: if a target object is destroyed and its heap address is immediately reused by a subsequent `new` allocation, `WeakTracker` detects the generation mismatch and still returns `null` rather than exposing the unrelated new object.

---

## Verified Examples and Anti-Patterns

The valid example below models a parent-child tree where `TreeNode` holds a strong reference to `first_child` and a `weak` back-reference to `parent_node`. When `root_node` is dropped (reassigned to `null`), `child_node.parent_node` automatically evaluates to `null`.

```solix
package spec.modifiers.weak_demo;

import solix.io.Console;

public class TreeNode {
    public string node_name;
    public TreeNode first_child;
    public weak TreeNode parent_node;

    public TreeNode(string initial_name) {
        this.node_name = initial_name;
        this.first_child = null;
        this.parent_node = null;
    }

    ~TreeNode() {
        Console::println("Destroyed: " + this.node_name);
    }
}

public class Main {
    public static int32 main() {
        TreeNode root_node = new TreeNode("root");
        TreeNode child_node = new TreeNode("leaf");
        root_node.first_child = child_node;
        child_node.parent_node = root_node;

        root_node = null;
        if (child_node.parent_node == null) {
            Console::println("Parent reclaimed deterministically; weak ref is null");
        }
        return 0;
    }
}
```

When `root_node = null;` executes, `root_node`'s strong `ref_count` drops to `0` immediately because `child_node.parent_node` is `weak` and never incremented `root_node`'s reference count. `~TreeNode()` runs for `"root"`, and reading `child_node.parent_node` yields `null`.

The anti-pattern below shows four compile-time errors involving `weak`: applying `weak` to a primitive field (`E0229`), applying `weak` to a method (`E0275`), applying `weak` to a top-level field (`E0275`), and declaring a `weak` local variable (`E0117`).

```solix
// Anti-Pattern: invalid types and declaration contexts for weak
package spec.modifiers.weak_anti_pattern;

weak string global_label;                       // E0275: ModifierNotApplicableToDeclaration ('weak' on non-class field)

public class InvalidWeakHost {
    private weak int32 counter_value;           // E0229: InvalidWeakModifier (primitive type is not a reference)

    public weak void invalid_method() { }       // E0275: ModifierNotApplicableToDeclaration ('weak' on method)
}

public class Main {
    public static int32 main() {
        weak InvalidWeakHost local_ref = null;  // E0117: ModifierOnLocalVariable
        return 0;
    }
}
```

All four mistakes are rejected during parsing or type hierarchy binding before bytecode generation.

---

## References

### Uses / Redirects To
- [Modifiers Index](README.md) — Parent overview of all 14 declaration and member modifiers in Solix.
- [ARC Memory Model](../../runtime/memory/arc.md) — Explains strong `inc_ref`/`dec_ref` semantics, deterministic teardown, and `FLAG_WEAK`.
- [Cycle Collector](../../runtime/memory/cycle_collector.md) — Bacon & Rajan cycle reclamation that skips `weak_field_offsets`.
- [Object Layout](../../runtime/memory/object_layout.md) — Heap block headers, `BlockTag`, and field offset encoding.
- [Parser Errors](../../compilation/diagnostics/parser_errors.md) — Diagnostic reference for `E0117`, `E0130`, `E0154`, `E0172`, `E0173`, `E0185`, and `E0196`–`E0200`.
- [Binder Errors](../../compilation/diagnostics/binder_errors.md) — Diagnostic reference for `E0229` (`InvalidWeakModifier`) and `E0275` (`ModifierNotApplicableToDeclaration`).
- [Binder Type Hierarchy](../../compilation/pipeline/binder/type_hierarchy.md) — Records `weak_field_offsets` during `ClassLayout` construction.

### Used By / Referenced From
- [Modifiers Index](README.md) — Indexes `weak` under ARC Ownership for class instance fields.
- [Field Declaration](../statements/declarations/field.md) — Documents `weak` on reference-typed class fields.
- [ARC Memory Model](../../runtime/memory/arc.md) — Links to `weak` syntax for breaking strong reference cycles.
- [Memory & ARC Guide](../../../guide/07_memory_and_arc.md) — Showcases `weak` parent back-references in tree structures.
