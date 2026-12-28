# `solix run`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/run.rs`](../../../../crates/solix-toolchain/src/commands/run.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The `solix run` command executes compiled `.slxb` bytecode containers, packaged `.slxp` (or `.slxarc`/`.slxpac`) archives, project directories, installed store packages, or raw `.slx` source files on the Solix Register Virtual Machine and Cranelift JIT. It serves as the runtime control plane for memory budgets, Bacon–Rajan ARC cycle collection, JIT tiers, cryptographic checksum verification, and execution telemetry.

> [!NOTE]
> For VM instruction dispatch, `@init` static initialization ordering, and bytecode quickening semantics once `solix run` hands off execution, see [Virtual Machine](../../runtime/embedding/virtual_machine.md) and [Runtime Options](../../runtime/embedding/runtime_options.md).

## Synopsis

```bash
solix run [BINARIES...] [OPTIONS] [-- <PROGRAM_ARGS>...]
solix run package <PACKAGE> [OPTIONS] [-- <PROGRAM_ARGS>...]
solix run source <SOURCES>... [OPTIONS] [-- <PROGRAM_ARGS>...]
```

## Options & Flags

Positional arguments:
- `[BINARIES...]` (`run`): Zero or more `.slxb` binaries, `.slxp`/`.slxarc`/`.slxpac` archives, `.slx` sources, or a single installed package specifier (`<name>[:profile][@version]`). Omitting positional arguments inside a project directory delegates to `solix run package .`.
- `<PACKAGE>` (`run package`): Required path to a `.slxp` archive or project directory containing `manifest.yaml`.
- `<SOURCES>...` (`run source`): One or more `.slx` source files compiled in memory before execution.
- `-- <PROGRAM_ARGS>...` (`all`): Trailing arguments forwarded verbatim to the guest program's entry point.

When running containers, `solix run` normalizes `container_kind` to `"package"` (`.slxp`/`.slxpac`/`.slxarc`), `"binaries"` (`.slxb`), or `"source"` (`.slx`), and forwards `container_resource_root` → `SOLIX_RESOURCE_ROOT` and `container_kind` → `SOLIX_CONTAINER_KIND` via `ScopedContainerEnvGuard` for the duration of VM execution.

| Flag / Alias | Value | Default | Scope | Description |
| :--- | :--- | :--- | :--- | :--- |
| `-e`, `--entry` | `<SYMBOL>` | Explicit manifest `entrypoint`, baked binary `@EntryPoint`, or `Main::main` | `all` | Override the entry point function symbol (raises `[E0351]` if absent). Profile defaults such as `TestRunner::test` do not shadow a baked `@EntryPoint` symbol when `entrypoint` is omitted in `manifest.yaml`. |
| `-p`, `--profile` | `<PROFILE>` | `release` (for packages/dirs) | `all` | Target build profile (`debug`, `release`, `test`, or custom). Takes precedence over shorthand profile flags. |
| `--debug` | flag (hidden shorthand) | `false` | `all` | Shorthand for `--profile debug`. Conflicts with `--release` and `--test`. |
| `--release` | flag (hidden shorthand) | `false` | `all` | Shorthand for `--profile release`. Conflicts with `--debug` and `--test`. |
| `--test` | flag (hidden shorthand) | `false` | `all` | Shorthand for `--profile test`. Conflicts with `--debug` and `--release`. |
| `-l`, `--lib` | `<PATH>` (repeatable) | `[]` | `run`, `source` | Mount additional `.slxb`, `.slxp`, `.slxarc`, or native `.so`/`.dll`/`.dylib` libraries. |
| `-d`, `--deps` (`--dep`) | `<NAME>@<VER>[:PROFILE]` (repeatable) | `[]` | `run`, `source` | Override dependency resolution in On-the-Fly script mode (`InstalledPackageResolver`). |
| `--inline-threshold` | `<usize>` | `8` | `run`, `source` | Statement-count limit for `AstInlinerPhase` during on-the-fly `.slx` compilation. |
| `--pkg-dir` | `<DIR>` | `~/.solix/packages` | `all` | Override the local package store root directory for dependency and package resolution. |
| `--heap-size` | `<SIZE>` | Largest `.slxb` hint or `32MB` | `all` | Override virtual heap capacity limit; accepts integer bytes or case-insensitive `B`, `KB`, `MB`, `GB` suffixes. |
| `--instruction-budget` | `<N>` | `None` (unlimited) | `all` | Enforce a total bytecode instruction / opcode budget shared across threads and fibers (must be `> 0`; uncatchable trap `R0035` on exhaustion). |
| `--rate-limit` | `<OPS_PER_SEC>` | Smallest `.slxb` hint (`None`) | `all` | Override bytecode execution speed limit in ops per second (must be `> 0`; yields cooperatively inside fibers). |
| `--controllable` | flag | `false` | `all` | Enable the host-side `RuntimeController` (`pause`/`resume`/`stop`/`restart` and live `rate_limit` / `instruction_budget` updates; auto-enabled when `--instruction-budget` or `--rate-limit` is set). |
| `--max-stack` | `<FRAMES>` | `1024` | `all` | Maximum call frame recursion depth before trapping with stack overflow. |
| `--cycle-collector` | `<on\|off\|true\|false\|1\|0>` | `on` | `all` | Enable or disable the Bacon & Rajan (2001) ARC cycle collector. |
| `--cycle-threshold` | `<COUNT>` | `1024` | `all` | Candidate buffer size threshold triggering cycle collection (`0` is rejected with `[E0341]`). |
| `--cycle-budget-us` | `<MICROSEC>` | `None` | `all` | Per-pass execution budget in microseconds before deferring remaining cycle roots. |
| `-v`, `--verbose` (`--gc-stats`) | flag | `false` | `all` | Print post-run exit code, `last_return_value`, and type-aware `verify_clean_memory()` leak report. |
| `--safe` | flag | `false` | `all` | Enable bounds-checked safe execution mode with defensive invariant validation. |
| `--jit` | `<off\|tiered\|eager>` | Per-function metadata | `all` | Global Cranelift JIT mode override across all loaded functions. |
| `--thread-mode` | `<os\|fiber>` | `.slxb` header (`os`) | `all` | Override guest `new Thread()` execution mode (`os` threads or `corosensei` fibers). |
| `--entry-thread-mode` | `<os\|fiber>` | `fiber` | `all` | Override host entrypoint execution mode (`fiber` default, or `os` for testing/embedding). |
| `--jit-strict` | flag | `false` | `all` | Trap immediately if any non-native Solix function fails JIT compilation (also via `SOLIX_JIT_STRICT=1`). |
| `--jit-report` (`--hotspot-report`) | flag | `false` | `all` | Print post-run JIT compilation status, unsupported reasons, and top hotspot functions to `stderr`. |
| `--metrics` | `[text\|json]` | `None` (`text` if flag has no value) | `all` | Emit execution telemetry, timing, memory, cycle-collector, thread, and JIT statistics. |
| `--no-verify` (`--ignore-checksum`) | flag | `false` | `all` | Bypass SHA-256 checksum verification for dependencies and native libraries (warns on `stderr`). |
| `--thread-stop-timeout-ms` | `<MILLIS>` | `5000` | `all` | Wall-clock grace period in milliseconds before Stage 1 thread cancellation escalates to Stage 2 `ThreadAbortError` (`0` disables wall-clock escalation). |
| `--thread-stop-budget` | `<TICKS>` | `10000` | `all` | Safepoint opcode budget before Stage 1 thread cancellation escalates to Stage 2 `ThreadAbortError` (`0` disables budget escalation). |
| `--no-signal-handlers` | flag | `false` | `all` | Disable OS signal (`SIGINT` / `SIGTERM`) graceful two-stage shutdown handlers. |

## Behavioral Workflow

1. **Target Dispatch & Resolution:**
   - **`solix run` (direct):** When no targets are passed and `manifest.yaml` (or `.yml`/`.toml`) exists in the current directory, delegates to `solix run package .`. Directory targets (such as `solix run .`) containing a manifest also delegate to `solix run package <DIR>`. If a single target does not exist on disk and looks like a package spec (`<name>[:profile][@version]`), bootstraps bundled packages and resolves the highest matching semantic version from the local store. Otherwise partitions file inputs into archives, `.slxb` containers, and `.slx` sources.
   - **`solix run package <PACKAGE>`:** If `<PACKAGE>` is a directory, locates `build/<profile>/<name>.slxp` (or `.slxarc`); if missing or stale relative to `manifest.yaml` and source files, automatically invokes `solix build` for the resolved profile (defaulting to `release`).
   - **`solix run source <SOURCES>...`:** Compiles `.slx` inputs in memory via `CompilationPipeline::standard()` (inheriting settings and dependencies from any enclosing `manifest.yaml`) without writing intermediate `.slxb` files to disk.
2. **CLI Resource Defaults vs. `RuntimeOptions::default()`:**
   `solix run` intentionally overrides two defaults from [`RuntimeOptions::default()`](../../runtime/embedding/runtime_options.md) (`DEFAULT_HEAP_SIZE = 64 MiB` and `DEFAULT_MAX_CALL_STACK_DEPTH = 65_536`) with tighter CLI defaults of `--heap-size 32MB` and `--max-stack 1024`. The embedding API's generous defaults accommodate long-running host servers and deeply recursive embedded workloads, whereas CLI invocations default to conservative bounds so runaway allocations and accidental infinite recursion in scripts, tests, and local development fail fast with predictable memory footprints rather than consuming host RAM or producing huge stack traces. Callers executing memory- or recursion-heavy workloads from the CLI can raise either cap explicitly with `--heap-size` and `--max-stack`.
3. **Verification, VM Execution & Exit Codes:** Archives extract native libraries and `resources/` into a temporary run directory and verify SHA-256 checksums unless `--no-verify` is set. The VM runs `@init` static initializers and invokes the resolved entrypoint with `<PROGRAM_ARGS>`. Unless `--no-signal-handlers` is set, an OS signal watcher intercepts `SIGINT` / `SIGTERM` with three-stage escalation: 1st signal triggers cooperative Stage 1 `ThreadInterruptedException`; expiration of `--thread-stop-budget` / `--thread-stop-timeout-ms` or a 2nd signal forces Stage 2 uncatchable `ThreadAbortError`; a 3rd signal exits immediately with code `130`. The process exits with the guest program's returned exit code (`0` if unset), or non-zero on compilation errors, missing entrypoints (`[E0351]`), invalid cycle config (`[E0341]`), or runtime traps formatted via `VirtualMachine::format_runtime_error` (including function symbols and debug `file:line:column` stack frames when source-map metadata is present).

> [!CAUTION]
> Passing `--no-verify` (`--ignore-checksum`) disables cryptographic SHA-256 verification for dependencies and native libraries. Never use this flag in production or untrusted environments.

## Usage Examples

Run the current manifest project and forward arguments to `Main::main`:

```bash
solix run -- --port 8080 --workers 4
```

```text
Listening on port 8080 with 4 workers
```

Compile and execute a standalone `.slx` source file on the fly with verbose leak verification and safe mode:

```bash
solix run source scripts/hello.slx --safe --verbose
```

```text
Hello from Solix!
Exit Code:    0
Memory Check: clean (0 leaks)
```

Execute a precompiled binary with raised VM bounds, eager JIT, and JSON execution telemetry:

```bash
solix run build/release/sim.slxb --heap-size 128MB --max-stack 4096 --jit eager --metrics json
```

```json
{
  "exit_code": 0,
  "timings": { "vm_exec_ms": 12.4 },
  "memory": { "peak_virtual_heap_bytes": 16777216, "active_leaks": 0 }
}
```

---

## References

### Uses / Redirects To
- [Commands Index](README.md): Lists all 19 Solix CLI subcommands and links to each command specification.
- [CLI Dispatcher](../cli/dispatcher.md): Documents global CLI parsing, subcommand routing, and `--version` handling.
- [Telemetry](../cli/telemetry.md): Defines the `RunMetricsReport` JSON and text schemas emitted by `--metrics`.
- [Package Store](../store/package_store.md): Specifies the local `~/.solix/packages/` layout used to resolve package specifiers.
- [Runtime Options](../../runtime/embedding/runtime_options.md): Details how VM heap limits, JIT modes, native libraries, and cycle collector parameters are represented.
- [Virtual Machine](../../runtime/embedding/virtual_machine.md): Specifies VM initialization, `@init` ordering, bytecode execution, and leak verification.
- [Cycle Config Error](../../runtime/errors/cycle_config.md): Documents the `[E0341]` error raised when `--cycle-threshold` is zero.
- [Runtime Traps](../../runtime/errors/runtime_traps.md): Documents runtime trap codes such as `[R0008]` when no valid entrypoint exists.

### Used By / Referenced From
- [Commands Index](README.md): Indexes `solix run` as the primary VM and JIT execution command.
- [CLI Overview Guide](../../../guide/03_cli_overview.md): Introduces `solix run` in the user-facing CLI walkthrough.
