# Runtime Trap Codes (`R0000`–`R0034`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/exceptions/errors.rs`](../../../../crates/solix-runtime/src/exceptions/errors.rs) |
| **Last Verified** | `2026-12-10` |

## Summary

`RuntimeError` and `RuntimeErrorCode` (`R0000`–`R0034`) form the complete, deterministic failure taxonomy of the Solix virtual machine, binary loader, and FFI subsystem. Defined under `#![forbid(unsafe_code)]` in `crates/solix-runtime/src/exceptions/errors.rs`, `RuntimeError` captures structured diagnostic context (such as requested byte counts, offending program counters, symbol names, and class vtable IDs), while `RuntimeErrorCode` projects every variant onto a stable `#[repr(i32)]` exit code (`0` through `27`) and canonical `"R00xx"` identifier.

During bytecode execution, trappable conditions such as division by zero (`R0003`), out-of-bounds indexing (`R0004`), null dereference (`R0005`), invalid casts (`R0006`), or explicit `throw` statements (`R0014`) first consult the active function's exception handler table via [Stack Unwinding](../memory/unwinding.md). Only when no matching `catch` handler exists on the call stack, or when an unrecoverable loader, verification, memory-safety, or FFI error occurs, does [`VirtualMachine::run`](../embedding/virtual_machine.md) unwind to the host and return the `RuntimeError` to the embedder or CLI.

> [!IMPORTANT]
> `RuntimeError::InvalidVTableAccess` maps onto `R0006` (`InvalidCast`) rather than allocating a separate numeric code. Note that `R0009`, `R0011`, and `R0021` are retired (unused) trap codes: malformed instructions and invalid field offsets are rejected at load time by the AOT bytecode verifier as `R0013` (`BinaryLoadError`), and `OpCode::Exit` returns the guest exit code directly from `VirtualMachine::execute()`.

## Quick Reference Matrix

| Code | Variant | Exit Code | Catchable in `try`/`catch`? | Trigger Subsystem |
| :--- | :--- | :---: | :---: | :--- |
| [`R0000`](#r0000--success) | `Success` | `0` | N/A | Execution / Normal Termination |
| [`R0001`](#r0001--outofmemory) | `OutOfMemory` | `1` | No | Virtual Heap (`VirtualHeap`) |
| [`R0002`](#r0002--stackoverflow) | `StackOverflow` | `2` | No | Call Stack (`VirtualMachine::push_frame`) |
| [`R0003`](#r0003--dividebyzero) | `DivideByZero` | `3` | Yes | Arithmetic Execution (`Div*` / `Mod*`) |
| [`R0004`](#r0004--indexoutofbounds) | `IndexOutOfBounds` | `4` | Yes | Arrays, Strings, Tuples & Register Access |
| [`R0005`](#r0005--nullreferenceaccess) | `NullReferenceAccess` | `5` | Yes | Object/Array Dereference & Empty Call Stack |
| [`R0006`](#r0006--invalidcast) | `InvalidCast` (also `InvalidVTableAccess`) | `6` | Yes | Dynamic Cast (`CastCheck`) & VTable Lookup |
| [`R0007`](#r0007--functionnotfound) | `FunctionNotFound` | `7` | No | Call Dispatch & Symbol Resolution |
| [`R0008`](#r0008--entrypointnotfound) | `EntryPointNotFound` | `8` | No | VM Startup (`run` / `invoke_entry`) |
| [`R0010`](#r0010--invalidopcode) | `InvalidOpCode` | `10` | No | Bytecode Decoder & Tier 1 Verifier |
| [`R0012`](#r0012--invalidstaticoffset) | `InvalidStaticOffset` | `12` | No | Static Slot Access (`GetStatic` / `SetStatic`) |
| [`R0013`](#r0013--binaryloaderror) | `BinaryLoadError` | `13` | No | Binary Loader, Relocation & Verifier |
| [`R0014`](#r0014--userexception) | `UserException` | `14` | Yes (uncaught `throw`) | Exception Unwinder (`throw`) |
| [`R0015`](#r0015--nativefunctionerror) | `NativeFunctionError` | `15` | No | Host Native & C-ABI FFI Callbacks |
| [`R0016`](#r0016--securityviolation) | `SecurityViolation` | `16` | No | Sandbox Policy Enforcement |
| [`R0017`](#r0017--typemismatch) | `TypeMismatch` | `17` | No | Instruction Operands, ARC Overflow & Host Bridge |
| [`R0018`](#r0018--assertionfailed) | `AssertionFailed` | `18` | Yes | Guest `assert` Builtin |
| [`R0019`](#r0019--memoryleak) | `MemoryLeak` | `19` | No | Shutdown Heap Audit (`verify_clean_memory`) |
| [`R0020`](#r0020--invalidentrypointsignature) | `InvalidEntryPointSignature` | `20` | No | Entry Point Validation (`run` / `invoke_entry`) |
| [`R0022`](#r0022--sharedlibraryerror) | `SharedLibraryError` | `22` | No | Native Library Loader (`dlopen` / symbol lookup) |
| [`R0023`](#r0023--dependencyerror) | `DependencyError` | `23` | No | Package Dependency & SemVer Resolution |
| [`R0024`](#r0024--duplicatesymboldefinition) | `DuplicateSymbolDefinition` | `24` | No | Multi-Binary Linker (`RuntimeContext::new`) |
| [`R0025`](#r0025--nativelibrarychecksummismatch) | `NativeLibraryChecksumMismatch` | `25` | No | SHA-256 Native Library Verification |
| [`R0026`](#r0026--invalidoperand) | `InvalidOperand` | `26` | No | Instruction & Native Operand Validation |
| [`R0027`](#r0027--arraystoremismatch) | `ArrayStoreMismatch` | `27` | No | Covariant Reference Array Store Check |
| [`R0028`](#r0028--threadinterrupted) | `ThreadInterrupted` | `28` | Yes (`ThreadInterruptedException`) | Cooperative Stage 1 Thread Stop / Sleep / Join |
| [`R0029`](#r0029--threadaborted) | `ThreadAborted` | `29` | No (Uncatchable) | Stage 2 Forced Thread Abort (Budget or Timeout) |
| [`R0030`](#r0030--threadstateerror) | `ThreadStateError` | `30` | Yes (`ThreadStateException`) | Invalid `Thread` Lifecycle State / Self-Join |
| [`R0031`](#r0031--threadspawnfailed) | `ThreadSpawnFailed` | `31` | Yes (`ThreadStateException`) | OS Thread Creation Failure |
| [`R0032`](#r0032--threaddeadlock) | `ThreadDeadlock` | `32` | Yes (`ThreadStateException`) | Wait-For Cycle Detected in `Thread::join` or `Mutex::write_lock` |
| [`R0033`](#r0033--lockpoisoned) | `LockPoisoned` | `33` | Yes (`LockPoisonedException`) | `Mutex<T>` Poisoned by Aborted Writer (`ThreadAbortError`) |
| [`R0034`](#r0034--lockstateerror) | `LockStateError` | `34` | Yes (`LockStateException`) | Invalid Lock State Operation (Unowned Unlock, Recursive Write, or Read-to-Write Upgrade) |
| [`R0035`](#r0035--instructionbudgetexceeded) | `InstructionBudgetExceeded` | `35` | No (Uncatchable) | Bytecode Opcode Budget Exhausted (`--instruction-budget` / `with_instruction_budget`) |
| [`R0036`](#r0036--controldisabled) | `ControlDisabled` | `36` | No (Host API) | Host-Side `RuntimeController` Operation Invoked While Control and Metering Are Disabled |

## Execution & Termination Codes (`R0000`–`R0036`)

### `R0000` - `Success`

`R0000` (exit code `0`) represents normal, trap-free completion of a Solix program. It is returned when the entry point returns `void` or `0`, or when guest code invokes `exit(0)`. No recovery action is required; host embedders calling [`VirtualMachine::execute`](../embedding/virtual_machine.md) observe `0`.

### `R0001` - `OutOfMemory`

`RuntimeError::OutOfMemory { requested, available }` (exit code `1`) is raised by [`VirtualHeap`](../memory/virtual_heap.md) when an allocation request (object, array, string, tuple, closure, or constant-pool string interning during `VirtualMachine::try_new`) cannot be satisfied within the configured `heap_size` capacity even after free-block coalescing. `VirtualMachine::try_new` also rejects a combined static and dynamic address space above `0x8000_0000` bytes because the JIT uses the high reference bit to tag function pointers. To recover, either increase `RuntimeOptions::heap_size` only within that address limit (default `64 MiB`), break reference cycles earlier via [`Cycle Collector`](../memory/cycle_collector.md) tuning, or reduce peak live object retention in guest code.

### `R0002` - `StackOverflow`

`RuntimeError::StackOverflow { current_depth, max_depth }` (exit code `2`) triggers in `VirtualMachine::push_frame` when `call_frames.len()` reaches `RuntimeOptions::max_call_stack_depth` (default `65_536`). This prevents unbounded host stack or `register_stack` growth from infinite or deeply nested recursion. Recovery requires eliminating unbounded recursion in guest code (or leveraging tail calls) or raising `max_call_stack_depth` via `RuntimeOptions::with_max_call_stack_depth` / CLI `--max-stack`.

### `R0003` - `DivideByZero`

`RuntimeError::DivideByZero` (exit code `3`) is raised by integer division and modulo instructions when the right-hand divisor operand evaluates to `0`. If enclosed in a matching `try` block, `try_catch_trap` converts it into a thrown `solix.core.ArithmeticException` through [Stack Unwinding](../memory/unwinding.md); otherwise it terminates execution with `R0003`. Guard divisors against zero before dividing.

### `R0004` - `IndexOutOfBounds`

`RuntimeError::IndexOutOfBounds { index, length }` (exit code `4`) triggers when an array, string, or tuple element access, or host register inspection via `VirtualMachine::get_reg` / `set_reg`, attempts to read or write an index `< 0` or `>= length`. Catchable in `try`/`catch` as `solix.core.IndexOutOfBoundsException`; recover by validating collection bounds against `.length` prior to indexing.

### `R0005` - `NullReferenceAccess`

`RuntimeError::NullReferenceAccess` (exit code `5`) is raised when bytecode attempts to read/write a field, invoke a virtual/interface method, or index an array/tuple on a `Value::Null` (or address `0`) reference, or when `VirtualMachine::current_frame` / `pop_frame` is called on an empty call stack. Catchable in guest `try`/`catch` as `solix.core.NullPointerException`; recover by performing null checks before dereferencing nullable references.

### `R0006` - `InvalidCast`

`RuntimeError::InvalidCast { from, to }` (exit code `6`) triggers on `CastCheck` when a runtime object's class (`from`, resolved from `vtable_id` when available) is neither identical to, a subclass of, nor an implementer of the target class/interface (`to`), or when a tagged primitive/string cast fails (displaying Solix type names `int8`..`string` rather than internal tag numbers). When debug source-map metadata is present, `VirtualMachine::format_runtime_error` (used by `solix run`) appends the active call stack with function symbols and `file:line:column` coordinates. `RuntimeError::InvalidVTableAccess { vtable_id }` also maps to `R0006` when a vtable lookup encounters an unregistered or out-of-range `vtable_id`. Catchable in `try`/`catch`; recover by guarding downcasts with `instanceof` before casting.

### `R0007` - `FunctionNotFound`

`RuntimeError::FunctionNotFound { symbol_or_id }` (exit code `7`) is raised when `VirtualMachine::push_frame`, `CallDirect`, or dynamic symbol lookup references a function ID or symbol that does not exist in `RuntimeContext::all_functions` or `symbol_to_function_id`. This typically indicates a mismatched binary or missing native registration; verify all required `.slxb` modules and host native functions are attached to `RuntimeOptions`.

### `R0008` - `EntryPointNotFound`

`RuntimeError::EntryPointNotFound { symbol }` (exit code `8`) occurs when [`VirtualMachine::run`](../embedding/virtual_machine.md) or `invoke_entry` cannot resolve the program's entry point (`Main::main` by default, or the symbol passed to `RuntimeOptions::with_entry_point` / CLI `--entry`). Recover by defining a `public static` entry function or specifying the exact qualified symbol via `--entry`.

### `R0010` - `InvalidOpCode`

`RuntimeError::InvalidOpCode { pc, opcode }` (exit code `10`) is raised when the interpreter encounters an unrecognized 8-bit `opcode` byte at `pc`. This indicates binary corruption or a compiler/runtime version mismatch; rebuild the `.slxb` binary with the matching `solix` toolchain.

### `R0012` - `InvalidStaticOffset`

`RuntimeError::InvalidStaticOffset { offset, total_static }` (exit code `12`) is raised by `GetStatic`, `SetStatic`, or `VirtualMachine::get_static` / `set_static` when `offset >= total_static`. When dynamic static resolution (`GetStaticGlobal` / `SetStaticGlobal`) cannot find a symbol in `RuntimeContext`, `RuntimeError::UnresolvedStaticSymbol { symbol }` (also exit code `12`) is raised with the unresolved symbol name. Ensure all modules are linked into the same `RuntimeContext` so static slot relocation assigns valid global offsets.

### `R0013` - `BinaryLoadError`

`RuntimeError::BinaryLoadError { reason }` (exit code `13`) is emitted during `RuntimeOptions::with_binary_bytes`, `RuntimeContext::load_binary_file`, relocation, or Tier 1 verification whenever `.slxb` deserialization fails, magic/version headers are invalid, `vtable_id` exceeds `MAX_TABLE_ID` (`65_536`), or a relocated `CallInterface` interface ID exceeds `255`. Verify the `.slxb` file path, permissions, and compiler version.

### `R0014` - `UserException`

`RuntimeError::UserException { message }` (exit code `14`) is raised when guest Solix code executes a `throw` statement whose exception is not caught by any enclosing `try`/`catch` block along the call stack. Inspect the exception message and stack trace, or handle the exception in a `catch` block.

### `R0015` - `NativeFunctionError`

`RuntimeError::NativeFunctionError { name, reason }` (exit code `15`) triggers when a registered Rust `NativeFunction` or C-ABI native function fails during invocation or returns an error status. Inspect the native function `name` and `reason` in the host callback or native library implementation.

### `R0016` - `SecurityViolation`

`RuntimeError::SecurityViolation { action }` (exit code `16`) is raised when guest code or a builtin attempts a privileged operation (such as host filesystem access or non-sandboxed native execution) while `RuntimeOptions::sandboxed` is `true`. Disable sandbox mode only for trusted binaries, or avoid restricted host operations in sandboxed workloads.

### `R0017` - `TypeMismatch`

`RuntimeError::TypeMismatch { expected, found }` (exit code `17`) occurs when an instruction or host bridge receives a `Value` variant whose runtime tag does not match `expected` (for example, passing a reference where an integer is required). Recompile with type-checking enabled or fix host `invoke_entry` argument types.

### `R0018` - `AssertionFailed`

`RuntimeError::AssertionFailed { message }` (exit code `18`) is raised when a guest `assert` statement evaluates to `false`. Catchable in test harnesses or `try`/`catch`; inspect the assertion `message` and failing predicate.

### `R0019` - `MemoryLeak`

`RuntimeError::MemoryLeak { unallocated_count, report }` (exit code `19`) is returned by `VirtualMachine::verify_clean_memory()` (and `VirtualHeap::verify_clean_memory()`) during shutdown audits if live guest allocations remain unfreed after releasing `static_slots` and `interned_string_addrs`. Enable [`Cycle Collector`](../memory/cycle_collector.md) (`cycle_collector: true`) or call `collect_cycles()` before shutdown to reclaim cyclic graphs.

### `R0020` - `InvalidEntryPointSignature`

`RuntimeError::InvalidEntryPointSignature { symbol, param_count, reason }` (exit code `20`) triggers in `VirtualMachine::validate_cli_entry_point` (requiring `public`, `int32` or `void` return, and `()` or single `char[]`/`string[]`/`char[][]` parameter) or `VirtualMachine::invoke_entry` (requiring `public` visibility, matching `args.len()`, and primitive/`string`/1D-array types). Update the entry point signature or passed arguments to match the contract.

### `R0022` - `SharedLibraryError`

`RuntimeError::SharedLibraryError { path, reason }` (exit code `22`) is raised by [`RuntimeContext::new`](../embedding/runtime_context.md) or `SharedLibraryLoader` when loading a native `.so`/`.dll`/`.dylib` at `path` fails (missing file, ABI incompatibility, or unresolved symbol). Verify the library path, target architecture, and exported C symbols.

### `R0023` - `DependencyError`

`RuntimeError::DependencyError { reason }` (exit code `23`) occurs during `verify_and_resolve_runtime_dependencies` in `RuntimeContext::new` when a required package dependency cannot be resolved by the `ModuleSolver`, fails SemVer compatibility (`PackageVersion::is_compatible_with`), or fails SHA-256 verification. Install or bundle the matching dependency version.

### `R0024` - `DuplicateSymbolDefinition`

`RuntimeError::DuplicateSymbolDefinition { kind, symbol, first_module, second_module }` (exit code `24`) is raised by [`RuntimeContext::new`](../embedding/runtime_context.md) when two distinct loaded modules define the same non-synthetic, non-generic static variable, class, or function `symbol`. Namespace conflicting definitions under distinct packages or remove duplicate `.slxb` inputs.

### `R0025` - `NativeLibraryChecksumMismatch`

`RuntimeError::NativeLibraryChecksumMismatch { path, expected, actual }` (exit code `25`) triggers in `RuntimeContext::new` when `verify_checksums` is `true` and the SHA-256 digest of the native shared library at `path` does not match `expected` from `BinaryProgram::native_library_checksums`. Rebuild or re-bundle the native library with its matching `.slxb` manifest; `--no-verify` bypasses this check only for local debugging.

### `R0026` - `InvalidOperand`

`RuntimeError::InvalidOperand { operation, reason }` (exit code `26`) is raised when an instruction or native helper receives an invalid operand value (such as a negative allocation length or invalid bit shift/conversion input). Validate operands in guest code prior to the operation.

### `R0027` - `ArrayStoreMismatch`

`RuntimeError::ArrayStoreMismatch { assigned_class, array_element_class }` (exit code `27`) triggers during array element store checks when guest code attempts to store an object instance of class `assigned_class` into an `ArrayRef` whose covariant element class `array_element_class` is not a supertype or implemented interface of `assigned_class`. Catchable in `try`/`catch` as `solix.core.ArrayStoreException`; ensure stored elements are compatible with the array's runtime element type.

### `R0028` - `ThreadInterrupted`

`RuntimeError::ThreadInterrupted { thread_id, reason }` (exit code `28`) triggers when a thread receives a cooperative Stage 1 stop/interrupt signal at a safepoint poll or while parked in `Thread::sleep`, `Thread::sleep_until`, or `Thread::join`. Catchable in `try`/`catch` as `solix.core.ThreadInterruptedException`.

### `R0029` - `ThreadAborted`

`RuntimeError::ThreadAborted { thread_id, reason }` (exit code `29`) triggers when Stage 2 cancellation escalates after the safepoint opcode budget (`--thread-stop-budget` / `set_stop_budget`) or wall-clock fallback (`--thread-stop-timeout-ms` / `set_stop_timeout`) expires, or upon a second `SIGINT`/`SIGTERM` or `Thread::force_abort`. Bypasses all `catch` and `finally` blocks to unwind the thread cleanly.

### `R0030` - `ThreadStateError`

`RuntimeError::ThreadStateError { reason }` (exit code `30`) triggers on invalid `Thread` lifecycle transitions such as double `start()`/`run()`, `join()` on a detached or unstarted thread, self-join (`Thread::current().join()`), a worker that remains alive after `stop()` escalates to Stage 2 and its bounded grace period expires, or a worker panic caught by the thread boundary. Catchable as `solix.core.ThreadStateException`.

### `R0031` - `ThreadSpawnFailed`

`RuntimeError::ThreadSpawnFailed { reason }` (exit code `31`) triggers when the configured active-thread limit is reached or the underlying OS thread cannot be spawned (for example, due to OS thread limits or invalid stack size). Any argument references retained before the spawn attempt are released on failure; cleanup errors are included in the reported reason. Catchable as `solix.core.ThreadStateException`.

### `R0032` - `ThreadDeadlock`

`RuntimeError::ThreadDeadlock { reason }` (exit code `32`) triggers when `Thread::join` or contended `Mutex::write_lock` detects a wait-for cycle (`ThreadA -> ThreadB -> ... -> ThreadA`) in the VM `ThreadManager` wait-for graph. Catchable as `solix.core.ThreadStateException`.

### `R0033` - `LockPoisoned`

`RuntimeError::LockPoisoned { reason }` (exit code `33`) triggers when a thread attempts to acquire a `ReadLock<T>` or `WriteLock<T>` on a `Mutex<T>` whose previous writer was forcefully aborted via `ThreadAbortError` (`vm.pending_abort`), setting `POISON_BIT` (`0x2000_0000`). Catchable as `solix.core.LockPoisonedException` (recoverable via `mutex.clear_poison()`).

### `R0034` - `LockStateError`

`RuntimeError::LockStateError { reason }` (exit code `34`) triggers on invalid lock state transitions: unlocking a `ReadLock<T>` or `WriteLock<T>` that is already unlocked or owned by another thread, acquiring a `ReadLock<T>` while holding a `WriteLock<T>` on the same thread, or recursive `WriteLock<T>` acquisition on a non-reentrant `Mutex<T>`. Catchable as `solix.core.LockStateException`.

### `R0035` - `InstructionBudgetExceeded`

`RuntimeError::InstructionBudgetExceeded { budget, executed }` (exit code `35`) triggers when VM execution exhausts the configured shared instruction / opcode budget (`RuntimeOptions::with_instruction_budget` or CLI `--instruction-budget`). Like `R0029` (`ThreadAborted`), it is uncatchable by guest `try`/`catch` handlers and unwinds all active frames cleanly along the fatal abort path.

### `R0036` - `ControlDisabled`

`RuntimeError::ControlDisabled { operation }` (exit code `36`) is returned to host embedders when a `RuntimeController` operation such as `pause()` or `pause_timeout()` is called on a VM created with `controllable == false` and no active `instruction_budget` or `rate_limit`. Enable control via `RuntimeOptions::with_controllable(true)` or CLI `--controllable`.

---

## References

### Uses / Redirects To
- [Runtime Errors Index](README.md): Parent runtime errors group indexing `R0000`–`R0034` and `E0341`.
- [Virtual Machine Lifecycle (`VirtualMachine`)](../embedding/virtual_machine.md): Maps `RuntimeError` into `execute()` exit codes and runs `verify_clean_memory()`.
- [Interpreter Dispatch](../execution/interpreter.md): Raises fast-path traps (`R0003`–`R0006`, `R0026`, `R0027`) during instruction execution.
- [Virtual Heap](../memory/virtual_heap.md): Raises `R0001` (`OutOfMemory`) and `R0019` (`MemoryLeak`).
- [Stack Unwinding](../memory/unwinding.md): Intercepts trappable `RuntimeError` values when a matching `catch` handler exists.

### Used By / Referenced From
- [Runtime Errors Index](README.md): Parent runtime errors group.
- [Execution Index](../execution/README.md): Summarizes trap conditions encountered during bytecode dispatch.
- [Coordinated Binary Context (`RuntimeContext`)](../embedding/runtime_context.md): Raises loader, dependency, checksum, and duplicate-symbol traps (`R0013`, `R0022`–`R0025`).
