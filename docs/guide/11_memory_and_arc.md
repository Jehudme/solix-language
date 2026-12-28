# 11. Memory Management & ARC

> [!TIP]
> Solix frees acyclic heap objects deterministically using Automatic Reference Counting (ARC) and reclaims reference cycles via a safepoint-coordinated cycle collector. For object headers and allocator internals, see [Runtime Architecture](../architecture/runtime.md).

## 1. Deterministic Ownership & `~ClassName()`

Every class instance is allocated on the managed heap with a strong reference count. When a local variable leaves scope, is reassigned, or unwinds on exception, its count is decremented immediately. When the count hits zero, `~ClassName()` executes deterministically before the memory is reclaimed.

Destructors take zero modifiers (`public`, `private`, `static`, etc.) and zero parameters. Subclass destructors automatically chain to their superclass destructor even on an early `return;` inside `~Derived()`.

## 2. Breaking Reference Cycles with `weak`

Even though Solix includes a synchronous Bacon & Rajan cycle collector with microsecond-budgeted deferred root processing (coordinating brief stop-the-world safepoint pauses with running VM workers), marking non-owning back-references `weak` is still best practice whenever a natural parent-child or observer relationship exists:
- It keeps destruction **immediate and deterministic** (zero waiting for a cycle-collection pass).
- It avoids cycle-collector tracking overhead entirely.
- Plain Old Data (`POD`) objects and primitive arrays never enter the cycle collector.

```solix
package guide.arc_demo;

import solix.io.Console;

public class Node {
    public string label;
    public Node child_node;
    public weak Node parent_node;

    public Node(string node_label) {
        this.label = node_label;
    }

    ~Node() {
        Console::println("Reclaimed node: " + this.label);
    }
}

public class Main {
    public static int32 main() {
        Node root = new Node("root");
        Node child = new Node("child");
        root.child_node = child;
        child.parent_node = root;
        return 0; // Strong root -> child link and weak child -> root link break the cycle cleanly
    }
}
```

**Expected Output:**
```text
Reclaimed node: root
Reclaimed node: child
```

> [!NOTE]
> A `weak` field automatically becomes `null` if its target is reclaimed first, preventing dangling-pointer reads. See the [`weak` Modifier Spec](../spec/language/modifiers/weak.md) and [Cycle Collector Spec](../spec/runtime/memory/cycle_collector.md).

---

## Next & Further Reading
- Next Tutorial: [12. Attributes](12_attributes.md)
- Deep Reference: [Runtime Architecture](../architecture/runtime.md) · [ARC Memory Model](../spec/runtime/memory/arc.md) · [Cycle Collector](../spec/runtime/memory/cycle_collector.md)
