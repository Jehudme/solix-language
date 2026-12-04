# `solix.system` — System Console

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/system/Console.slx`](../../../../libraries/solixlib/src/system/Console.slx) |
| **Last Verified** | `2026-12-03` |

## Summary

`solix.system.Console` is a compile-time namespace alias declared in [`libraries/solixlib/src/system/Console.slx`](../../../../libraries/solixlib/src/system/Console.slx) that re-exports [`solix.io.Console`](../io/console.md) into `package solix.system;`. Its sole purpose is developer ergonomics: programs that already import `solix.system.*` or `solix.system.Console` gain direct access to standard output, standard error, standard input, and ANSI terminal controls without needing a separate `solix.io.Console` import.

Unlike [`Environment`](environment.md) or [`Process`](process.md), `solix.system.Console` defines no methods, fields, or `native` bindings of its own. All terminal operations—including `print`, `println`, variadic `printf`, colorized `error`/`warning`/`info`/`success` logging, `read_line`, `read_char`, typed `input_*` parsers, and ANSI cursor/color controls—live canonically on [`solix.io.Console`](../io/console.md), which delegates host stream I/O to `console_io.rs` in [`Native Companion`](../packaging/native_companion.md).

> [!NOTE]
> Because `Console.slx` contains only `alias Console = solix::io::Console;`, resolving `solix.system.Console` introduces zero duplicate bytecode classes and zero duplicate FFI symbol registrations. Consult [`solix.io.Console`](../io/console.md) for the complete normative API signature list and ANSI/stdin behavior.

## Namespace Alias Contract

[`Console.slx`](../../../../libraries/solixlib/src/system/Console.slx) consists of a package declaration, an import of `solix.io.Console`, and a single `alias` statement binding `Console` in `solix.system` to `solix::io::Console`:

```solix
package solix.system;

import solix.io.Console;

alias Console = solix::io::Console;
```

During semantic binding, references to `solix.system.Console` resolve directly to the `solix.io.Console` class symbol. Static calls such as `Console::println(...)` or `Console::read_line()` invoke the exact same bytecode methods and `console_io.rs` native hooks regardless of whether the caller imported `solix.system.Console` or `solix.io.Console`.

## Relationship to `solix.io.Console`

Splitting the canonical implementation into `solix.io` while aliasing it into `solix.system` keeps all stream and terminal I/O contracts unified under `solix.io` alongside [`ConsoleColor`](../io/enums.md) and [`IStream`](../io/stream_interface.md), while preserving intuitive system-namespace access for CLI tools that primarily import `solix.system` types such as [`Environment`](environment.md), [`Process`](process.md), and [`Vm`](vm.md). Callers using `solix.system.Console::set_color(...)` still pass [`ConsoleColor`](../io/enums.md) values from `solix.io`.

## Usage Example

The following `GL-0011`-compliant program imports `Console` from `solix.system` alongside `Environment` and writes formatted host metadata to standard output:

```solix
package system_console_demo;

import solix.core.String;
import solix.system.Console;
import solix.system.Environment;

public class Main {
    public static int32 main() {
        String platform_name = Environment::os_name();
        Console::info("Running on platform: " + platform_name);
        Console::println("Working directory: " + Environment::get_current_directory());
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [System Index](README.md) — Parent category overview for `solix.system`.
- [Console (`solix.io`)](../io/console.md) — Canonical specification for all `Console::print`, `println`, `printf`, logging, stdin, and ANSI control methods.
- [I/O Enums (`ConsoleColor`)](../io/enums.md) — Defines `ConsoleColor` accepted by `Console::set_color`.
- [Native Companion](../packaging/native_companion.md) — Documents `console_io.rs` backing `solix.io.Console` native calls.

### Used By / Referenced From
- [System Index](README.md) — Indexes `system_console` as the `solix.system.Console` namespace alias.
- [Solixlib Architecture](../../../architecture/solixlib.md) — Notes that `solix.system.Console` aliases `solix::io::Console`.
