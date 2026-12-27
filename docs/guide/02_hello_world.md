# 02. Hello World Project

> [!TIP]
> Follow these steps to create, check, build, run, and test your first Solix package. See [Language Architecture](../architecture/language.md) for formal grammar details.

Solix organizes code into packages described by a `manifest.yaml` file rather than loose top-level scripts. Walking through a minimal Hello World project introduces the standard layout, source structure, and build-run-test cycle.

## Step 1: Scaffold the Project

Generate a new package directory with `solix new` and enter it:

```bash
solix new hello_solix
cd hello_solix
```

Useful scaffolding flags include:
- `--lib` — generate a reusable library instead of an executable
- `--native rust|c|cpp` — include a native companion bridge under `natives/` (or `--no-native` to skip)
- `--no-std` — omit the default `solix` standard library dependency
- `-d`, `--deps <pkg@ver>` — add initial dependencies (repeatable)
- `--main <sym>` / `--test <sym>` — override default `Main::main` / `TestRunner::test` entrypoints
- `--ci` — generate a `.github/workflows/release.yml` release workflow
- `--name`, `--version`, `--description`, `--license`, `--author`, `--force`

You can also use the explicit subcommands `solix new package <path>` and `solix new native <name>`. See the [New Command Spec](../spec/toolchain/commands/new.md) for all scaffolding options.

Official packages such as [`solix-standart`](https://github.com/Jehudme/solix-standart) and [`solix-raylib`](https://github.com/Jehudme/solix-raylib) are declared inside each profile's `dependencies:` table in `manifest.yaml`:

```yaml
configuration:
  name: hello_solix
  version: "0.1.0"
  description: "My first Solix app"
  license: Apache-2.0

profiles:
  release:
    entrypoint: Main::main
    optimization_level: 3
    sources:
      - src
    platforms:
      - universal
    dependencies:
      solix:
        version: "4.0.2"
        profile: release
        github: "Jehudme/solix-standart"
```

## Step 2: Edit `src/main.slx`

Open `src/main.slx` and replace its contents with:

```solix
package hello_solix;

import solix.io.Console;

public class Main {
    public static int32 main() {
        Console::println("Hello from Solix!");
        return 0;
    }
}
```

Every Solix file begins with a `package` declaration matching its namespace, followed by `import` statements. Program execution starts in `Main::main()`, which returns an `int32` exit code (`0` indicates success). Notice that `Console::println(...)` uses `::` because `println` is a static method, whereas `.` is reserved for instance members.

## Step 3: Check & Build

Run `solix check` to type-check without emitting bytecode, then `solix build` to produce a `.slxp` package under `build/release/`:

```bash
solix check
solix build
```

## Step 4: Run

Execute the compiled project directly with `solix run`:

```bash
solix run
```

**Expected Output:**
```text
Hello from Solix!
```

## Step 5: Add a First Unit Test

Create `tests/test_hello.slx` with a zero-argument function whose name starts with `test_` and run `solix test`:

```solix
package hello_solix.tests;

public class HelloTests {
    public static void test_basic_math() {
        assert(2 + 2 == 4, "expected 2 + 2 to equal 4");
    }
}
```

```bash
solix test
```

See [14. Testing](14_testing.md) for using `@Test` suites and `Assert::*` from `solix-test`.

---

## Next & Further Reading
- Next Tutorial: [03. CLI Overview](03_cli_overview.md)
- Related Guides: [04. Projects, Packages & Manifest](04_projects_and_manifest.md) · [14. Testing](14_testing.md)
- Deep Reference: [Language Architecture](../architecture/language.md) · [New Command Spec](../spec/toolchain/commands/new.md)
