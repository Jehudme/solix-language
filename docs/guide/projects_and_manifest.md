# Projects, Packages & `manifest.yaml`

> [!TIP]
> Organize multi-file Solix projects with `package` namespaces, explicit visibility modifiers, and `manifest.yaml` build profiles. For the complete manifest schema, see [Project Config Spec](../spec/compilation/project_config/README.md).

## 1. Standard Project Layout

A Solix project groups sources under `src/`, unit tests under `tests/`, and configuration in `manifest.yaml`:

```text
my_app/
├── manifest.yaml
├── src/
│   ├── main.slx
│   └── math/
│       └── vectors.slx
└── tests/
    └── test_vectors.slx
```

Every `.slx` file starts with a `package` declaration matching its logical namespace. Other files import classes or types from that namespace using `import`:

```solix
// src/math/vectors.slx
package my_app.math;

public class Vec2 {
    public int32 coord_x;
    public int32 coord_y;

    public Vec2(int32 initial_x, int32 initial_y) {
        this.coord_x = initial_x;
        this.coord_y = initial_y;
    }

    public int32 dot(Vec2 other) {
        return this.coord_x * other.coord_x + this.coord_y * other.coord_y;
    }
}
```

```solix,fragment
// src/main.slx
package my_app;

import my_app.math.Vec2;
import solix.io.Console;

public class Main {
    public static int32 main() {
        Vec2 left_vec = new Vec2(3, 4);
        Vec2 right_vec = new Vec2(2, 5);
        Console::println("dot=" + left_vec.dot(right_vec));
        return 0;
    }
}
```

**Expected Output:**
```text
dot=26
```

## 2. Visibility Modifiers

Use visibility modifiers to keep internal helpers out of your public API surface:

| Modifier | Who Can Access |
| :--- | :--- |
| `public` | Any package importing the type |
| `protected` | The declaring class and its subclasses |
| `internal` | Files within the same project package |
| `private` | Only the declaring class |

See the [Modifiers Index](../spec/language/modifiers/README.md) for the complete pairwise modifier matrix.

## 3. Configuring `manifest.yaml` & Profiles

`manifest.yaml` declares package metadata, dependencies, and build profiles (`debug`, `release`, `test`):

```yaml
manifest_version: "1.0"
package:
  name: my_app
  version: 0.1.0
  entrypoint: my_app.Main::main

dependencies:
  solix:
    github: Jehudme/solix-standart
    tag: v4.0.2

profiles:
  debug:
    optimization: none
    debug_info: true
  release:
    optimization: aggressive
  test:
    sources:
      - src/
      - tests/
```

Build or run a specific profile with the shorthand flags:

```bash
solix build --debug
solix build --release
solix run --debug
```

## Next & Further Reading
- Next Guide: [Testing with `solix test`](testing.md)
- Deep Reference: [Project Config Spec](../spec/compilation/project_config/README.md) · [`solix build` Spec](../spec/toolchain/commands/build.md)
