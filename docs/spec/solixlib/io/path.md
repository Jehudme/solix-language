# `solix.io` — Path

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/io/Path.slx`](../../../../libraries/solixlib/src/io/Path.slx) |
| **Last Verified** | `2026-12-03` |

## Summary

`Path` is a dual-purpose path abstraction in `package solix.io;` that serves both as an ARC-managed, immutable-style object (`public class Path implements IStringable, IEquatable<Path>`) supporting `/` operator composition and as a collection of static (`::`) path-manipulation utilities. It provides cross-platform segment combining, parent/filename/stem/extension extraction, `.` and `..` component normalization, temporary directory discovery, and `res://` resource URI helpers.

Internally, each `Path` instance stores a private `solix.core.String` field (`raw_value`), delegating heavy path parsing and OS-aware checks to nine `private static native` bindings in [`fs_path.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/fs_path.rs). On the Rust side, `fs_path.rs` uses `std::path::Path` for component parsing and normalizes output separators to forward slashes (`/`), returning newly allocated `char[]` buffers via `alloc_solix_chars` that Solix wraps back into ARC-managed `String` or `Path` objects.

> [!NOTE]
> `Path::is_resource_path` and `Path::to_resource_path` execute in pure Solix without native calls, whereas `Path::combine`, `normalize`, `get_directory_name`, `get_file_name`, `get_extension`, `get_file_name_without_extension`, `is_absolute`, `get_temp_path`, and `DIRECTORY_SEPARATOR` delegate to [`Native Companion`](../packaging/native_companion.md).

## Static Fields & Constructors

`Path` exposes a single public static field, `Path::DIRECTORY_SEPARATOR`, initialized at class load time via `Path::native_get_separator()` to the host platform's `std::path::MAIN_SEPARATOR` (`'/'` on POSIX systems, `'\\'` on Windows).

Four overloaded constructors allow callers to create a `Path` from an empty path, a primitive `string`, a `solix.core.String`, or a `char[]` array. In every constructor, passing `null` safely initializes `raw_value` to an empty `new String("")` rather than throwing.

```solix
public static char DIRECTORY_SEPARATOR = Path::native_get_separator();

public Path()
public Path(string path_string)
public Path(String path_object)
public Path(char[] characters)
```

## Instance Methods & Overloaded Operators

Instance methods on `Path` inspect or transform the underlying `raw_value` without mutating the receiver. `value()` and `to_string()` (satisfying `IStringable`) both return the internal `String`. `is_empty()` delegates to `raw_value.is_empty()`. `parent()` returns `new Path(Path::get_directory_name(this.raw_value))`, and `filename()` returns `new Path(Path::get_file_name(this.raw_value))`. `extension()` returns `Path::get_extension(this.raw_value)` (which includes the leading dot, such as `".slx"`, or `""` when no extension is present), and `filename_without_extension()` returns `Path::get_file_name_without_extension(this.raw_value)`. `is_absolute_path()`, `is_resource()`, and `normalized()` delegate to `Path::is_absolute`, `Path::is_resource_path`, and `Path::normalize`, respectively.

```solix
public String value()
public String to_string()
public bool is_empty()
public Path parent()
public Path filename()
public String extension()
public String filename_without_extension()
public bool is_absolute_path()
public bool is_resource()
public Path normalized()
public bool equals(Path other_path)
```

For ergonomics, `Path` overloads the `/` operator for `Path`, `String`, and `string` right-hand operands, delegating to `Path::combine` and returning `this` unchanged if the right-hand operand is `null`. Value equality is provided by `operator==`, `operator!=`, and `equals(Path other_path)` (implementing `IEquatable<Path>`), comparing `raw_value` strings for exact equality and returning `false` (`true` for `!=`) when `other_path` is `null`.

```solix
public Path operator/(Path other_path)
public Path operator/(String other_string)
public Path operator/(string other_str)
public bool operator==(Path other_path)
public bool operator!=(Path other_path)
```

## Static Path Utilities & `res://` Helpers

`Path::join<args...>(args...)` is a variadic generic static method that returns `new Path("")` when called with zero arguments, or converts the first argument via `String::from_any` and folds each subsequent argument through `operator/`. `Path::combine` joins two path segments via `std::path::Path::join` and replaces backslashes with `/` (treating `null` arguments as empty strings).

`get_directory_name`, `get_file_name`, `get_extension`, and `get_file_name_without_extension` return `new String("")` on `null` input and otherwise extract the corresponding `std::path::Path` component (`parent()`, `file_name()`, `extension()` prefixed with `"."`, and `file_stem()`). `is_absolute` returns `false` on `null` and otherwise checks `std::path::Path::is_absolute()`. `get_temp_path()` returns `std::env::temp_dir()` with backslashes normalized to `/`. `normalize` iterates `input_path.components()`, omitting `Component::CurDir` (`.`), popping the previous component on `Component::ParentDir` (`..`), and joining remaining components with `/`.

Finally, `is_resource_path(String target_path)` returns `true` if `target_path` starts with `"res://"`, and `to_resource_path(String relative_path)` ensures a `"res://"` prefix is present (returning `"res://"` if `relative_path` is `null`).

```solix
public static Path join<args...>(args...)
public static String combine(String first_path, String second_path)
public static String combine(string first_path, string second_path)
public static String get_directory_name(String target_path)
public static String get_file_name(String target_path)
public static String get_extension(String target_path)
public static String get_file_name_without_extension(String target_path)
public static bool is_absolute(String target_path)
public static String get_temp_path()
public static String normalize(String target_path)
public static bool is_resource_path(String target_path)
public static String to_resource_path(String relative_path)
```

> [!TIP]
> Prefer `Path::normalize` or `.normalized()` before comparing user-supplied relative paths with `==`, because `Path::equals` performs an exact string comparison on `raw_value` without collapsing `.` or `..` segments.

## Usage Example

The following `GL-0011`-compliant example constructs paths using `Path::join`, the `/` operator, normalization, and component inspection.

```solix
package app.demo;

import solix.core.String;
import solix.io.Console;
import solix.io.Path;

public class Main {
    public static int32 main() {
        Path base_dir = new Path("/var/app");
        Path config_path = (base_dir / "config" / ".." / "settings.json").normalized();
        Path joined_path = Path::join("assets", "textures", "logo.png");

        Console::printf("Config: {0}\n", config_path.to_string());
        Console::printf("Stem: {0}, Ext: {1}\n",
            config_path.filename_without_extension(),
            config_path.extension());
        Console::printf("Resource URI: {0}\n", Path::to_resource_path(joined_path.value()));
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [`Io Index`](README.md) — Parent `solix.io` category overview and module directory.
- [`Resource`](resource.md) — Resolves `res://` URIs tested by `Path::is_resource_path` and constructed by `Path::to_resource_path`.
- [`File`](file.md) — Consumes path strings produced by `Path` for file I/O operations.
- [`Directory`](directory.md) — Consumes path strings produced by `Path` for directory traversal and creation.
- [`Native Companion`](../packaging/native_companion.md) — Explains the `__native_solixlib` (`solixlib_native`) FFI bridge implementing `fs_path.rs`.

### Used By / Referenced From
- [`Io Index`](README.md) — Indexes `path.md` as the path manipulation specification for `solix.io`.
- [`Directory`](directory.md) — Uses `Path` for composing child directory paths in examples and workflows.
