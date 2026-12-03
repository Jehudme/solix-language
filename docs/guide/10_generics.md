# 10. Generics

> [!TIP]
> Parameterize classes, interfaces, type aliases, and methods cleanly with `<TypeParam>`. The compiler monomorphizes every concrete instantiation at compile time. See [Generic Spec](../spec/language/statements/declarations/generic.md) and [Monomorphizer Spec](../spec/compilation/pipeline/optimizer/monomorphizer.md).

## Showcase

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
    public static int32 main() {
        Pair<string, int32> score_entry = new Pair<string, int32>("Ada", 100);
        List<int32> numbers = new List<int32>();
        numbers.add(score_entry.second);
        Console::println(score_entry.first + ": " + numbers.get(0));
        return 0;
    }
}
```

---

## Next & Further Reading
- Next Tutorial: [Native Extensions in Rust](11_native_rust.md)
- Deep Reference: [Generic Spec](../spec/language/statements/declarations/generic.md) · [Monomorphizer Spec](../spec/compilation/pipeline/optimizer/monomorphizer.md) · [Solixlib Collections](../spec/solixlib/collections/README.md)
