# `solix.io` — File

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/io/File.slx`](../../../../libraries/solixlib/src/io/File.slx) |
| **Last Verified** | `2026-12-03` |

## Summary

`File` provides static, whole-file filesystem operations in `package solix.io;`, including existence checks, text and binary reads (`read_all_text`, `read_all_bytes`, `read_all_lines`), text writes and appends (`write_all_text`, `append_all_text`), file management (`delete`, `copy`, `move`), and metadata queries (`get_size`, `get_last_modified_time`). Every method is `public static`, allowing callers to perform one-shot file operations without manually opening or closing a [`FileStream`](file_stream.md).

Under the hood, `File` normalizes `string` literals into ARC-managed `solix.core.String` instances, validates paths and `mount://` sandboxing in Solix, and delegates host I/O to ten `private static native` bindings in [`fs_path.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/fs_path.rs). Native read operations allocate ARC-managed `char[]` or `int8[]` buffers inside the VM heap (`alloc_solix_chars` and `crate::alloc_solix_bytes`) and return them to Solix, where `File::read_all_lines` further splits lines into an ARC-managed `List<String>`.

Crucially, `File` enforces read-only sandboxing for `mount://` virtual paths when running inside a packaged `.slxpac` archive container. Any write, append, or delete targeting `mount://` while `Environment::is_container_slxpac()` is true is rejected before reaching native code with an `IOException` carrying diagnostic code `[E0330]` ([`Stdlib Errors`](../errors/stdlib_errors.md)).

> [!CAUTION]
> Inside a packaged `.slxpac` container, `mount://` paths map to read-only archive resources. Attempting `write_all_text`, `append_all_text`, or `delete` on a `mount://` path throws `IOException` with `[E0330]`. Write mutable application state to host filesystem paths instead.

## Virtual `mount://` Sandboxing (`E0330`) & `res://` Resolution

`File` caches whether the process is executing inside an `.slxpac` container via `ensure_container_cached()`, which calls `Environment::is_container_slxpac()` once and stores the result in `File::s_is_in_slxpac`. Two public static helpers expose this virtual-path logic directly:

```solix
public static bool is_mount_path(String file_path)
public static String resolve_mount_path(String file_path, bool is_write_operation)
```

`is_mount_path` returns `true` when `file_path != null` and `file_path.starts_with("mount://")`. `resolve_mount_path` returns `file_path` unchanged if it does not begin with `"mount://"`. When it does begin with `"mount://"`, it strips the 8-character prefix to obtain `relative_path`. If `is_write_operation && File::s_is_in_slxpac`, `resolve_mount_path` immediately throws `IOException("Virtual path '...' under 'mount://' is read-only inside an .slxpac archive container. [E0330]")`. For read operations inside `.slxpac`, it delegates to `Resource::get_path(relative_path)`; outside `.slxpac`, it resolves `mount://` to `"./resources/" + relative_path.to_string()`.

In addition, [`fs_path.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/fs_path.rs) resolves `res://` prefixes via `resolve_target_path()`, stripping `"res://"` and any leading `/` or `\` separators and joining the remainder onto `SOLIX_RESOURCE_ROOT` (if set and non-empty) or `<current_dir>/resources`. Overloads accepting `(String file_path, bool is_resource)` on `exists`, `read_all_text`, and `read_all_lines` delegate directly to [`Resource`](resource.md) when `is_resource` is `true`.

## Existence & Reading Methods

`File::exists` checks whether a regular file exists at the target path (`target.is_file()` in `fs_path.rs`). Unlike the read/write methods, all three `exists` overloads return `false` silently when `file_path` is `null` (or `file_path.data == null`) rather than throwing `ArgumentNullException`.

```solix
public static bool exists(string file_path)
public static bool exists(String file_path)
public static bool exists(String file_path, bool is_resource)
```

`File::read_all_text`, `File::read_all_bytes`, and `File::read_all_lines` each throw `ArgumentNullException` if `file_path` is `null` (or `file_path.data == null` for `String`), resolve `mount://` paths with `is_write_operation = false`, and throw `FileNotFoundException` if `File::exists(effective_path)` returns `false`. `read_all_text` reads UTF-8 text via `fs::read_to_string` and returns a `String`. `read_all_bytes` reads raw bytes via `fs::read` and returns an `int8[]` array. `read_all_lines` calls `read_all_text`, splits on line boundaries with `full_content.lines()`, and populates a `List<String>`.

```solix
public static String read_all_text(string file_path)
public static String read_all_text(String file_path)
public static String read_all_text(String file_path, bool is_resource)
public static int8[] read_all_bytes(string file_path)
public static int8[] read_all_bytes(String file_path)
public static List<String> read_all_lines(string file_path)
public static List<String> read_all_lines(String file_path)
public static List<String> read_all_lines(String file_path, bool is_resource)
```

> [!NOTE]
> In `fs_path.rs`, `file_native_read_all_text` and `file_native_read_all_bytes` also populate `out_error` with an `IOException` message via `crate::set_native_error` if `fs::read_to_string` or `fs::read` fails at the OS level (for example, due to invalid UTF-8 or permission denial).

## Writing, Appending & File Management Methods

`File::write_all_text` and `File::append_all_text` throw `ArgumentNullException` if `file_path` is `null` (or `file_path.data == null`), resolve `mount://` with `is_write_operation = true` (triggering `[E0330]` inside `.slxpac`), and convert a `null` `file_contents` argument into an empty character buffer (`""` / `new char[0]`). `write_all_text` overwrites or creates the file via `fs::write`, while `append_all_text` opens with `.create(true).append(true)`. If the native call returns `false`, both methods throw `IOException`.

```solix
public static void write_all_text(string file_path, string file_contents)
public static void write_all_text(String file_path, String file_contents)
public static void append_all_text(string file_path, string file_contents)
public static void append_all_text(String file_path, String file_contents)
```

`File::delete` returns early without throwing if `file_path` is `null` (or `file_path.data == null`). Otherwise, it resolves `mount://` with `is_write_operation = true`, throws `FileNotFoundException` if the resolved file does not exist, calls `native_delete` (`fs::remove_file`), and throws `IOException` if deletion fails.

`File::copy` and `File::move` throw `ArgumentNullException` if either `source_path` or `destination_path` is `null` (or `.data == null`), throw `FileNotFoundException` if `source_path` does not exist, and delegate to `fs::copy` or `fs::rename` via `native_copy` / `native_move`, throwing `IOException` on failure. Note that `copy` and `move` pass `source_path` and `destination_path` directly to `fs_path.rs` without calling `resolve_mount_path`.

```solix
public static void delete(string file_path)
public static void delete(String file_path)
public static void copy(string source_path, string destination_path)
public static void copy(String source_path, String destination_path)
public static void move(string source_path, string destination_path)
public static void move(String source_path, String destination_path)
```

## Metadata Queries & `__native_solixlib` Bindings

`File::get_size` and `File::get_last_modified_time` throw `ArgumentNullException` on `null` paths, resolve `mount://` with `is_write_operation = false`, and throw `FileNotFoundException` if the file does not exist. `get_size` returns the file length in bytes as an `int64` (or `-1` if `fs::metadata` fails). `get_last_modified_time` returns the modification timestamp in Unix epoch milliseconds (`duration_since(UNIX_EPOCH).as_millis() as i64`, or `0` if unavailable).

```solix
public static int64 get_size(string file_path)
public static int64 get_size(String file_path)
public static int64 get_last_modified_time(string file_path)
public static int64 get_last_modified_time(String file_path)
```

All ten native helpers (`native_exists`, `native_read_all_text`, `native_read_all_bytes`, `native_write_all_text`, `native_append_all_text`, `native_delete`, `native_copy`, `native_move`, `native_get_size`, and `native_get_last_modified`) are registered in `fs_path.rs` via `register_symbol_variants`.

## Usage Example

The following `GL-0011`-compliant example writes a configuration file, appends a line, reads its lines back, queries its byte size, and handles `IOException` (including `[E0330]`).

```solix
package app.demo;

import solix.collections.List;
import solix.core.IOException;
import solix.core.String;
import solix.io.Console;
import solix.io.File;

public class Main {
    public static int32 main() {
        string target_path = "demo_output.txt";

        try {
            File::write_all_text(target_path, "line_one\n");
            File::append_all_text(target_path, "line_two\n");

            List<String> loaded_lines = File::read_all_lines(target_path);
            int64 byte_size = File::get_size(target_path);
            Console::printf("Read {0} lines ({1} bytes).\n", loaded_lines.count(), byte_size);

            File::delete(target_path);
        } catch (IOException io_error) {
            Console::error(io_error.to_string());
        }
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [`Io Index`](README.md) — Parent `solix.io` category overview and module directory.
- [`Resource`](resource.md) — Handles `Resource::get_path`, `Resource::exists`, `Resource::read_all_text`, and `Resource::read_all_lines` delegated by `File`.
- [`FileStream`](file_stream.md) — Provides incremental, seekable file I/O when whole-file loading is unsuitable.
- [`Native Companion`](../packaging/native_companion.md) — Explains the `__native_solixlib` (`solixlib_native`) FFI bridge implementing `fs_path.rs`.
- [`Stdlib Errors`](../errors/stdlib_errors.md) — Catalogs `[E0330]` (`ReadOnlyArchivePath`) emitted on `mount://` writes inside `.slxpac`.
- [`Core Exceptions`](../core/exceptions.md) — Documents `ArgumentNullException`, `FileNotFoundException`, and `IOException`.

### Used By / Referenced From
- [`Io Index`](README.md) — Indexes `file.md` as the static file I/O specification for `solix.io`.
- [`Stdlib Errors`](../errors/stdlib_errors.md) — Links to `file.md` as the emitter of diagnostic `E0330`.
