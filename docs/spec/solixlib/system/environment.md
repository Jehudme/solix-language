# `solix.system` — Environment

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/system/Environment.slx`](../../../../libraries/solixlib/src/system/Environment.slx), [`libraries/solixlib/natives/solixlib_native/src/sys_process.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/sys_process.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`Environment` is the static host-environment utility class in `package solix.system;`, providing access to process environment variables, operating system and CPU architecture metadata, process identifiers, working and temporary directory paths, process termination, and Solix container format detection. Every member of `Environment` is `public static`, so applications invoke operations directly via `Environment::...` without instantiating an object.

To keep environment mutation thread-safe inside multi-threaded or embedded VM hosts, `Environment` does not call POSIX `setenv` on the host process `environ` block. Instead, [`sys_process.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/sys_process.rs) maintains a process-wide `RwLock<BTreeMap<String, String>>` overlay named `VIRTUAL_ENV_OVERRIDES`. Lookups via `get_env` consult `VIRTUAL_ENV_OVERRIDES` first and fall back to `std::env::var`, writes via `set_env` insert into `VIRTUAL_ENV_OVERRIDES`, `get_all_env` merges host variables with virtual overrides, and [`Process`](process.md) automatically injects all virtual overrides into every spawned child process.

Pure Solix delegations handle filesystem-adjacent queries—`get_current_directory()` forwards to [`Directory::get_current_directory()`](../io/directory.md) and `get_temp_directory()` forwards to [`Path::get_temp_path()`](../io/path.md)—while container inspection methods (`is_slxpac`, `is_container_slxpac`, `is_container_slxarc`, `get_container_kind`) read VM telemetry channels `36`, `37`, and `38` through [`SolixVmContext`](../packaging/native_companion.md) with a `SOLIX_CONTAINER_KIND` environment variable fallback.

> [!NOTE]
> All `private static native` declarations on `Environment` bind to `env_native_*` functions in [`sys_process.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/sys_process.rs) via `register_symbol_variants` in [`Native Companion`](../packaging/native_companion.md).

## Environment Variables (`get_env`, `set_env`, `get_all_env`)

`Environment` exposes overloaded lookup, presence-check, and mutation methods accepting both primitive `string` literals and heap-allocated `solix.core.String` instances. When `get_env(String key_name)` receives `null` or a `String` whose underlying `data` is `null`, it returns `null` immediately without crossing into native code; `get_env(string key_name)` performs the same `null` guard before wrapping the primitive literal in `new String(key_name)`. Non-null keys are converted via `.to_chars()` and passed to `native_get_env`, which returns `null` if the key exists in neither `VIRTUAL_ENV_OVERRIDES` nor `std::env::var`, or a newly allocated `char[]` wrapped into a `String`. `get_environment_variable` and `has_environment_variable` are thin wrappers over `get_env`, with `has_environment_variable` returning `fetched_value != null`.

```solix
public static String get_env(String key_name)
public static String get_env(string key_name)
public static String get_environment_variable(String key_name)
public static String get_environment_variable(string key_name)
public static bool has_environment_variable(String key_name)
public static bool has_environment_variable(string key_name)
public static void set_env(String key_name, String variable_value)
public static void set_env(string key_name, string variable_value)
public static void set_environment_variable(String key_name, String variable_value)
public static void set_environment_variable(string key_name, string variable_value)
public static HashMap<String, String> get_all_env()
```

Mutation via `set_env(String key_name, String variable_value)` ignores `null` keys (or `key_name.data == null`), substitutes an empty `char[0]` when `variable_value` is `null`, and forwards both character arrays to `native_set_env`. Inside `env_native_set_env`, keys that are empty or contain NUL (`'\0'`) characters, as well as values containing NUL, are silently ignored; valid pairs are inserted into `VIRTUAL_ENV_OVERRIDES`. `set_environment_variable` forwards directly to `set_env`.

`get_all_env()` constructs a `HashMap<String, String>` in pure Solix by calling `native_get_all_env()`, which merges `std::env::vars()` with `VIRTUAL_ENV_OVERRIDES` in a sorted `BTreeMap` and joins entries as `KEY=VALUE` lines separated by `\n`. The Solix wrapper splits the returned `String` on newlines via `.lines()`, locates the first `'='` at `equals_position > 0`, and inserts `(env_key, env_val)` into the map.

## Host Platform, Hardware & Process Metadata

Platform and hardware queries delegate directly to `sys_process.rs` native functions backed by Rust standard library constants and queries. `os_name()` wraps `std::env::consts::OS` (for example `"linux"`, `"windows"`, or `"macos"`), while `os_version()` wraps `std::env::consts::ARCH` (for example `"x86_64"` or `"aarch64"`). Compile-time target predicates `is_windows()`, `is_linux()`, and `is_macos()` return `cfg!(target_os = ...)` booleans, `processor_count()` returns `std::thread::available_parallelism()` as `int32` (defaulting to `1` if unavailable), and `process_id()` returns `std::process::id()` as `int64`.

```solix
public static List<String> get_command_line_args()
public static List<String> get_args()
public static String os_name()
public static String os_version()
public static bool is_windows()
public static bool is_linux()
public static bool is_macos()
public static int32 processor_count()
public static int64 process_id()
public static void exit_process(int32 exit_code)
public static String get_current_directory()
public static String get_temp_directory()
```

For directory queries, `get_current_directory()` delegates to [`Directory::get_current_directory()`](../io/directory.md) and `get_temp_directory()` delegates to [`Path::get_temp_path()`](../io/path.md). `get_command_line_args()` and its alias `get_args()` currently construct and return an empty `List<String>` in `Environment.slx`.

> [!CAUTION]
> Calling `Environment::exit_process(int32 exit_code)` invokes the VM `exit(exit_code)` intrinsic, terminating execution immediately without running remaining stack-frame destructors. Flush streams and close open handles before calling `exit_process`.

## Container Kind Detection

Packaged Solix applications execute inside `.slxpac`, `.slxarc`, or `.slxb` containers, or directly from source. `Environment` exposes four static methods that inspect VM container telemetry channels—and fall back to the `SOLIX_CONTAINER_KIND` host environment variable when running outside a container-aware VM context—to report the active execution mode.

```solix
public static bool is_slxpac()
public static bool is_container_slxpac()
public static bool is_container_slxarc()
public static String get_container_kind()
```

Both `is_slxpac()` and `is_container_slxpac()` call `native_is_slxpac()`, which checks `VmMetrics` channel `36` (`container_is_slxpac == 1`) and falls back to `SOLIX_CONTAINER_KIND == "slxpac"`. Similarly, `is_container_slxarc()` checks channel `37` (`container_is_slxarc == 1`) with a `SOLIX_CONTAINER_KIND == "slxarc"` fallback. `get_container_kind()` checks channels `36` (`"slxpac"`), `37` (`"slxarc"`), and `38` (`"slxb"`), then checks `SOLIX_CONTAINER_KIND`, and finally returns `"source"` when none are set.

## Usage Example

The following `GL-0011`-compliant program reads host metadata, sets a virtualized environment variable, and inspects the container kind:

```solix
package environment_demo;

import solix.core.String;
import solix.io.Console;
import solix.system.Environment;

public class Main {
    public static int32 main() {
        Environment::set_env("SOLIX_MODE", "diagnostic");
        String current_mode = Environment::get_env("SOLIX_MODE");
        String platform_name = Environment::os_name();
        String arch_name = Environment::os_version();
        String container_kind = Environment::get_container_kind();
        int32 cpu_cores = Environment::processor_count();
        int64 host_pid = Environment::process_id();

        Console::println("Platform: " + platform_name + " (" + arch_name + ")");
        Console::println("CPUs: " + String::from_int32(cpu_cores) + ", PID: " + String::from_int64(host_pid));
        Console::println("Mode: " + current_mode + ", Container: " + container_kind);
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [System Index](README.md) — Parent category overview for `solix.system`.
- [Directory](../io/directory.md) — Backing implementation for `Environment::get_current_directory()`.
- [Path](../io/path.md) — Backing implementation for `Environment::get_temp_directory()`.
- [Vm](vm.md) — Documents VM telemetry channels `36..=38` inspected by container detection predicates.
- [Native Companion](../packaging/native_companion.md) — Specifies the `__native_solixlib` (`sys_process.rs`) C-ABI bridge.

### Used By / Referenced From
- [System Index](README.md) — Indexes `Environment` as the host environment and metadata module.
- [Process](process.md) — Inherits `VIRTUAL_ENV_OVERRIDES` set via `Environment::set_env` into spawned child processes.
- [File](../io/file.md) — Consults `Environment::is_container_slxpac()` to enforce read-only `mount://` archive protection (`E0330`).
- [Solixlib Bootstrap](../packaging/bootstrap.md) — Imports `solix.system.Environment` in standard library packaging examples.
