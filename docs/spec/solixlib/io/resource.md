# `solix.io` — Resource

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/io/Resource.slx`](../../../../libraries/solixlib/src/io/Resource.slx) |
| **Last Verified** | `2026-12-03` |

## Summary

The `Resource` class in `package solix.io;` provides a static-only asset loading interface for reading bundled or workspace-local resource files without hardcoding host filesystem paths. Applications use `Resource` to locate the active resource root directory, resolve virtual asset paths, check whether an asset exists, and load UTF-8 text or line-split collections into memory. Because `Resource` exposes only `static` methods and holds no mutable instance state, callers do not allocate `Resource` objects or manage destructors; every returned [`String`](../core/string.md) and [`List<String>`](../collections/list.md) is managed by Solix's deterministic Automatic Reference Counting ([ARC](../../runtime/memory/arc.md)) heap.

Internally, `Resource` bridges pure Solix wrapper logic with the `__native_solixlib` (`solixlib_native`) Rust runtime library via four `private static native` declarations backed by [`fs_path.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/fs_path.rs). Before crossing the FFI boundary, `Resource` normalizes incoming paths by stripping any leading `mount://` scheme prefix and converting `String` values to `char[]` buffers. Inside `solixlib_native`, the resolver inspects the `res://` virtual scheme against the active resource root (`SOLIX_RESOURCE_ROOT` or `./resources`), while unprefixed paths are resolved directly against the host working directory.

> [!NOTE]
> **Package & Implementation Boundary:** `package solix.io;` declares `public class Resource`, which delegates host filesystem queries and UTF-8 reads to `solixlib_native` (`resource_native_*` functions in `fs_path.rs`). See [Native Companion](../packaging/native_companion.md) for the `__native_solixlib` FFI marshaling contract and [Resource Staging](../../compilation/bundling/resource_staging.md) for how `res://` assets are packaged into `.slxp` / `.slxpac` containers.

## Virtual Path Resolution (`res://` vs `mount://`)

Solix programs encounter two virtual URI schemes when addressing packaged assets: `res://` and `mount://`. Understanding how `Resource` and [`File`](file.md) handle each prefix is essential for writing code that works both in loose workspace directories and inside packaged `.slxpac` archive containers.

When a caller passes a `mount://` path to `Resource::get_path`, `Resource::exists`, `Resource::read_all_text`, or `Resource::read_all_lines`, the private helper `Resource::strip_mount_prefix` checks whether the path starts with `"mount://"` and removes those 8 characters before forwarding the remainder to the native layer. Unlike [`File::resolve_mount_path`](file.md), `Resource` does not rewrite `mount://` into `res://` or `./resources/`; once `"mount://"` is stripped, the remaining relative path is passed directly to `resolve_target_path` in `fs_path.rs`.

Inside `fs_path.rs`, `resolve_target_path` checks exclusively for the `"res://"` prefix. If the path begins with `"res://"`, the native resolver trims any leading `/` or `\` characters and joins the remainder onto `get_resource_root()`. The resource root itself is determined by checking the `SOLIX_RESOURCE_ROOT` environment variable first (when set and non-empty), and otherwise falling back to `<current_working_directory>/resources`. If the path does not begin with `"res://"`, `resolve_target_path` constructs a `PathBuf` directly from the string relative to the current working directory. In both cases, `get_resource_directory()` and `get_path(...)` normalize Windows backslashes (`\`) to forward slashes (`/`) before returning the resulting `String`.

> [!IMPORTANT]
> Write operations targeting `mount://` paths inside an `.slxpac` archive container are forbidden and raise `IOException` with diagnostic `[E0330]` in [`File`](file.md). `Resource` itself exposes read-only operations and does not permit mutating packaged assets. See [Stdlib Errors](../errors/stdlib_errors.md) for the full `E0330`–`E0334` diagnostic catalog.

## Static API & Behavioral Contracts

All public members of `Resource` are `static` methods overloaded across primitive `string` and boxed [`String`](../core/string.md) parameters. Primitive `string` overloads convert `null` inputs into an empty `new String("")` before delegating to the corresponding `String` overload, ensuring uniform null-handling behavior across call sites.

### `get_resource_directory`

```solix
public static String get_resource_directory()
```

Returns the active resource root directory as a forward-slash-normalized `String` by invoking `Resource::native_get_resource_root()`. When `SOLIX_RESOURCE_ROOT` is configured in the process environment, this method returns that directory; otherwise it returns `<cwd>/resources`.

### `get_path`

```solix
public static String get_path(string relative_path)
public static String get_path(String relative_path)
```

Resolves `relative_path` to a normalized host path `String`. After stripping any `mount://` prefix, if the cleaned `String` or its underlying `data` is `null`, `get_path` returns `Resource::get_resource_directory()`. Otherwise, it delegates to `Resource::native_get_path(clean_path.to_chars())`, which resolves `res://` paths against the resource root and other paths against the working directory, normalizing all separators to `/`.

### `exists`

```solix
public static bool exists(string relative_path)
public static bool exists(String relative_path)
```

Checks whether the resolved target path points to an existing regular file on disk (`Path::is_file()` in `fs_path.rs`). After stripping any `mount://` prefix, if `clean_path` or `clean_path.data` is `null`, `exists` returns `false` immediately without invoking native code. Directories return `false` because `resource_native_exists` tests `target.is_file()`.

### `read_all_text`

```solix
public static String read_all_text(string relative_path)
public static String read_all_text(String relative_path)
```

Reads the entire UTF-8 contents of the resolved resource file into a `String`. After stripping any `mount://` prefix, `read_all_text` validates that `clean_path` and `clean_path.data` are non-null, throwing `FileNotFoundException("", "Resource path is null")` if null. It then checks `Resource::exists(clean_path)` and throws `FileNotFoundException(clean_path.data, "Resource not found")` if the file does not exist. Finally, it invokes `Resource::native_read_all_text(clean_path.to_chars())`, which reads the file via `std::fs::read_to_string`; if the OS read fails (for example due to invalid UTF-8 or permission errors), the native bridge populates an `IOException` error message (`"IOException: failed to read resource '...': ..."`) and returns `null`.

### `read_all_lines`

```solix
public static List<String> read_all_lines(string relative_path)
public static List<String> read_all_lines(String relative_path)
```

Loads the full resource text via `Resource::read_all_text(relative_path)`, splits the resulting `String` into lines using `full_content.lines()`, and copies each line into a newly allocated `List<String>`. Because it delegates directly to `read_all_text`, it enforces the exact same `FileNotFoundException` and `IOException` contracts.

## Native Bridge Mapping

`Resource` declares four `private static native` bindings that map to exported C-ABI functions registered by `register_fs_path_natives` in [`fs_path.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/fs_path.rs): `native_get_resource_root()` maps to `resource_native_get_resource_root`, `native_get_path(char[])` maps to `resource_native_get_path`, `native_exists(char[])` maps to `resource_native_exists`, and `native_read_all_text(char[])` maps to `resource_native_read_all_text`. All string arguments cross the ABI as Solix `char[]` arrays and are allocated back onto the VM heap via `alloc_solix_chars`.

## Example

```solix
package app.assets;

import solix.core.String;
import solix.collections.List;
import solix.io.Console;
import solix.io.Resource;

public class Main {
    public static int32 main() {
        String resource_root = Resource::get_resource_directory();
        Console::println("Resource root: " + resource_root.to_string());

        String config_uri = new String("res://config/settings.json");
        if (Resource::exists(config_uri)) {
            String resolved_path = Resource::get_path(config_uri);
            Console::println("Resolved path: " + resolved_path.to_string());

            List<String> config_lines = Resource::read_all_lines(config_uri);
            Console::println("Line count: " + config_lines.count().to_string());
        } else {
            Console::println("Configuration resource not found.");
        }
        return 0;
    }
}
```

## References

### Uses / Redirects To
- [I/O Index](README.md) — Parent `solix.io` category overview listing all filesystem, resource, and stream abstractions.
- [File](file.md) — Static file operations providing `File::resolve_mount_path` and `[E0330]` read-only enforcement for `mount://` paths inside `.slxpac` containers.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary and symbol registration contract.
- [Resource Staging](../../compilation/bundling/resource_staging.md) — Compiler bundling rules for staging `res://` assets into `.slxp` and `.slxpac` packages.
- [Stdlib Errors](../errors/stdlib_errors.md) — Structured `E0330`–`E0334` diagnostic codes raised by `solixlib`.

### Used By / Referenced From
- [I/O Index](README.md) — Indexes `Resource` as the `res://` asset loader for `solix.io`.
- [File](file.md) — Delegates `.slxpac` `mount://` read resolution to `Resource::get_path`.
- [Resource Staging](../../compilation/bundling/resource_staging.md) — References `Resource` as the runtime consumer of staged `res://` assets.
