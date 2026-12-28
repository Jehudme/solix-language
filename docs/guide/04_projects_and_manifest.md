# 04. Projects, Packages & Manifest

> [!TIP]
> Organize multi-file Solix projects with `package` namespaces, visibility modifiers, and a strict YAML 1.2 `manifest.yaml`. For the complete schema and validation errors (`E0401`–`E0406`), see [Project Config Spec](../spec/compilation/project_config/README.md).

## 1. Standard Project Layout

A Solix project groups sources under `src/`, unit tests under `tests/`, and build configuration in `manifest.yaml` alongside the generated `solix.lock` lockfile:

```text
my_app/
├── manifest.yaml
├── solix.lock
├── src/
│   ├── main.slx
│   └── math/
│       └── vectors.slx
└── tests/
    └── test_vectors.slx
```

Every `.slx` file starts with a `package` declaration matching its namespace, and imports symbols from other namespaces with `import` (specific symbols, wildcards `import pkg.*;`, or aliases `import pkg.LongName as ShortName;`):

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

Use visibility modifiers to separate internal helpers from your public API surface:

| Modifier | Who Can Access |
| :--- | :--- |
| `public` | Any package importing the type |
| `protected` | The declaring class and its subclasses |
| `internal` | Files within the same project package |
| `private` | Only the declaring class |

See the [Modifiers Index](../spec/language/modifiers/README.md) for the complete pairwise modifier rules.

## 3. Canonical `manifest.yaml` & Build Profiles

`manifest.yaml` uses strict validation (unknown root keys fail with `E0404`, and `profiles.release` is required or fails with `E0403`). Use top-level `vars:` with YAML anchors (`&`) and aliases (`*`) to share common lists across `debug`, `release`, and `test` profiles:

```yaml
vars:
  sources: &sources
    - src
  dependencies: &dependencies
    solix:
      version: "4.0.2"
      profile: release
      github: "Jehudme/solix-standart"

configuration:
  name: my_app
  version: "0.1.0"
  description: "Sample Solix project"
  license: Apache-2.0
  authors: []

profiles:
  release:
    entrypoint: my_app.Main::main
    kind: executable
    optimization_level: 3
    inline_threshold: 16
    debug_symbols: false
    strip_dead_code: true
    sources: *sources
    platforms:
      - universal
    dependencies: *dependencies

  debug:
    entrypoint: my_app.Main::main
    optimization_level: 0
    debug_symbols: true
    flags:
      - DEBUG
    log_level: debug
    sources: *sources
    platforms:
      - host
    dependencies: *dependencies

  test:
    optimization_level: 0
    strip_dead_code: false
    sources:
      - src
      - tests
    platforms:
      - host
    dependencies: *dependencies
```

Other supported profile keys include `opt_level` (alias for `optimization_level`), `static`, `embed_ast`, `emit_disassembly`, `jit_mode`, `verify_checksum`, `log_file` (alias `log_output`), `log_format` (`text` or `json`), `deny_warnings`, `pre_compile`, `post_compile`, `natives` (`path`, `profile`, `platforms`, `flags`, `strategy`, `docker`, `docker_image`), `dynamic_libraries`, and `libraries`. Solix also automatically injects `__<PROFILE>_PROFILE` into each profile's active flags.

Each entry under `dependencies:` accepts `version`, `profile` (default `"release"`), `visibility` (`"private"` default or `"public"`), and either `github:` or `path:` (mutually exclusive). Top-level manifest keys also include `manifest_version` (defaults to `1`; invalid values raise `E0406`), `supported_platforms:`, `dynamic_libraries:`, `native_library_checksums:`, and custom `x-*` vendor keys. Solix searches `manifest.yaml`, `manifest.yml`, and legacy `manifest.toml` in priority order.

> [!IMPORTANT]
> The deprecated `inherits:` key inside profiles is rejected with `E0402`; use YAML anchors (`&`) and aliases (`*`) under `vars:` instead. `configuration.entrypoint` is legacy - prefer `profiles.<name>.entrypoint`.

Build or run a specific profile with `--profile`:

```bash
solix build --profile debug
solix build --profile release
solix run --profile debug
```

---

## Next & Further Reading
- Next Tutorial: [05. Variables & Types](05_variables_and_types.md)
- Deep Reference: [Manifest Schema](../spec/compilation/project_config/manifest_schema.md) · [Build Profiles](../spec/compilation/project_config/profiles.md) · [`solix build` Spec](../spec/toolchain/commands/build.md)
