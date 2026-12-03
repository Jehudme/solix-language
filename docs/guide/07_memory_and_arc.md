# 07. Memory Management & ARC

> [!TIP]
> Solix frees objects deterministically using Automatic Reference Counting (`~ClassName()`) without stop-the-world GC pauses, paired with `weak` fields to break cyclic graphs. See [Runtime Architecture](../architecture/runtime.md) and [ARC Spec](../spec/runtime/memory/arc.md).

## Deterministic Ownership & `weak` Back-References

```solix
package guide.arc_demo;

import solix.io.Console;

public class Node {
    public string label;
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
        child.parent_node = root;
        return 0; // child and root destructors run deterministically on scope exit
    }
}
```

---

## Next & Further Reading
- Next Tutorial: [Error Handling](08_error_handling.md)
- Deep Reference: [Runtime Architecture](../architecture/runtime.md) · [ARC Memory Model](../spec/runtime/memory/arc.md) · [`weak` Modifier](../spec/language/modifiers/weak.md) · [Destructor Spec](../spec/language/statements/declarations/destructor.md)
