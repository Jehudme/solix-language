# `solix.system` — Process

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/system/Process.slx`](../../../../libraries/solixlib/src/system/Process.slx), [`libraries/solixlib/natives/solixlib_native/src/sys_process.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/sys_process.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`Process` is the child operating-system process controller in `package solix.system;`. It lets Solix programs configure a command and argument list, spawn an OS subprocess with captured standard output and standard error pipes, wait for completion, terminate running children, and collect outcomes into a [`ProcessResult`](process_result.md) record.

When `start()` executes, `Process` serializes its `List<String>` arguments into a tab-delimited (`'\t'`) string via `StringBuilder` and passes the command and serialized arguments across `Process::native_start` into [`sys_process.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/sys_process.rs). The native bridge constructs a `std::process::Command`, splits non-empty `\t`-delimited arguments, attaches `Stdio::piped()` to both `stdout` and `stderr`, applies any process-local environment overrides recorded by [`Environment::set_env`](environment.md), spawns the child, and stores a `ProcessHandleEntry` inside the global `PROCESS_TABLE` keyed by a monotonically increasing `int64` handle.

To prevent orphaned OS subprocesses when a `Process` object leaves scope, `Process` defines a deterministic ARC destructor `~Process()` that checks `this.started_flag && !this.exited_flag` and calls `this.kill()`. For one-shot invocations, `Process::run(...)` static overloads construct a `Process`, call `execute()`, and return the resulting [`ProcessResult`](process_result.md) directly.

> [!NOTE]
> Native handle management and `std::process::Command` orchestration live in [`sys_process.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/sys_process.rs) inside [`Native Companion`](../packaging/native_companion.md).

## Constructors & Deterministic Destructor

`Process` provides four overloaded constructors accepting either a primitive `string` or a `solix.core.String` command name, optionally paired with an initial `List<String>` of arguments. Null command names default to `new String("")`, and null argument lists default to an empty `new List<String>()`. Every constructor initializes `process_handle = -1L`, `exit_status_code = -1`, `started_flag = false`, and `exited_flag = false`.

```solix
public Process(string command_text)
public Process(String command_object)
public Process(String command_object, List<String> arguments)
public Process(string command_text, List<String> arguments)
```

When strong references to a `Process` instance drop to zero under ARC, `~Process()` runs deterministically. If the process was started (`started_flag == true`) and has not yet exited (`exited_flag == false`), `~Process()` invokes `this.kill()` to terminate the child and reap its OS handle.

## Argument Configuration & Process Spawning

Callers append arguments incrementally before spawning using `add_argument(string argument_text)` or `add_argument(String argument_object)`, both of which ignore `null` inputs. Calling `start()` is idempotent: if `this.started_flag` is already `true`, `start()` returns immediately without spawning a second process.

```solix
public void add_argument(string argument_text)
public void add_argument(String argument_object)
public void start()
```

On the first `start()` call, `Process` converts `command_name` to `char[]` (or `new char[0]` if `null`) and joins every non-null element of `argument_list` with `'\t'` into a `StringBuilder(64)`. Passing those buffers to `Process::native_start` spawns the child process with piped `stdout` and `stderr` and all virtual environment overrides from `VIRTUAL_ENV_OVERRIDES`. If spawning succeeds, `native_start` returns a positive `int64` handle; if spawning fails (for example, executable not found), `native_start` returns `-1L`. In both cases `started_flag` is set to `true`.

> [!WARNING]
> Because `start()` serializes arguments with `'\t'` and `process_native_start` skips empty segments when splitting on `'\t'`, individual arguments containing literal tab characters are split into multiple arguments, and empty string arguments (`""`) are omitted.

## Waiting, Stream Capture, Termination & Static Runners

`wait_for_exit()` ensures the child has been started (calling `this.start()` if `!this.started_flag`), returns the cached `exit_status_code` immediately if `this.exited_flag` is already `true`, and returns `-1` (marking `exited_flag = true`) if `process_handle < 0L`. Otherwise it calls `Process::native_wait_for_exit(this.process_handle)`, which takes ownership of the `Child` from `PROCESS_TABLE`, invokes `wait_with_output()`, records the exit code (falling back to `0` on success or `1` on signal termination when `status.code()` is `None`), and stores UTF-8 lossy `standard_output` and `standard_error` strings on the `ProcessHandleEntry`.

```solix
public int32 wait_for_exit()
public String get_stdout()
public String get_stderr()
public bool kill()
public ProcessResult execute()

public static ProcessResult run(string command_text)
public static ProcessResult run(String command_object)
public static ProcessResult run(String command_object, List<String> arguments)
```

`get_stdout()` and `get_stderr()` return `new String("")` when `process_handle < 0L`, and otherwise read `entry.standard_output` or `entry.standard_error` from `PROCESS_TABLE`. Because those buffers are populated when `native_wait_for_exit` completes `wait_with_output()`, callers should invoke `wait_for_exit()` before calling `get_stdout()` or `get_stderr()`, or use `execute()` which calls `wait_for_exit()`, `get_stdout()`, and `get_stderr()` in order and returns a [`ProcessResult`](process_result.md).

`kill()` returns `false` if `process_handle < 0L`; otherwise `native_kill` removes the `Child` from `PROCESS_TABLE`, sends a termination signal via `child.kill()`, reaps the child via `child.wait()`, sets `exited_flag = true`, and returns `true` if `child.kill()` succeeded (or `false` if the child had already exited or been waited on). The static convenience methods `Process::run(string)`, `Process::run(String)`, and `Process::run(String, List<String>)` construct a `Process` and return `runner.execute()`.

## Usage Example

The following `GL-0011`-compliant program runs a child command with arguments and inspects its [`ProcessResult`](process_result.md):

```solix
package process_demo;

import solix.collections.List;
import solix.core.String;
import solix.io.Console;
import solix.system.Process;
import solix.system.ProcessResult;

public class Main {
    public static int32 main() {
        List<String> command_args = new List<String>();
        command_args.add(new String("hello from subprocess"));

        ProcessResult command_result = Process::run(new String("echo"), command_args);
        if (command_result.success()) {
            Console::println("Output: " + command_result.standard_output.trim());
        } else {
            Console::error("Exit code: " + String::from_int32(command_result.exit_code));
        }
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [System Index](README.md) — Parent category overview for `solix.system`.
- [ProcessResult](process_result.md) — Documents the captured exit code, `standard_output`, and `standard_error` record returned by `execute()` and `run()`.
- [Environment](environment.md) — Documents `VIRTUAL_ENV_OVERRIDES` inherited by child processes spawned via `Process::start()`.
- [Native Companion](../packaging/native_companion.md) — Specifies the `__native_solixlib` (`sys_process.rs`) C-ABI bridge and `PROCESS_TABLE` handle registry.

### Used By / Referenced From
- [System Index](README.md) — Indexes `Process` as the child OS process orchestration class.
- [Solixlib Architecture](../../../architecture/solixlib.md) — References `Process` and `~Process()` as part of deterministic resource-owning handle wrappers.
