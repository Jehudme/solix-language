# `solix.core` — String Builder

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/core/StringBuilder.slx`](../../../../libraries/solixlib/src/core/StringBuilder.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

`StringBuilder` is the mutable character-buffer accumulator in `solix.core`, implementing `IStringable` for efficient, incremental text construction without the quadratic allocation cost of repeated [`String`](string.md) concatenation. Whenever loops or serializers assemble output from many fragments—such as `String::join`, `String::repeat`, `String::pad_left`, and `String::pad_right`—`StringBuilder` amortizes heap allocations by growing an internal `char[]` backing array exponentially.

Implemented in 100% pure Solix bytecode with zero native FFI calls, `StringBuilder` encapsulates two private fields: `private char[] buffer` and `private int32 count`. Under deterministic ARC, mutating methods (`append*`, `insert`, `delete_range`, `remove`, `replace`, `reverse`) modify the receiver's buffer in place and return `this` to enable fluent method chaining, while `clear()` resets `count` to `0` without reallocating or shrinking the existing `buffer`.

> [!IMPORTANT]
> `StringBuilder` enforces a hard maximum buffer capacity of `1073741824` (`2^30`) characters. Requests to grow beyond `1073741824` are clamped to `1073741824`, and `append*` or `insert` calls whose length would exceed `1073741824 - this.count` silently return `this` without modifying the buffer.

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `StringBuilder()` / `(int32)` / `(String)` / `(string)` | `StringBuilder` | — | Constructs a builder with default (`16`), custom capacity, or initial text. |
| `ensure_capacity(int32 minimum_capacity)` | `void` | — | Grows backing `char[]` capacity (clamped to `2^30`). |
| `length()` / `capacity()` / `clear()` | `int32` / `int32` / `void` | — | Queries character count or buffer capacity, or resets `length()` to `0`. |
| `append(String \| string \| char[])` / `append_char` / `append_int` / `append_long` / `append_double` / `append_bool` | `StringBuilder` | — | Appends text or formatted primitives in place and returns `this`. |
| `append_line()` / `append_line(String \| string)` | `StringBuilder` | — | Appends optional text followed by `'\n'` and returns `this`. |
| `insert(int32 index, String \| string text)` | `StringBuilder` | — | Inserts text at `index` (clamped/no-op if out of bounds or exceeding max capacity). |
| `delete_range(int32, int32)` / `remove(int32, int32)` | `StringBuilder` | — | Removes a character range in place and shifts remaining characters left. |
| `replace(char old_character, char new_character)` / `reverse()` | `StringBuilder` | — | Replaces matching characters or reverses buffer contents in place. |
| `char_at(int32 index)` / `set_char_at(int32 index, char character)` | `char` / `void` | `IndexOutOfBoundsException` | Reads or writes the character at `index`. |
| `to_chars()` / `to_string()` | `char[]` / `String` | — | Copies the active slice into a new `char[]` or immutable `String`. |

## Constructors and Capacity Management

`StringBuilder` provides four public constructors and explicit capacity controls:

```solix
public StringBuilder()
public StringBuilder(int32 initial_capacity)
public StringBuilder(String initial_text)
public StringBuilder(string initial_text)
public void ensure_capacity(int32 minimum_capacity)
public int32 length()
public int32 capacity()
public void clear()
```

The default constructor `StringBuilder()` allocates a 16-element `char[]` buffer with `count = 0`. `StringBuilder(int32 initial_capacity)` clamps any `initial_capacity < 16` up to `16`. The text constructors `StringBuilder(String initial_text)` and `StringBuilder(string initial_text)` allocate `initial_length * 2` characters when `initial_length > 16` (or `16` otherwise) and copy `initial_text` into the buffer if non-null.

`ensure_capacity(int32 minimum_capacity)` ignores non-positive requests (`minimum_capacity <= 0`), clamps `minimum_capacity` to `1073741824`, and—if `minimum_capacity > this.buffer.length`—allocates a new `char[]` of `this.buffer.length * 2` (or `minimum_capacity` if doubling is insufficient or overflows) before copying the active `count` characters. `length()` returns `this.count`, `capacity()` returns `this.buffer.length`, and `clear()` sets `this.count = 0` to reuse the allocated buffer.

## Appending Values and Lines

All `append*` methods mutate the buffer in place and return `StringBuilder` (`this`) for fluent chaining:

```solix
public StringBuilder append(String text)
public StringBuilder append(string text)
public StringBuilder append(char[] characters)
public StringBuilder append_char(char character)
public StringBuilder append_int(int32 value)
public StringBuilder append_long(int64 value)
public StringBuilder append_double(float64 value)
public StringBuilder append_bool(bool value)
public StringBuilder append_line(String text)
public StringBuilder append_line(string text)
public StringBuilder append_line()
```

`append(String)`, `append(string)`, and `append(char[])` safely no-op and return `this` if the input is `null`, empty, or would cause `this.count` to exceed `1073741824`. `append_char` similarly no-ops if `this.count >= 1073741824`. The primitive helpers `append_int`, `append_long`, `append_double`, and `append_bool` format their values by delegating to `String::from_int32`, `String::from_int64`, `String::from_float64`, and `String::from_bool` respectively before appending. The `append_line` overloads append the optional text followed by a single `'\n'` character.

## In-Place Editing, Indexing, and Materialization

Beyond appending, `StringBuilder` supports in-place insertion, deletion, character replacement, reversal, random-access character inspection, and finalization:

```solix
public StringBuilder insert(int32 index, String text)
public StringBuilder insert(int32 index, string text)
public StringBuilder delete_range(int32 start_index, int32 length_to_remove)
public StringBuilder remove(int32 start_index, int32 length_to_remove)
public StringBuilder replace(char old_character, char new_character)
public StringBuilder reverse()
public char char_at(int32 index)
public void set_char_at(int32 index, char character)
public char[] to_chars()
public String to_string()
```

`insert(index, text)` clamps out-of-range indices (`index < 0 || index > this.count`) to `this.count` (appending at the end) rather than throwing, and no-ops if `text` is `null`, empty, or exceeds the `1073741824` capacity limit; valid insertions shift existing tail characters right and copy `text` into the gap. `delete_range(start_index, length_to_remove)`—and its alias `remove(start_index, length_to_remove)`—no-ops if `start_index < 0`, `length_to_remove <= 0`, or `start_index >= this.count`, and clamps `length_to_remove` to `this.count - start_index` if the range extends past the end.

`replace(old_character, new_character)` scans `0..this.count` and substitutes every matching `char` in place. `reverse()` swaps characters symmetrically across `0..this.count` in place. Unlike `insert` and `delete_range`, `char_at(index)` and `set_char_at(index, character)` validate bounds strictly and throw [`IndexOutOfBoundsException`](exceptions.md) when `index < 0 || index >= this.count`. Finally, `to_chars()` allocates an exact-size `char[this.count]` copy, and `to_string()` (implementing `IStringable`) materializes `new String(this.to_chars())`.

## Usage Example

```solix
package examples.core.stringbuilder;

import solix.core.String;
import solix.core.StringBuilder;
import solix.io.Console;

public class Main {
    public static int32 main() {
        StringBuilder builder = new StringBuilder(64);
        builder.append("Items: ")
            .append_int(3)
            .append(" | Active=")
            .append_bool(true)
            .append_line();

        builder.insert(0, "[LOG] ");
        builder.replace('|', ';');

        String output = builder.to_string();
        Console::println(output);
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Core Index](README.md) — Parent `solix.core` package overview and type directory.
- [`string`](string.md) — Materialized output type returned by `to_string()` and provider of `String::from_*` primitive formatters.
- [`interfaces`](interfaces.md) — Defines `IStringable` implemented by `StringBuilder`.
- [`exceptions`](exceptions.md) — Defines `IndexOutOfBoundsException` thrown by `char_at` and `set_char_at`.

### Used By / Referenced From
- [Core Index](README.md) — Indexes `string_builder.md` as the mutable text accumulator specification.
- [`string`](string.md) — Uses `StringBuilder` internally for `repeat`, `pad_left`, `pad_right`, and `join`.
