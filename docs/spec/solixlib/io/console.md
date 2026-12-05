# `solix.io` — Console

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/io/Console.slx`](../../../../libraries/solixlib/src/io/Console.slx), [`libraries/solixlib/src/system/Console.slx`](../../../../libraries/solixlib/src/system/Console.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

`Console` is the static terminal I/O utility class in `package solix.io;`, providing overloaded output methods (`print`, `println`, `printf`), colorized diagnostic logging (`error`, `warning`, `info`, `success`), synchronous standard-input readers and parsers (`read_line`, `read_char`, `input_int`, `input_double`, `input_bool`), and ANSI terminal control (`clear`, `flush`, `set_color`, `reset_color`, `set_cursor_position`, `set_title`). Because all members on `Console` are `public static`, callers invoke them directly via `Console::...` without instantiating an object.

To bridge Solix's ARC-managed string and array types to host standard streams (`stdout`, `stderr`, and `stdin`), `Console` wraps primitive `string` literals into `solix.core.String` instances, extracts their underlying `char[]` buffers via `.to_chars()`, and passes those ARC-managed character arrays across `private static native` calls into `__native_solixlib` ([`console_io.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/console_io.rs)). For `Console::read_line()`, the native side reads from `std::io::stdin()`, strips trailing `\n` and `\r` characters, allocates a new Solix `char[]` via `alloc_solix_chars`, and returns it to Solix to be wrapped in an ARC-managed `String`.

> [!NOTE]
> Formatting in `Console::printf` and numeric/boolean parsing in `Console::input_int`, `Console::input_double`, and `Console::input_bool` execute in pure Solix on top of `solix.core.String`, delegating only raw character output and line reading to [`Native Companion`](../packaging/native_companion.md).

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `Console::print(string \| String \| char[] \| int32 \| int64 \| float64 \| bool \| char \| IStringable)` | `void` | — | Writes a value to `stdout` without a trailing newline (`null` is ignored). |
| `Console::println()` / `println(string \| String \| char[] \| int32 \| int64 \| float64 \| bool \| char \| IStringable)` | `void` | — | Writes a value (or blank line) followed by a newline to `stdout`. |
| `Console::printf<args...>(string \| String format_template, args...)` | `void` | `R0015` (`[E0331]`) on malformed format | Formats variadic arguments via `String::format_array` and writes to `stdout`. |
| `Console::error(string \| String message)` | `void` | — | Writes an ANSI red `[ERROR]` line to `stderr`. |
| `Console::warning(string \| String message)` | `void` | — | Writes an ANSI yellow `[WARN]` line to `stderr`. |
| `Console::info(string \| String message)` | `void` | — | Writes an ANSI blue `[INFO]` line to `stdout`. |
| `Console::success(string \| String message)` | `void` | — | Writes an ANSI green `[SUCCESS]` line to `stdout`. |
| `Console::read_line()` | `String` | — | Reads one line from `stdin` with trailing `\r`/`\n` stripped. |
| `Console::read_char()` | `char` | — | Reads a single byte from `stdin` (or `(char)-1` on EOF/error). |
| `Console::input_int()` / `input_double()` / `input_bool()` | `int32` / `float64` / `bool` | `NumberFormatException` | Reads a trimmed line from `stdin` and parses it to the target primitive type. |
| `Console::clear()` / `flush()` | `void` | — | Clears the terminal (`\x1b[2J\x1b[H`) or flushes `stdout`. |
| `Console::set_color(ConsoleColor color)` / `reset_color()` | `void` | — | Applies an ANSI [`ConsoleColor`](enums.md) or resets terminal attributes (`\x1b[0m`). |
| `Console::set_cursor_position(int32 row, int32 col)` | `void` | — | Moves the terminal cursor and flushes `stdout`. |
| `Console::set_title(string \| String title_text)` | `void` | — | Emits an OSC terminal window title sequence and flushes `stdout`. |

## Output & Formatting (`print`, `println`, `printf`)

`Console::print` writes values to standard output without appending a trailing newline, while `Console::println` writes the same value followed by a newline via `Console::native_println()`. Both families distinguish between primitive `string` literals and heap-allocated `solix.core.String` objects, as well as `char[]` arrays, numeric primitives, booleans, single characters, and arbitrary `IStringable` implementations.

When `print(string text)` receives a non-null `string`, it wraps `text` in `new String(text)` and forwards `wrapped_text.to_chars()` to `native_print_string`; if `text` is `null`, it returns silently. `print(String text)` additionally verifies `text.data != null` before calling `text.to_chars()`. `print(char[] text)` passes the non-null character array directly to `native_print_string`. `print(int32 value)` widens the 32-bit integer to `int64` before calling `native_print_int`, while `print(int64 value)`, `print(float64 value)`, `print(bool value)`, and `print(char character)` invoke their corresponding native primitives directly. Finally, `print(IStringable item)` calls `item.to_string()` when `item != null` and forwards the resulting `String` if non-null.

```solix
public static void print(string text)
public static void print(String text)
public static void print(char[] text)
public static void print(int32 value)
public static void print(int64 value)
public static void print(float64 value)
public static void print(bool value)
public static void print(char character)
public static void print(IStringable item)

public static void println()
public static void println(string text)
public static void println(String text)
public static void println(char[] text)
public static void println(int32 value)
public static void println(int64 value)
public static void println(float64 value)
public static void println(bool value)
public static void println(char character)
public static void println(IStringable item)
```

For formatted output, `Console` provides two variadic generic `printf` overloads accepting either a `string` or `String` format template. The `string` overload wraps `format_template` into `new String(format_template)` (substituting `new String("")` if `null`) and delegates to the `String` overload. If `format_template` is `null` in the `String` overload, `printf` returns immediately without output; otherwise it allocates a `String[]` array of length `args.length`, converts each variadic argument with `String::from_any(args[argument_index])`, formats the result with `String::format_array(format_template, arguments_array)`, and prints the resulting string via `Console::print`.

```solix
public static void printf<args...>(string format_template, args...)
public static void printf<args...>(String format_template, args...)
```

## Colorized Diagnostic Helpers

`Console` exposes four semantic logging helpers, each overloaded for both `string` and `String`. Every overload ignores `null` inputs (and `message.data == null` for `String`) before invoking its `private static native` binding in `console_io.rs`. `error` and `warning` write to standard error (`eprintln!`), whereas `info` and `success` write to standard output (`println!`), each prefixed with an ANSI-colored tag.

```solix
public static void error(string message)
public static void error(String message)
public static void warning(string message)
public static void warning(String message)
public static void info(string message)
public static void info(String message)
public static void success(string message)
public static void success(String message)
```

Specifically, `error` emits `\x1b[31m[ERROR]\x1b[0m {text}` on `stderr`, `warning` emits `\x1b[33m[WARN]\x1b[0m {text}` on `stderr`, `info` emits `\x1b[34m[INFO]\x1b[0m {text}` on `stdout`, and `success` emits `\x1b[32m[SUCCESS]\x1b[0m {text}` on `stdout`.

## Standard Input & Parsing

`Console::read_line()` locks `std::io::stdin()` via `native_read_line()`, reads a single line, strips any trailing `\n` and `\r` line endings, and returns a newly allocated `String`. If `native_read_line()` returns `null`, `read_line()` returns an empty `new String("")`. `Console::read_char()` calls `native_read_char()`, which reads a single byte from `stdin` using `read_exact` and returns the byte value (or `-1` cast to `char` if EOF or an I/O error occurs).

The three typed input helpers—`input_int()`, `input_double()`, and `input_bool()`—build on `Console::read_line().trim()`. Both `input_int()` and `input_double()` throw `solix.core.NumberFormatException` when the trimmed line is empty, and otherwise parse via `to_int32()` or `to_float64()`. `input_bool()` normalizes the trimmed line with `.to_lower()`, returning `true` for `"true"` or `"1"`, `false` for `"false"` or `"0"`, and throwing `NumberFormatException` for any other input.

```solix
public static String read_line()
public static char read_char()
public static int32 input_int()
public static float64 input_double()
public static bool input_bool()
```

> [!WARNING]
> Because `input_int()`, `input_double()`, and `input_bool()` throw `NumberFormatException` on empty or malformed input, wrap interactive prompts in `try` / `catch (NumberFormatException ...)` blocks when reading untrusted user input.

## Terminal Control & `__native_solixlib` Bindings

The terminal control methods emit ANSI/OSC escape sequences and flush `stdout` through `console_io.rs`. `clear()` emits `\x1b[2J\x1b[H` and flushes `stdout`. `flush()` flushes `std::io::stdout()`. `set_color(ConsoleColor color)` casts the [`ConsoleColor`](enums.md) enum to `int32` and passes it to `native_set_color`, while `reset_color()` emits `\x1b[0m` and flushes `stdout`. `set_cursor_position(int32 row, int32 col)` forwards both coordinates to `native_set_cursor_position`, which adds `1` to each coordinate (`\x1b[{y_row};{x_column}H`, treating the first argument as column and second as row in `console_io.rs`) and flushes `stdout`. `set_title(string title_text)` and `set_title(String title_text)` emit the OSC title sequence `\x1b]0;{title_text}\x07` and flush `stdout`.

```solix
public static void clear()
public static void flush()
public static void set_color(ConsoleColor color)
public static void reset_color()
public static void set_cursor_position(int32 row, int32 col)
public static void set_title(string title_text)
public static void set_title(String title_text)
```

In `solixlib_native`, `console_io.rs` registers the 22 `private static native` methods declared in `Console.slx` (`native_print_string`, `native_print_int`, `native_print_double`, `native_print_bool`, `native_print_char`, `native_println`, `native_error_string`, `native_error_int`, `native_warning_string`, `native_warning_int`, `native_info_string`, `native_info_int`, `native_success_string`, `native_success_int`, `native_read_line`, `native_read_char`, `native_clear`, `native_flush`, `native_set_color`, `native_reset_color`, `native_set_cursor_position`, and `native_set_title`) using `register_symbol_variants` so the VM resolves them regardless of package-qualified symbol mangling.

## `solix.system.Console` Namespace Alias

For CLI ergonomics, [`libraries/solixlib/src/system/Console.slx`](../../../../libraries/solixlib/src/system/Console.slx) re-exports `solix.io.Console` into `package solix.system;` using a compile-time namespace alias:

```solix
package solix.system;

import solix.io.Console;

alias Console = solix::io::Console;
```

Importing `solix.system.Console` resolves directly to `solix.io.Console` during semantic binding, introducing zero duplicate bytecode classes or FFI symbol registrations. Callers invoking `set_color(...)` via `solix.system.Console` still pass [`ConsoleColor`](enums.md) values from `solix.io`.

## Usage Example

The following `GL-0011`-compliant example demonstrates formatted output, diagnostic logging, and exception-safe integer input using `Console`.

```solix
package app.demo;

import solix.core.NumberFormatException;
import solix.core.String;
import solix.io.Console;

public class Main {
    public static int32 main() {
        Console::set_title("Solix Console Demo");
        Console::info("Enter a positive integer:");

        try {
            int32 user_number = Console::input_int();
            Console::printf("Parsed value: {0}\n", user_number);
            Console::success("Input accepted.");
        } catch (NumberFormatException parse_error) {
            Console::error("Invalid integer entered.");
        }

        Console::flush();
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [`Io Index`](README.md) — Parent `solix.io` category overview and module directory.
- [`Enums`](enums.md) — Defines `ConsoleColor` accepted by `Console::set_color`.
- [`Native Companion`](../packaging/native_companion.md) — Explains the `__native_solixlib` (`solixlib_native`) FFI bridge implementing `console_io.rs`.
- [`Core String`](../core/string.md) — Documents `String::from_any`, `String::format_array`, and numeric parsing methods used by `Console`.
- [`Core Exceptions`](../core/exceptions.md) — Documents `NumberFormatException` thrown by `input_int`, `input_double`, and `input_bool`.

### Used By / Referenced From
- [`Io Index`](README.md) — Indexes `console.md` as the terminal I/O specification for `solix.io`.
- [`System Index`](../system/README.md) — Re-exports `solix.io.Console` as `solix.system.Console` via `alias Console = solix::io::Console;`.
- [`Hello World Guide`](../../../guide/03_hello_world.md) — Uses `Console::println` in introductory Solix examples.
