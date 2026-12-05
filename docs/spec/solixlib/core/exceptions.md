# `solix.core` — Exceptions

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/core/Exceptions.slx`](../../../../libraries/solixlib/src/core/Exceptions.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

The `Exceptions.slx` module in `package solix.core;` defines the root `Exception` class and 24 concrete standard exception subclasses used across the Solix Standard Library (`solixlib`) and user applications. Rather than encoding error conditions as untyped integer codes or bare strings, Solix models recoverable runtime, I/O, security, cryptographic, and process failures as strongly typed class instances that can be thrown, caught, inspected, and chained with `try`/`catch`/`finally` blocks.

Every exception class in this module is implemented entirely in pure Solix bytecode with zero `__native_solixlib` FFI backing. Under deterministic Automatic Reference Counting (ARC), `Exception` stores a `string message` value and an optional strong reference `Exception cause` pointing to an underlying inner exception. When an exception is caught and allowed to go out of scope, ARC deterministically decrements the reference count of the exception and recursively releases its `cause` chain, `target_path` `String` buffers, and any attached payloads without requiring a custom destructor.

> [!NOTE]
> Control-flow syntax for `try`, `catch`, `finally`, and `throw` is specified in the language layer, while [Error Handling Guide](../../../guide/08_error_handling.md) demonstrates idiomatic exception handling. For non-throwing typed error propagation without stack unwinding, use [`Result<T, E>`](result.md) or [`Optional<T>`](optional.md).

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `Exception.message` / `Exception.cause` | `string` / `Exception` | — | Public message text and optional causal inner exception. |
| `Exception(...)` (5 overloads) | `Exception` | — | Constructs root exception with optional `string`/`String` message and `Exception cause`. |
| `get_message()` / `get_cause()` / `to_string()` | `string` / `Exception` / `String` | — | Inspects message, inner cause, or boxed `String` representation. |
| `RuntimeException` & 15 runtime subclasses | `RuntimeException` | — | Standard recoverable runtime errors (`IllegalArgumentException`, `ArgumentNullException`, `ArgumentOutOfRangeException`, `IndexOutOfBoundsException`, `NullPointerException`, `InvalidOperationException`, `ArithmeticException`, `FormatException`, `NumberFormatException`, `InvalidCastException`, `UnsupportedOperationException`, `KeyNotFoundException`, `NoSuchElementException`, `TimeoutException`, `OutOfMemoryException`). |
| `IOException` / `FileNotFoundException` / `DirectoryNotFoundException` / `EndOfStreamException` | `IOException` | — | I/O exception hierarchy carrying optional `target_path` metadata on path subclasses. |
| `SecurityException` / `CryptoException` / `ProcessException` / `AssertionError` | `Exception` | — | Domain-specific security, cryptographic, subprocess, and assertion exceptions. |

## Root `Exception` Contract and Causal Chaining

`Exception` sits at the root of the `solix.core` exception hierarchy. It exposes two public fields—`public string message` and `public Exception cause`—alongside five overloaded constructors and three accessor methods. Constructors accepting a primitive `string` assign `this.message` directly, whereas constructors accepting a boxed [`String`](string.md) extract `message.data` when non-null or default to `""` when `message` is `null`.

```solix
public class Exception {
    public string message;
    public Exception cause;

    public Exception()
    public Exception(string message)
    public Exception(string message, Exception cause)
    public Exception(String message)
    public Exception(String message, Exception cause)

    public string get_message()
    public Exception get_cause()
    public String to_string()
}
```

Calling `get_message()` returns the raw `string` message stored on the instance, `get_cause()` returns the chained inner `Exception` (or `null` if none was supplied), and `to_string()` wraps `this.message` in a new [`String`](string.md) object. Because `cause` is a standard strong ARC reference, callers should only chain previously caught or newly constructed exceptions as causes; forming a cyclic `cause` graph would prevent immediate ARC deallocation until cycle collection runs.

## Unchecked `RuntimeException` Hierarchy

`RuntimeException` extends `Exception` directly and serves as the common base class for programming, contract-violation, arithmetic, parsing, and collection-lookup errors. It exposes the same five constructor overloads as `Exception`, defaulting its zero-argument constructor to an empty message `""`.

`IllegalArgumentException` extends `RuntimeException` to report invalid method arguments and adds a `public string parameter_name` field alongside seven constructors. In addition to the standard zero-argument (`"Illegal argument provided."`), single-message, and message-plus-cause overloads, it provides two-parameter overloads `(string parameter_name, string message)` and `(String parameter_name, String message)` so callers can identify which parameter failed validation. Three specialized argument exceptions inherit from `IllegalArgumentException`:

* `ArgumentNullException` reports unexpected `null` arguments, defaulting to `"Argument cannot be null."` and providing `()`, `(string parameter_name)`, `(string parameter_name, string message)`, and `(String parameter_name, String message)` constructors. Note that the single-argument `(string parameter_name)` overload forwards `parameter_name` to both `super(parameter_name)` and `this.parameter_name`.
* `ArgumentOutOfRangeException` reports arguments outside valid domain bounds, defaulting to `"Argument was out of the range of valid values."` and exposing the same four constructor overloads as `ArgumentNullException`.
* `NumberFormatException` reports malformed numeric strings during parsing (such as `String::to_int32` or `String::to_float64`), defaulting to `"Input string was not in a valid numeric format."` and exposing the five standard message/cause constructors.

Ten additional concrete classes extend `RuntimeException` directly:

* `IndexOutOfBoundsException` adds three diagnostic `int32` fields—`requested_index`, `lower_bound`, and `upper_bound`—initialized to `0` by its `()`, `(string message)`, and `(String message)` constructors, or populated explicitly via `(string message, int32 requested_index, int32 lower_bound, int32 upper_bound)` and `(String message, int32 requested_index, int32 lower_bound, int32 upper_bound)`.
* `NullPointerException`, `InvalidOperationException`, `ArithmeticException`, `FormatException`, `KeyNotFoundException`, `InvalidCastException`, `UnsupportedOperationException`, `NoSuchElementException`, `OutOfMemoryException`, and `AssertionError` each extend `RuntimeException` with the five standard constructors (`()`, `(string)`, `(String)`, `(string, Exception)`, `(String, Exception)`) and descriptive default messages.

> [!IMPORTANT]
> Collection implementations in `solix.collections` rely heavily on `RuntimeException` subclasses: indexed containers throw `IndexOutOfBoundsException`, exhausted iterators and empty navigable queries throw `NoSuchElementException`, missing map lookups throw `KeyNotFoundException`, and exceeding maximum container capacity (`1073741824` buckets or elements) throws `OutOfMemoryException`.

## I/O and Domain Exception Subclasses

`IOException` extends `Exception` directly to represent input/output failures and exposes the five standard message/cause constructors with a default message of `"I/O error occurred."`. Three specialized subclasses inherit from `IOException`:

* `FileNotFoundException` adds `public String target_path` (initialized to `new String("")` when omitted or `null`) and provides six constructors: `()`, `(string message)`, `(String message)`, `(string target_path, string message)`, `(String target_path, String message)`, and `(char[] target_path, string message)`.
* `DirectoryNotFoundException` also adds `public String target_path` and provides all six `FileNotFoundException` constructor shapes plus `(string message, Exception cause)` and `(String message, Exception cause)`, for eight constructors in total.
* `EndOfStreamException` provides the five standard message/cause constructors with the default message `"Attempted to read past the end of the stream."`.

Four further domain exception classes extend `Exception` directly: `TimeoutException` (`"The operation timed out."`), `SecurityException` (`"Security violation detected."`), `CryptoException` (`"Cryptographic operation failed."`), and `ProcessException`. `ProcessException` adds `public int32 process_exit_code`, which defaults to `-1` in its `()`, `(string message)`, and `(String message)` constructors and can be set explicitly via `(string message, int32 process_exit_code)` or `(String message, int32 process_exit_code)`.

## Usage Example

```solix
package examples.core.exceptions;

import solix.core.ArgumentNullException;
import solix.core.Exception;
import solix.core.IllegalArgumentException;
import solix.core.NumberFormatException;
import solix.core.String;
import solix.io.Console;

public class Main {
    public static int32 parse_positive_port(String port_text) {
        if (port_text == null) {
            throw new ArgumentNullException("port_text", "Port string must not be null.");
        }
        try {
            int32 parsed_port = port_text.to_int32();
            if (parsed_port <= 0 || parsed_port > 65535) {
                throw new IllegalArgumentException("port_text", "Port must be between 1 and 65535.");
            }
            return parsed_port;
        } catch (NumberFormatException parse_error) {
            throw new IllegalArgumentException("Invalid port syntax.", parse_error);
        }
    }

    public static int32 main() {
        try {
            int32 server_port = Main::parse_positive_port(new String("not_a_port"));
            Console::println(server_port);
        } catch (IllegalArgumentException validation_error) {
            Console::println("Validation failed: " + validation_error.get_message());
            Exception root_cause = validation_error.get_cause();
            if (root_cause != null) {
                Console::println("Caused by: " + root_cause.get_message());
            }
        }
        return 0;
    }
}
```

## References

### Uses / Redirects To
- [Core Index](README.md) — Parent `solix.core` package overview indexing `Exceptions.slx` alongside primitive, text, and wrapper types.
- [`String`](string.md) — Documents the `String` class wrapped by `Exception::to_string()` and accepted by `String`-based exception constructors.
- [`Optional`](optional.md) — Documents null-safe value wrapping as an alternative to throwing `NoSuchElementException`.
- [`Result`](result.md) — Documents typed error-value propagation as a non-throwing alternative to `Exception`.

### Used By / Referenced From
- [Core Index](README.md) — Lists `exceptions.md` as the normative specification for all 25 standard exception classes in `solix.core`.
- [`HashMap`](../collections/hash_map.md) — Throws `KeyNotFoundException` on missing `get` lookups and `OutOfMemoryException` when exceeding maximum bucket capacity.
- [`TreeMap`](../collections/tree_map.md) — Throws `KeyNotFoundException` on missing `get` lookups and `NoSuchElementException` on empty navigable key queries.
- [Error Handling Guide](../../../guide/08_error_handling.md) — Demonstrates `try`/`catch`/`finally` usage with `solix.core` exceptions.
