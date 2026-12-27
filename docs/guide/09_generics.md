# 09. Generics

> [!TIP]
> Parameterize classes, interfaces, type aliases, attributes, and methods with `<TypeParam>` to write reusable, strongly typed abstractions with zero runtime boxing overhead. See the [Generic Spec](../spec/language/statements/declarations/generic.md) and [Monomorphizer Spec](../spec/compilation/pipeline/optimizer/monomorphizer.md).

## 1. Monomorphization & Generic Reuse

Rather than erasing type arguments to a universal base object, Solix monomorphizes every concrete instantiation (such as `Pair<string, int32>` or `List<int32>`) at compile time. Each specialization preserves full static type checking, gets its own `static` fields, and avoids unnecessary boxing.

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

**Expected Output:**
```text
Ada: 100
```

## 2. Type Constraints (`:`) & Built-in Marker Bounds

Restrict generic parameters using `:` followed by a base class, interface, or one of the built-in prelude marker classes:

| Marker Bound | Allows |
| :--- | :--- |
| `PrimitiveNumber` | Signed/unsigned integers and floating-point primitives |
| `PrimitiveArray` | Any array type (`ItemType[]`) |
| `PrimitiveNumberArray` | Arrays of primitive numbers (`int32[]`, `float64[]`, etc.) |
| `Attribute` | Custom attribute subclasses (used by `@Requires<T>` and `@ConflictsWith<T>`) |

```solix
package guide.generic_bounds;

import solix.io.Console;

public class NumericBox<ValueType : PrimitiveNumber> {
    public ValueType value;

    public NumericBox(ValueType initial_value) {
        this.value = initial_value;
    }
}

public class Main {
    public static int32 main() {
        NumericBox<int32> boxed_count = new NumericBox<int32>(42);
        Console::println("value=" + boxed_count.value);
        return 0;
    }
}
```

**Expected Output:**
```text
value=42
```

## 3. Generic Interfaces, Multiple Bounds, Variadic Packs & Deduction

- Interfaces and classes can implement generic contracts (`public class MyItem implements IComparable<MyItem>`).
- Multiple intersection bounds use `+`: `<ValueType : IComparable<ValueType> + IStringable>`.
- Variadic generic parameter packs are supported with `<Types...>`.
- Top-level `alias` declarations can simplify deeply nested generics: `alias StringLists = HashMap<string, List<string>>;`.
- Generic type arguments can be deduced automatically on generic **methods** and generic **`@Attribute` annotations** (see [12. Attributes](12_attributes.md)). Generic class constructors (`new Pair<string, int32>(...)`) require explicit type arguments.

---

## Next & Further Reading
- Next Tutorial: [10. Error Handling](10_error_handling.md)
- Deep Reference: [Generic Spec](../spec/language/statements/declarations/generic.md) · [Monomorphizer Spec](../spec/compilation/pipeline/optimizer/monomorphizer.md)
