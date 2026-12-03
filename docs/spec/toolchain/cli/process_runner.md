# Subprocess Execution Helper

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/process.rs`](../../../../crates/solix-toolchain/src/process.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The Subprocess Execution Helper (`crates/solix-toolchain/src/process.rs`) provides cross-platform host executable discovery and `std::process::Command` construction under `#![forbid(unsafe_code)]`. Toolchain commands that delegate work to external host tools—such as `cargo`, `cmake`, `docker`, `cross`, or editor CLIs like `code`—use `find_executable_in_path` and `create_process_command` rather than invoking `Command::new` directly on bare tool names.

Separating executable resolution from `Command` creation solves two recurring Windows platform hazards: Win32 `CreateProcessW` fails with OS error 193 (`%1 is not a valid Win32 application`) if an extensionless POSIX shell wrapper happens to sit ahead of a `.exe` or `.cmd` shim on `PATH`, and `.cmd`/`.bat` wrapper scripts cannot be spawned directly without routing through `cmd.exe /c`. By centralizing these rules in `process.rs`, all callers receive a ready-to-configure `std::process::Command` on which they can attach arguments, environment variables, working directories, and stdio capture pipes.

> [!NOTE]
> Callers such as `solix build` (for Cargo, CMake, Cross, and Docker native builds) and `solix install --vscode` (for VS Code extension installation) configure `.stdout()`, `.stderr()`, and `.output()` / `.status()` stdio capture and process completion directly on the `Command` returned by `create_process_command`.

## Cross-Platform Executable Discovery

Executable lookup is implemented by `find_executable_in_search_paths(executable_name, search_path)` and its convenience wrapper `find_executable_in_path(executable_name)`, which reads `std::env::var_os("PATH")`. When `executable_name` already contains a non-empty parent directory, the function checks the path directly on POSIX systems; on Windows, it accepts the path only if it has a non-empty extension, or probes `.exe`, `.cmd`, `.bat`, and `.com` suffixes in order.

When `executable_name` is a bare command name, `find_executable_in_search_paths` iterates over `std::env::split_paths(search_path)`. On non-Windows targets, the first directory entry matching `executable_name` as a regular file is returned immediately. On Windows, the function reads `PATHEXT` (defaulting to `[".exe", ".cmd", ".bat", ".com"]` in lowercase) and checks each entry first for an explicit extension match if `executable_name` already has an extension, and then for `<executable_name><ext>` across the ordered `PATHEXT` list. Extensionless files are never selected on Windows, guaranteeing that co-located POSIX scripts (such as VS Code's extensionless `code` shell script alongside `code.exe` or `code.cmd`) are skipped cleanly.

## Safe Command Construction & Caller Stdio Handling

Once an executable path is resolved, `create_process_command(executable_path: &Path) -> Command` constructs the `std::process::Command` instance. On non-Windows platforms, it returns `Command::new(executable_path)` directly. On Windows, it inspects the lowercase file extension of `executable_path`: if the extension is `"cmd"` or `"bat"`, it reads `COMSPEC` (defaulting to `"cmd.exe"`), constructs `Command::new(comspec)`, and prepends `"/c"` and `executable_path` as the initial arguments.

Because `create_process_command` returns an unspawned `std::process::Command`, downstream callers retain full control over stdio streams and child process execution. Commands that inspect tool output or suppress noisy probe diagnostics—such as Docker daemon checks (`docker info`) and VS Code extension installation—configure `.stdout(Stdio::piped())` / `.stderr(Stdio::piped())` or call `.output()` to capture stdout and stderr buffers and inspect the child exit status, whereas interactive or long-running native builds inherit terminal stdio via `.status()`.

---

## References

### Uses / Redirects To
- [CLI Core Index](README.md) — Parent category index describing how subprocess helpers integrate with the rest of the CLI core layer.

### Used By / Referenced From
- [CLI Core Index](README.md) — Categorizes `process.rs` as the shared host-tool resolution and command-spawning module.
- [Build Command](../commands/build.md) — Uses `find_executable_in_path` and `create_process_command` to invoke Cargo, CMake, Cross, and Docker for native subprojects.
- [Install Command](../commands/install.md) — Uses `find_executable_in_path` and `create_process_command` to install the `.vsix` extension into VS Code, VSCodium, or Cursor.
