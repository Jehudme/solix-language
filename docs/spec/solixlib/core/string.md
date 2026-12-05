# `solix.core` — String

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/core/String.slx`](../../../../libraries/solixlib/src/core/String.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

The `String` class in `solix.core` provides an immutable, object-oriented UTF-8 text wrapper around the built-in primitive `string` value, implementing all five core behavioral interfaces: `IStringable`, `IHashable`, `IEquatable<String>`, `IComparable<String>`, and `ICloneable<String>`. While primitive `string` literals suffice for lightweight constants, `String` supplies the full suite of slicing, searching, trimming, padding, splitting, numeric parsing, UTF-8 byte transcoding, and `std::format`-style template interpolation needed across application code and standard library APIs.

Under deterministic Automatic Reference Counting (ARC), every `String` instance is a heap-allocated reference object whose single public field `public string data` holds the underlying immutable character sequence. Transformation methods such as `to_upper()`, `trim()`, `replace()`, and `operator+` never mutate the receiver in place; instead, they return a new `String` instance (or `this` when no change is required, such as `repeat(1)` or `replace` with `null` arguments), allowing safe sharing across threads and collections without defensive copying.

`String` uses a hybrid execution model. Structural operations like `length()`, `char_at()`, `substring()`, `slice()`, `trim()`, `starts_with()`, `ends_with()`, `split()`, `hash_code()`, `equals()`, and `compare_to()` run in pure Solix bytecode, delegating multi-segment concatenation in `repeat()`, `pad_left()`, `pad_right()`, and `join()` to [`StringBuilder`](string_builder.md). Operations requiring Unicode-aware case folding, fast substring search, numeric formatting/parsing, UTF-8 byte conversion, and template formatting delegate via `private static native` into `__native_solixlib` ([`string_prim.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/string_prim.rs)).

> [!NOTE]
> Formatting errors in `String::format` and `String::format_array` raise native runtime errors tagged with `[E0331]`. See [Standard Library Error Codes](../errors/stdlib_errors.md) for the normative `E0330`–`E0334` catalog and [Native Companion (`__native_solixlib`)](../packaging/native_companion.md) for the FFI registration boundary.

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `data` | `string` | — | Underlying immutable primitive character sequence. |
| `String(...)` (10 overloads) | `String` | `ArgumentNullException`, `IndexOutOfBoundsException` (`char[], offset, count`) | Constructs a `String` from empty, `string`, `String`, `char[]`, slice, or primitive. |
| `length()` / `is_empty()` / `is_blank()` | `int32` / `bool` | — | Queries length, emptiness, or whitespace-only status. |
| `char_at(int32 index)` | `char` | `IndexOutOfBoundsException` | Returns the character at `index`. |
| `substring(int32)` / `substring(int32, int32)` | `String` | `IndexOutOfBoundsException` | Extracts a strictly bounds-checked substring. |
| `slice(int32 start_index, int32 end_index)` | `String` | — | Extracts a clamped substring (returns `""` if `start_index >= end_index`). |
| `to_upper()` / `to_lower()` / `trim()` / `trim_start()` / `trim_end()` | `String` | — | Returns Unicode case-folded or ASCII-whitespace-trimmed text. |
| `starts_with` / `ends_with` / `contains` | `bool` | — | Checks prefix, suffix, or substring presence (`false` on `null`). |
| `index_of` / `last_index_of` / `count` | `int32` | — | Locates first/last match (`-1` if absent) or counts non-overlapping occurrences. |
| `replace` / `replace_first` / `repeat` / `pad_left` / `pad_right` / `reverse` | `String` | — | Produces transformed immutable strings without mutating `this`. |
| `split(char delimiter)` / `lines()` | `String[]` | — | Splits text on `delimiter` or `'\n'` (always returns at least 1 segment). |
| `String::join(String, String[])` | `String` | — | Joins non-null array segments with an optional delimiter. |
| `String::format<args...>(...)` / `format_array(...)` | `String` | `R0015` (`[E0331]`) on malformed format | Interpolates `std::format`-style `{...}` placeholders via `string_prim.rs`. |
| `String::from_int32` / `from_int64` / `from_float64` / `from_bool` / `from_any<T>` | `String` | — | Static primitive and generic conversion factories. |
| `to_int32()` / `to_int64()` / `to_float64()` / `String::parse_int` / `parse_double` | `int32` / `int64` / `float64` | `NumberFormatException` | Parses trimmed numeric text into signed integer or floating-point values. |
| `to_bool()` / `String::parse_bool(String)` | `bool` | — | Returns `true` for `"true"`, `"True"`, or `"1"`; `false` otherwise. |
| `to_chars()` / `to_utf8_bytes()` | `char[]` / `int8[]` | — | Exports character buffer or UTF-8 encoded bytes. |
| `String::from_utf8_bytes(int8[])` / `(int8[], int32, int32)` | `String` | `IndexOutOfBoundsException` (slice overload) | Decodes UTF-8 bytes lossily (invalid sequences become U+FFFD). |
| `hash_code()` / `equals(String)` / `compare_to(String)` / `clone()` / `to_string()` | `int32` / `bool` / `int32` / `String` / `String` | — | Implements `IHashable`, `IEquatable<String>`, `IComparable<String>`, `ICloneable<String>`, and `IStringable`. |
| `operator+` / `==` / `!=` / `<` / `<=` / `>` / `>=` | `String` / `bool` | — | Concatenation (`String`/`string`) and null-safe lexicographical comparisons. |

## Constructors and Public State

`String` exposes ten overloaded constructors covering empty initialization, copying, character arrays, and primitive-to-text conversion, storing the resulting primitive string in `public string data`:

```solix
public String()
public String(string text)
public String(String other)
public String(char[] characters)
public String(char[] characters, int32 offset, int32 count)
public String(int32 value)
public String(int64 value)
public String(float64 value)
public String(bool value)
public String(char character)
```

The default constructor `String()` initializes `data` to `""`. Both `String(string text)` and `String(String other)` treat `null` inputs (including a non-null `other` whose `data` is `null`) as `""` rather than throwing. `String(char[] characters)` returns `""` if `characters` is `null` or empty, otherwise converting via `native_chars_to_string`. By contrast, the sub-slice constructor `String(char[] characters, int32 offset, int32 count)` validates its arguments strictly: passing `null` for `characters` throws [`ArgumentNullException`](exceptions.md), and negative `offset`/`count` or out-of-range slices (`offset > characters.length` or `count > characters.length - offset`) throw [`IndexOutOfBoundsException`](exceptions.md). The primitive constructors convert `int32`, `int64`, `float64` (formatted with a default precision of `6` decimal places via `native_from_double`), `bool` (`"true"` or `"false"`), and `char` into `String` instances.

## Inspection, Slicing, and Case/Whitespace Operations

Basic inspection and character access operate directly on `this.data`:

```solix
public int32 length()
public bool is_empty()
public bool is_blank()
public char char_at(int32 index)
public String substring(int32 start_index)
public String substring(int32 start_index, int32 count)
public String slice(int32 start_index, int32 end_index)
public String to_upper()
public String to_lower()
public String trim()
public String trim_start()
public String trim_end()
```

`length()` returns `this.data.length`, `is_empty()` returns `true` when length is `0`, and `is_blank()` returns `true` when the string is empty or every character satisfies `Primitives::is_whitespace` (`' '`, `'\t'`, `'\n'`, `'\r'`). `char_at(index)` throws `IndexOutOfBoundsException` if `index < 0 || index >= this.data.length`.

`substring` and `slice` differ intentionally in their bounds behavior. `substring(start_index)` delegates to `substring(start_index, this.data.length - start_index)`, and `substring(start_index, count)` throws `IndexOutOfBoundsException` if `start_index < 0`, `count < 0`, `start_index > this.data.length`, or `count > this.data.length - start_index`. Conversely, `slice(start_index, end_index)` clamps `start_index < 0` to `0` and `end_index > this.data.length` to `this.data.length`, returning `new String("")` whenever `start_index >= end_index` without throwing.

`to_upper()` and `to_lower()` delegate to Rust's `str::to_uppercase` and `str::to_lowercase` via `native_to_upper` and `native_to_lower`. `trim()`, `trim_start()`, and `trim_end()` strip leading and/or trailing characters matching [`Primitives::is_whitespace`](primitives.md) and return the resulting slice.

## Searching, Transformation, and Splitting

Prefix, suffix, containment, and index-search methods accept both `String` and primitive `string` (plus `char` for single-character searches):

```solix
public bool starts_with(String prefix)
public bool starts_with(string prefix)
public bool ends_with(String suffix)
public bool ends_with(string suffix)
public bool contains(String needle)
public bool contains(string needle)
public int32 index_of(String needle)
public int32 index_of(string needle)
public int32 index_of(String needle, int32 start_index)
public int32 index_of(string needle, int32 start_index)
public int32 index_of(char needle)
public int32 index_of(char needle, int32 start_index)
public int32 last_index_of(char needle)
public int32 last_index_of(String needle)
public int32 last_index_of(string needle)
public int32 count(String needle)
```

All `starts_with`, `ends_with`, `contains`, `index_of`, and `last_index_of` overloads return `false` or `-1` safely when given a `null` argument. When `needle` is empty (`""`), `native_index_of` returns `start_index` if `start_index <= haystack.len()` (and `-1` if `start_index > haystack.len()`). `count(String needle)` counts non-overlapping occurrences, returning `0` if `needle` is `null`, empty, or the receiver is empty.

Transformation and splitting methods produce new `String` or `String[]` values:

```solix
public String replace(String old_token, String new_token)
public String replace(string old_token, string new_token)
public String replace_first(String old_token, String new_token)
public String repeat(int32 repetitions)
public String pad_left(int32 total_width, char pad_char)
public String pad_right(int32 total_width, char pad_char)
public String reverse()
public String[] split(char delimiter)
public String[] lines()
```

`replace` returns `this` if either token is `null`; if `old_token` is empty, `native_replace` returns the original string unchanged. `replace_first` returns `this` if `old_token` or `new_token` is `null`, `old_token` is empty, or `old_token` is not found. `repeat(repetitions)` returns `""` for `repetitions <= 0`, `this` for `repetitions == 1`, and uses `StringBuilder` otherwise. `pad_left` and `pad_right` return `this` when `this.data.length >= total_width`. `reverse()` returns `this` for length `<= 1` and reverses character order otherwise. `split(char delimiter)` always returns at least one element (a single `""` element for an empty string, and preserving empty segments around adjacent or trailing delimiters), and `lines()` delegates to `this.split('\n')`.

## Static Formatting, Parsing, and UTF-8 Transcoding

`String` provides static factories, variadic template formatting, numeric/boolean parsing, and UTF-8 byte-array conversions:

```solix
public static String join(String delimiter, String[] elements)
public static String format_array(String format_string, String[] arguments)
public static String format<args...>(string format_string, args... arguments)
public static String format<args...>(String format_string, args... arguments)
public static String from_int32(int32 value)
public static String from_int64(int64 value)
public static String from_float64(float64 value)
public static String from_bool(bool value)
public static String from_any<T>(T value)
public int32 to_int32()
public int64 to_int64()
public float64 to_float64()
public bool to_bool()
public static int32 parse_int(String text)
public static float64 parse_double(String text)
public static bool parse_bool(String text)
public char[] to_chars()
public int8[] to_utf8_bytes()
public static String from_utf8_bytes(int8[] raw_bytes)
public static String from_utf8_bytes(int8[] raw_bytes, int32 offset, int32 count)
```

`join` returns `""` when `elements` is `null` or empty, and skips `null` elements or a `null` delimiter without throwing. `from_any<T>(T value)` returns `"null"` when `value == null` and `new String("" + value)` otherwise.

The variadic `format` overloads pack their variadic `args...` tuple into a `String[]` via `String::from_any` and forward to `format_array`, which invokes `native_format` in `string_prim.rs`. The native formatter implements `C++ std::format`-style placeholders: `{}` for sequential arguments, `{0}` for explicit zero-based indices, `{{` and `}}` for literal braces, and `{[index]:[fill][align][sign][#][0][width][.precision][type]}` for specifiers. Supported alignment characters are `<`, `>`, and `^`; signs are `+`, `-`, and `' '`; `#` enables alternate radix prefixes (`0x`, `0X`, `0b`, `0o`); `0` enables zero padding; and supported type characters are `d`, `i`, `x`, `X`, `b`, `o`, `f`, `F`, `e`, `E`, and `s`. Missing argument indices resolve to `""`.

> [!WARNING]
> Malformed placeholders in `String::format` or `String::format_array`—such as an unclosed `{`, an unescaped `}`, a non-numeric argument index, an unsupported type specifier character, or trailing characters inside `{...}`—trigger a native error prefixed with `[E0331]`.

For parsing, `parse_int` and `parse_double` (along with instance methods `to_int32()`, `to_int64()`, and `to_float64()`) trim leading/trailing whitespace in Rust and throw [`NumberFormatException`](exceptions.md) on `null` input, unparseable text, or (for `parse_int` / `to_int32()`) values outside `[-2147483648, 2147483647]`. `parse_bool` (and `to_bool()`) never throws; it returns `true` only for `"true"`, `"True"`, or `"1"`, and `false` for all other inputs including `null`.

For raw encoding interop, `to_chars()` returns `char[]`, `to_utf8_bytes()` returns `int8[]`, and `from_utf8_bytes` decodes `int8[]` using lossy UTF-8 decoding (`String::from_utf8_lossy` in Rust, replacing invalid byte sequences with U+FFFD). The three-argument `from_utf8_bytes(raw_bytes, offset, count)` returns `""` when `raw_bytes` is `null` or `count <= 0`, and throws `IndexOutOfBoundsException` if `offset < 0`, `offset > raw_bytes.length`, or `count > raw_bytes.length - offset`.

## Interface Implementations and Operator Overloads

`String` implements all five [`solix.core` interfaces](interfaces.md) and defines eight operator overloads for concatenation and lexicographical comparison:

```solix
public int32 hash_code()
public bool equals(String other)
public int32 compare_to(String other)
public String clone()
public String to_string()

public String operator+(String other)
public String operator+(string other)
public bool operator==(String other)
public bool operator!=(String other)
public bool operator<(String other)
public bool operator<=(String other)
public bool operator>(String other)
public bool operator>=(String other)
```

`hash_code()` computes a polynomial rolling hash (`hash * 31 + char_code`), `equals(String other)` compares `this.data == other.data` (returning `false` for `null`), `compare_to(String other)` performs lexicographical UTF-16/code-unit comparison (returning `1` when `other == null`), `clone()` returns `new String(this.data)`, and `to_string()` returns `this`.

Concatenating `null` via `operator+` returns `this` unchanged. Equality operators (`==`, `!=`) treat `null` safely (`== null` returns `false`, `!= null` returns `true`), and relational operators (`<`, `<=`, `>`, `>=`) delegate directly to `this.compare_to(other)`.

## Usage Example

```solix
package examples.core.strings;

import solix.core.NumberFormatException;
import solix.core.String;
import solix.io.Console;

public class Main {
    public static int32 main() {
        String raw_header = new String("  solix-core:42  ");
        String trimmed_header = raw_header.trim();
        String[] parts = trimmed_header.split(':');

        String label = parts[0].to_upper();
        int32 version_number = 0;
        try {
            version_number = parts[1].to_int32();
        } catch (NumberFormatException parse_error) {
            Console::println("Invalid number: " + parse_error.get_message());
            return 1;
        }

        String formatted_line = String::format("Module={0:<12} Build={1:#06x}", label, version_number);
        Console::println(formatted_line);
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Core Index](README.md) — Parent `solix.core` package overview and type directory.
- [`primitives`](primitives.md) — Supplies `Primitives::is_whitespace` used by `is_blank` and `trim*`.
- [`string_builder`](string_builder.md) — Used internally by `repeat`, `pad_left`, `pad_right`, and `join`.
- [`interfaces`](interfaces.md) — Defines `IStringable`, `IHashable`, `IEquatable<T>`, `IComparable<T>`, and `ICloneable<T>` implemented by `String`.
- [`exceptions`](exceptions.md) — Defines `ArgumentNullException`, `IndexOutOfBoundsException`, and `NumberFormatException` thrown by `String`.
- [Standard Library Error Codes](../errors/stdlib_errors.md) — Documents diagnostic `[E0331]` emitted by `String::format` and `String::format_array`.
- [Native Companion (`__native_solixlib`)](../packaging/native_companion.md) — Documents the Rust `cdylib` FFI boundary implementing `String::native_*`.

### Used By / Referenced From
- [Core Index](README.md) — Indexes `string.md` as the primary immutable text specification.
- [`string_builder`](string_builder.md) — Produces `String` instances via `to_string()` and delegates primitive formatting to `String::from_*`.
- [`exceptions`](exceptions.md) — Uses `String` for `to_string()` and path/message constructor overloads.
