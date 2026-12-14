# 10. Generics

> [!TIP]
> Parameterize classes, interfaces, type aliases, and methods with `<TypeParam>` to write reusable, strongly typed abstractions without runtime boxing overhead. For formal constraint rules and compile-time instantiation details, see the [Generic Specification](../spec/language/statements/declarations/generic.md) and [Monomorphizer Specification](../spec/compilation/pipeline/optimizer/monomorphizer.md).

## 1. Type-Safe Reuse via Monomorphization

Generic declarations in Solix accept one or more descriptive type parameters inside angle brackets, such as `Pair<FirstType, SecondType>`. Rather than erasing type arguments to a universal base object at runtime, the Solix compiler monomorphizes every concrete instantiation (such as `Pair<string, int32>` or `List<int32>`) during compilation.

Monomorphization preserves static type checking across fields, constructors, and method returns while emitting specialized bytecode without extra boxing allocations. By convention, Solix uses descriptive multi-character names like `FirstType`, `SecondType`, and `ItemType` instead of single-letter placeholders so generic signatures remain self-documenting.

## 2. Showcase: Generic Class, Generic Method & `List<int32>`

The example below defines a generic `Pair<FirstType, SecondType>` container, a generic static method `pick_first<ItemType>(...)`, and combines both with `solix.collections.List<int32>` from the standard library:

```solix
package guide.generics;

import solix.collections.List;
import solix.io.Console;

public class Pair<FirstType, SecondType> {
    public FirstType first;
    public SecondType second;

    public Pair(FirstType first_val, SecondType second_val) {
        this.first = first_val;
        this.second = second_val;
    }
}

public class Main {
    public static ItemType pick_first<ItemType>(ItemType primary_val, ItemType fallback_val) {
        return primary_val;
    }

    public static int32 main() {
        Pair<string, int32> score_entry = new Pair<string, int32>("Ada", 100);
        int32 selected_score = Main::pick_first<int32>(score_entry.second, 0);
        List<int32> numbers = new List<int32>();
        numbers.add(selected_score);
        Console::println(score_entry.first + ": " + numbers.get(0));
        return 0;
    }
}
```

> [!NOTE]
> Standard generic containers (`List<ElementType>`, `Map<KeyType, ValueType>`, `Set<ElementType>`) are documented in [Solixlib Collections](../spec/solixlib/collections/README.md). Generic classes also support `static` fields (stored per monomorphized specialization without inflating instance layouts) and `override` virtual methods inherited from non-generic or generic base classes.

## Next & Further Reading
- Next Tutorial: [Native Extensions in Rust](11_native_rust.md)
- Deep Reference: [Generic Spec](../spec/language/statements/declarations/generic.md) · [Monomorphizer Spec](../spec/compilation/pipeline/optimizer/monomorphizer.md) · [Solixlib Collections](../spec/solixlib/collections/README.md)
