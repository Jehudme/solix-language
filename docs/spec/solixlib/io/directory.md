# `solix.io` — Directory

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/io/Directory.slx`](../../../../libraries/solixlib/src/io/Directory.slx) |
| **Last Verified** | `2026-12-03` |

## Summary

`Directory` provides static filesystem directory operations in `package solix.io;`, covering directory existence checks (`exists`), recursive directory creation (`create_directory`), empty and recursive removal (`delete`, `delete_with_recursive`), entry enumeration (`list_files`, `list_directories`), and process working-directory inspection and mutation (`get_current_directory`, `set_current_directory`). Every member on `Directory` is `public static`, so callers invoke them directly via `Directory::...`.

Like [`File`](file.md), `Directory` normalizes `string` literals into ARC-managed `solix.core.String` objects, extracts `char[]` buffers via `.to_chars()`, and delegates OS directory operations through six `private static native` bindings into `__native_solixlib` ([`fs_path.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/fs_path.rs)). When listing entries, `directory_native_list_entries` joins matched entry paths with `\n` (normalizing `\` to `/`) into a single VM-allocated `char[]` buffer, and `Directory::list_entries_internal` splits those lines in pure Solix into an ARC-managed `List<String>`.

> [!NOTE]
> All `Directory` native functions except `directory_native_set_current` pass incoming paths through `resolve_target_path()` in [`fs_path.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/fs_path.rs), meaning `res://` prefixes resolve relative to `SOLIX_RESOURCE_ROOT` or `<cwd>/resources`. Unlike [`File`](file.md), `Directory` does not perform `mount://` `E0330` checks.

## Existence, Creation & Deletion

`Directory::exists` tests whether a directory exists at the specified path (`target.is_dir()` in `fs_path.rs`). Both the `string` and `String` overloads return `false` without throwing if the argument is `null` (or `directory_path.data == null`).

`Directory::create_directory` creates the target directory and any missing parent directories via `fs::create_dir_all`. Passing `null` throws `ArgumentNullException`, and an OS failure (such as insufficient permissions or a regular file blocking the path) throws `IOException`.

`Directory::delete` removes an empty directory by delegating to `Directory::delete_with_recursive(directory_path, false)`. `delete_with_recursive(String directory_path, bool recursive)` throws `ArgumentNullException` on `null`, throws `DirectoryNotFoundException` if `Directory::exists(directory_path)` is `false`, and then invokes `native_delete`—which calls `fs::remove_dir_all` when `recursive` is `true` or `fs::remove_dir` when `recursive` is `false`. If the native removal returns `false` (for example, when deleting a non-empty directory with `recursive = false`), `delete_with_recursive` throws `IOException`.

```solix
public static bool exists(string directory_path)
public static bool exists(String directory_path)
public static void create_directory(string directory_path)
public static void create_directory(String directory_path)
public static void delete(string directory_path)
public static void delete(String directory_path)
public static void delete_with_recursive(String directory_path, bool recursive)
```

## Listing Entries & Working Directory Management

`Directory::list_files` and `Directory::list_directories` enumerate direct children of a directory, returning an ARC-managed `List<String>` containing full entry paths with backslashes normalized to `/`. Both methods delegate to the private helper `list_entries_internal(String directory_path, int32 entry_mode)`—passing `entry_mode = 1` for regular files (`file_type.is_file()`) and `entry_mode = 2` for subdirectories (`file_type.is_dir()`). Both throw `ArgumentNullException` on `null` and `DirectoryNotFoundException` if the target directory does not exist. Non-directory and non-file entries (or unreadable `fs::read_dir` entries) are skipped, and empty directories return an empty `List<String>`.

`Directory::get_current_directory()` returns the process's current working directory as a `String` with `\` replaced by `/` (falling back to `"."` if `std::env::current_dir()` fails). `Directory::set_current_directory` updates the process working directory via `std::env::set_current_dir`, throwing `ArgumentNullException` on `null` and `IOException` if the OS rejects the change.

```solix
public static List<String> list_files(string directory_path)
public static List<String> list_files(String directory_path)
public static List<String> list_directories(string directory_path)
public static List<String> list_directories(String directory_path)
public static String get_current_directory()
public static void set_current_directory(string directory_path)
public static void set_current_directory(String directory_path)
```

> [!WARNING]
> `Directory::set_current_directory` mutates process-global state (`std::env::set_current_dir`). Changing the working directory affects relative paths and default `<cwd>/resources` fallback resolution across the entire VM process.

## `__native_solixlib` Native Bindings

`Directory.slx` declares six `private static native` bindings—`native_exists`, `native_create`, `native_delete`, `native_list_entries`, `native_get_current`, and `native_set_current`—all implemented in [`fs_path.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/fs_path.rs) and registered via `register_symbol_variants`. Refer to [`Native Companion`](../packaging/native_companion.md) for the symbol resolution and `SolixCValue` marshaling contract.

## Usage Example

The following `GL-0011`-compliant example creates a temporary working directory, lists its subdirectories, and removes it recursively while handling `DirectoryNotFoundException` and `IOException`.

```solix
package app.demo;

import solix.collections.List;
import solix.core.DirectoryNotFoundException;
import solix.core.IOException;
import solix.core.String;
import solix.io.Console;
import solix.io.Directory;
import solix.io.Path;

public class Main {
    public static int32 main() {
        String workspace_root = Directory::get_current_directory();
        Path scratch_dir = new Path(workspace_root) / "scratch_demo";

        try {
            Directory::create_directory(scratch_dir.value());
            List<String> sub_dirs = Directory::list_directories(workspace_root);
            Console::printf("Subdirectories in workspace: {0}\n", sub_dirs.count());
            Directory::delete_with_recursive(scratch_dir.value(), true);
        } catch (DirectoryNotFoundException missing_error) {
            Console::error(missing_error.to_string());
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
- [`File`](file.md) — Complements `Directory` with file-level read, write, copy, move, and `mount://` operations.
- [`Path`](path.md) — Provides cross-platform path joining and normalization used alongside `Directory` paths.
- [`Native Companion`](../packaging/native_companion.md) — Explains the `__native_solixlib` (`solixlib_native`) FFI bridge implementing `fs_path.rs`.
- [`Core Exceptions`](../core/exceptions.md) — Documents `ArgumentNullException`, `DirectoryNotFoundException`, and `IOException`.

### Used By / Referenced From
- [`Io Index`](README.md) — Indexes `directory.md` as the directory management specification for `solix.io`.
