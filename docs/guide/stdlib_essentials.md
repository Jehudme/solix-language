# Standard Library (`solix-standart`) Essentials

> [!TIP]
> The Solix standard library lives in the standalone [`solix-standart`](https://github.com/Jehudme/solix-standart) repository and is added via `manifest.yaml`. This guide tours the everyday types you will reach for first.

## 1. Adding `solix-standart`

Declare the `solix` dependency in `manifest.yaml`:

```yaml
dependencies:
  solix:
    github: Jehudme/solix-standart
    tag: v4.0.2
```

## 2. Collections (`List`, `HashMap`, `HashSet`)

Use generic collections from `solix.collections` for dynamic arrays, key-value lookups, and unique sets:

```solix
package guide.stdlib;

import solix.collections.HashMap;
import solix.collections.HashSet;
import solix.collections.List;
import solix.io.Console;

public class Main {
    public static int32 main() {
        List<string> items = new List<string>();
        items.add("alpha");
        items.add("beta");

        HashMap<string, int32> scores = new HashMap<string, int32>();
        scores.put("Ada", 95);

        HashSet<int32> unique_ids = new HashSet<int32>();
        unique_ids.add(10);
        unique_ids.add(10);

        Console::println("items=" + items.size() + " ada=" + scores.get("Ada") + " ids=" + unique_ids.size());
        return 0;
    }
}
```

**Expected Output:**
```text
items=2 ada=95 ids=1
```

## 3. `string` vs Boxed `solix.core.String`, `Optional` & `Result`

- Primitive `string` values are lightweight immutable UTF-8 strings suitable for literals, concatenation (`+`), and method calls.
- `solix.core.String` provides the boxed class wrapper when working with APIs that expect a class reference.
- `Optional<ValueType>` represents a value that may be absent without returning `null`.
- `Result<OkType, ErrType>` models recoverable success/failure values cleanly without throwing exceptions.

## 4. File I/O & JSON

- **`solix.io.File`**: read and write UTF-8 text or raw byte buffers (`File::read_to_string`, `File::write_string`).
- **`solix.json.JsonValue`**: parse and serialize structured JSON payloads with typed accessors (`as_object()`, `as_array()`, `as_string()`, `as_int()`).

> [!NOTE]
> Always check the exact API signatures for your pinned `solix-standart` tag in the [`solix-standart` repository](https://github.com/Jehudme/solix-standart).

## Next & Further Reading
- Next Guide: [Packaging & Local Dependencies](packaging_and_deps.md)
- Deep Reference: [Variables & Types](04_variables_and_types.md) · [Generics](10_generics.md)
