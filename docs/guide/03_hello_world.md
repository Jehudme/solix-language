# 03. Step-by-Step Hello World Project

> [!TIP]
> Follow these four steps to create, build, and execute your first Solix package. See [Language Architecture](../architecture/language.md) for grammar details.

## Step 1: Scaffold the Project

```bash
solix new hello_solix
cd hello_solix
```

This generates `manifest.yaml` and `src/main.slx`.

## Step 2: Edit `src/main.slx`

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

## Step 3: Check & Build

```bash
solix check
solix build
```

## Step 4: Run

```bash
solix run package build/release/hello_solix.slxp
```

Expected output:
```text
Hello from Solix!
```

---

## Next & Further Reading
- Next Tutorial: [Variables & Types](04_variables_and_types.md)
- Deep Reference: [CLI Overview](02_cli_overview.md) · [Language Architecture](../architecture/language.md) · [Solixlib Console Spec](../spec/solixlib/io/console.md)
