# 03. Step-by-Step Hello World Project

> [!TIP]
> Follow these four steps to create, build, and execute your first Solix package. See [Language Architecture](../architecture/language.md) for grammar details.

Solix organizes code into packages described by a `manifest.yaml` file rather than loose top-level scripts. Walking through a minimal Hello World project introduces the standard project layout, source structure, and build-and-run cycle.

## Step 1: Scaffold the Project

Start by generating a new package directory with `solix new` and entering it:

```bash
solix new hello_solix
cd hello_solix
```

This creates `manifest.yaml` (your package name, version, dependencies, and build targets) alongside a starter `src/main.slx` file. See the [New Command Spec](../spec/toolchain/commands/new.md) for scaffolding options.

To add official packages such as the [Solix Standard Library](https://github.com/Jehudme/solix-standart) or [Solix Raylib](https://github.com/Jehudme/solix-raylib), declare `github:` dependencies in `manifest.yaml`:

```yaml
dependencies:
  solix:
    github: Jehudme/solix-standart
    tag: v4.0.0
  raylib:
    github: Jehudme/solix-raylib
    tag: v6.3.0
```

## Step 2: Edit `src/main.slx`

Open `src/main.slx` and replace its contents with the following program:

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

Every Solix file begins with a `package` declaration matching its namespace, followed by any `import` statements. Program execution starts in `Main::main()`, which returns an `int32` exit code (`0` indicates success). Notice that `Console::println(...)` uses `::` rather than `.` because `println` is a static method on `Console`, whereas `.` is reserved for instance members.

> [!NOTE]
> For a complete overview of package declarations and imports, see [Language Architecture](../architecture/language.md).

## Step 3: Check & Build

Before building a distributable package, run `solix check` to type-check your source files without emitting bytecode. Once it passes cleanly, run `solix build` to compile the project into a `.slxp` package under `build/release/`:

```bash
solix check
solix build
```

## Step 4: Run

Execute your project directly with `solix run`, which locates the compiled package and invokes `Main::main()` (pass `package <path>` when running a specific `.slxp` artifact):

```bash
solix run
```

**Expected Output:**
```text
Hello from Solix!
```

## Optional: Editor Support

For autocomplete, diagnostics, and debugging while editing `src/main.slx`, install the Solix VS Code extension (powered by `solix lsp` and `solix dap`):

```bash
solix install --vscode
```

---

## Next & Further Reading
- Next Tutorial: [CLI Overview](02_cli_overview.md) · [Variables & Types](04_variables_and_types.md)
- Day-1 Workflows: [Projects & `manifest.yaml`](projects_and_manifest.md) · [Testing with `solix test`](testing.md)
- Deep Reference: [Language Architecture](../architecture/language.md)
