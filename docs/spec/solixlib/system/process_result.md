# `solix.system` — Process Result

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/system/ProcessResult.slx`](../../../../libraries/solixlib/src/system/ProcessResult.slx) |
| **Last Verified** | `2026-12-03` |

## Summary

`ProcessResult` is the pure-Solix result record in `package solix.system;` returned by [`Process::execute()`](process.md) and [`Process::run(...)`](process.md). It bundles a completed child process's integer exit status (`exit_code`) together with its captured standard output (`standard_output`) and standard error (`standard_error`) text streams.

Because `ProcessResult` holds no native OS handles or `PROCESS_TABLE` entries, its lifetime is governed purely by Solix Automatic Reference Counting (ARC). Callers can pass, store, or format a `ProcessResult` freely after the originating [`Process`](process.md) instance has been finalized.

`ProcessResult` also implements [`IStringable`](../core/interfaces.md), returning `this.standard_output` from `to_string()` so results can be printed directly through [`Console::print`](../io/console.md) or interpolated into strings.

> [!NOTE]
> `ProcessResult` is implemented entirely in pure Solix bytecode with no `native` bindings. Non-null defaults are enforced in both constructors so callers never observe `null` in `standard_output` or `standard_error`.

## Fields & Constructors

`ProcessResult` exposes three `public` fields: `int32 exit_code`, `String standard_output`, and `String standard_error`. The zero-argument constructor initializes `exit_code` to `0` and both stream strings to `new String("")`. The three-argument constructor accepts an `int32 exit_code` along with `String standard_output` and `String standard_error`, substituting `new String("")` whenever either string argument is `null`.

```solix
public class ProcessResult implements IStringable {
    public int32 exit_code;
    public String standard_output;
    public String standard_error;

    public ProcessResult()
    public ProcessResult(int32 exit_code, String standard_output, String standard_error)
}
```

## Instance Methods (`success`, `to_string`)

`ProcessResult` provides two instance methods for checking exit status and converting the result to text. `success()` returns `true` if and only if `this.exit_code == 0`, matching POSIX and Windows zero-exit conventions. `to_string()` satisfies the [`IStringable`](../core/interfaces.md) contract by returning `this.standard_output` directly.

```solix
public bool success()
public String to_string()
```

## Usage Example

The following `GL-0011`-compliant example constructs and inspects a `ProcessResult`, checking `success()` and printing output via `IStringable`:

```solix
package process_result_demo;

import solix.core.String;
import solix.io.Console;
import solix.system.Process;
import solix.system.ProcessResult;

public class Main {
    public static int32 main() {
        ProcessResult command_result = Process::run("uname");
        if (command_result.success()) {
            Console::print(command_result);
        } else {
            Console::error("Command failed with status " + String::from_int32(command_result.exit_code));
            Console::error(command_result.standard_error);
        }
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [System Index](README.md) — Parent category overview for `solix.system`.
- [Process](process.md) — Produces `ProcessResult` instances from `Process::execute()` and `Process::run(...)`.
- [Core Interfaces](../core/interfaces.md) — Specifies the `IStringable` contract implemented by `ProcessResult::to_string()`.

### Used By / Referenced From
- [System Index](README.md) — Indexes `ProcessResult` as the subprocess outcome record.
- [Process](process.md) — Returns `ProcessResult` from synchronous subprocess execution helpers.
