# 07. Memory Management & ARC

> [!TIP]
> Solix frees heap objects deterministically using Automatic Reference Counting (ARC) without stop-the-world garbage collection pauses. This tutorial walks through deterministic destructors (`~ClassName()`) and `weak` back-references for cyclic object graphs; for the full heap and reference-counting design, see [Runtime Architecture](../architecture/runtime.md).

## 1. Deterministic Ownership & `~ClassName()`

Every class instance in Solix is allocated on the managed heap and tracked by a strong reference count. When a local variable goes out of scope, is reassigned, or is popped during stack unwinding, the virtual machine decrements its reference count immediately. Once an object's strong count reaches zero, its destructor (`~ClassName()`) executes deterministically before the backing memory is reclaimed.

Because destructors are invoked automatically by the runtime rather than called directly by user code, Solix forbids access modifiers, `static`, and parameters on `~ClassName()`. In an inheritance hierarchy, subclass destructors automatically chain to their superclass destructor even on an early `return;` inside `~Derived()`. If you want the exact byte layout of object headers and reference-count transitions, read the [ARC Memory Model](../spec/runtime/memory/arc.md) and the [Destructor Specification](../spec/language/statements/declarations/destructor.md).

## 2. Breaking Reference Cycles with `weak`

Strong references keep an object alive for as long as at least one owner points to it. In parent-child trees, doubly linked lists, or observer graphs, two objects holding strong references to each other would never reach a zero count on scope exit.

Marking a back-reference field with `weak` instructs the compiler and VM not to increment the target's strong reference count when assigning to that field. In the example below, `root.child_node` holds a strong owning reference to `child`, while `child.parent_node` holds a `weak` non-owning back-reference to `root`, breaking what would otherwise be a strong parent-child cycle so both `Node` instances are reclaimed cleanly when `main` returns:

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
> A `weak` field automatically becomes `null` if the referenced object is reclaimed first, preventing dangling-pointer reads. See the [`weak` Modifier Specification](../spec/language/modifiers/weak.md) for zeroing semantics and cycle-breaking rules.

## Next & Further Reading
- Next Tutorial: [Error Handling](08_error_handling.md)
- Deep Reference: [Runtime Architecture](../architecture/runtime.md) · [ARC Memory Model](../spec/runtime/memory/arc.md) · [`weak` Modifier](../spec/language/modifiers/weak.md) · [Destructor Spec](../spec/language/statements/declarations/destructor.md)
