# 13. Standard Library Essentials

> [!TIP]
> The Solix standard library lives in [`solix-standart`](https://github.com/Jehudme/solix-standart) and is declared per profile in `manifest.yaml`. This guide tours the core modules and everyday types.

## 1. Adding `solix-standart`

Declare the `solix` dependency inside your profile's `dependencies:` table:

```yaml
profiles:
  release:
    dependencies:
      solix:
        version: "4.0.2"
        profile: release
        github: "Jehudme/solix-standart"
```

## 2. Collections, Strings, `Optional` & `Result`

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

Key core types:
- **Primitive `string` vs boxed `solix.core.String`:** `string` is a lightweight immutable UTF-8 value; `solix.core.String` wraps it when an API requires a class instance (e.g. `LinkedList<String>`). `string` and `char[]` convert automatically.
- **`solix.core.StringBuilder`:** efficient mutable buffer for building strings inside loops (avoids warning `W0300`).
- **`Optional<ValueType>`:** represents a value that may be absent without returning `null`.
- **`Result<OkType, ErrType>`:** models recoverable success/failure values without throwing exceptions.

## 3. Module Overview

| Package | Highlights |
| :--- | :--- |
| `solix.core` | `String`, `StringBuilder`, `Optional`, `Result`, exceptions, `Thread`, `ThreadState`, `ThreadPriority`, `Atomic`, `Mutex`, `ReadLock`, `WriteLock`, `ConditionVariable`, `LockPoisonedException`, `LockStateException` |
| `solix.collections` | `List`, `LinkedList`, `Deque`, `Queue`, `PriorityQueue`, `CircularBuffer`, `HashMap`, `HashSet`, `BitSet` |
| `solix.io` | `Console`, `Path`, `Directory`, `File`, `FileStream`, readers/writers |
| `solix.json` | `JsonValue` DOM parsing, JSON pointer access, builders, serialization |
| `solix.math` | Math functions, constants, `Random` |
| `solix.net` | `TcpStream`, `UdpSocket`, `HttpClient` |
| `solix.sync` | `Channel<T>`, `ThreadPool`, `Semaphore`, `Barrier`, `Once`, `OnceLock<T>` |
| `solix.time` | `Duration`, `Instant`, `DateTime`, `Stopwatch` |
| `solix.system` | `Environment`, `Process`, VM metrics |
| `solix.crypto` / `solix.compress` | Hashing, digests, and compression utilities |

> [!NOTE]
> Always check exact method signatures for your pinned `solix-standart` version in the [`solix-standart` repository](https://github.com/Jehudme/solix-standart).

---

## Next & Further Reading
- Next Tutorial: [14. Testing](14_testing.md)
- Related Guides: [05. Variables & Types](05_variables_and_types.md) · [09. Generics](09_generics.md) · [16. Multithreading & Concurrency](16_multithreading.md)
