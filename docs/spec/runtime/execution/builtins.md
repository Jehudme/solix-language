# VM Built-in Intrinsics

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/native/builtins.rs`](../../../../crates/solix-runtime/src/native/builtins.rs) |
| **Last Verified** | `2026-12-10` |

## Summary

VM built-in intrinsics provide core language operations—console output (`print`, `println`), runtime assertions (`assert`), Unix epoch timing (`clock`, `now`), and heap-allocated string concatenation (`__builtin_str_concat`)—directly inside the `solix-runtime` host process without loading external `__native_*` shared libraries. By registering these Rust callbacks during virtual machine initialization, Solix guarantees that every program and test harness has deterministic access to essential I/O, diagnostic, and timing primitives regardless of platform dynamic-linking configuration.

Mechanically, [`register_all_builtins`](../../../../crates/solix-runtime/src/native/builtins.rs) populates a [`NativeRegistry`](native_registry.md) with `NativeCallback::Rust` function pointers keyed by canonical and class-qualified names (`Console::print`, `Console::println`). When bytecode invokes a built-in via `CallNativeDirect` or `CallSymbol` in the [Interpreter Dispatch](interpreter.md) loop, the VM passes a mutable `VirtualMachine` reference and the argument slice from `register_stack` directly to the Rust handler, bypassing `SolixCValue` C-ABI marshaling. Additionally, the [Cranelift JIT](jit/README.md) compiler recognizes `Math::sqrt` and `sqrt` at `CallSymbol` sites with `float64` operands and lowers them directly to the hardware `fsqrt` instruction, as specified in [Cranelift Codegen](jit/codegen.md).

> [!NOTE]
> Built-in handlers operate entirely within `#![forbid(unsafe_code)]`. All heap reads for string formatting and heap allocations for concatenated strings pass through the bounds-checked `VirtualHeap` APIs documented in [Virtual Heap](../memory/virtual_heap.md).

---

## Memory-Safety Boundary & Dispatch Path

Because `crates/solix-runtime/src/native/builtins.rs` enforces `#![forbid(unsafe_code)]`, built-in functions cannot dereference raw pointers or bypass `VirtualHeap` bounds checks. Each handler has the `NativeFunction` signature `fn(&mut VirtualMachine, &[Value]) -> Result<Value, RuntimeError>`, receiving the active VM instance and a slice of tagged or unboxed runtime values conforming to the [Value Model](value_model.md).

At context creation, `NativeRegistry::with_builtins()` invokes `register_all_builtins` before any host overrides or dynamic shared libraries are registered. Because `NativeRegistry` stores callbacks in a `HashMap<String, NativeCallback>`, host embedders or loaded `__native_*` modules can override a built-in symbol if explicitly registered later, while standard programs resolve built-ins directly during `RuntimeContext` linking (`CallNativeDirect`) or on first `CallSymbol` execution via [Inline Quickening](quickening.md).

| Registered Symbol | Rust Handler | Return `Value` | Primary Behavior |
| :--- | :--- | :--- | :--- |
| `print`, `Console::print` | `builtin_print` | `Value::Null` | Formats space-separated arguments to `output_sink` or `stdout` without a trailing newline |
| `println`, `Console::println` | `builtin_println` | `Value::Null` | Formats space-separated arguments to `output_sink` or `stdout` followed by a newline |
| `assert` | `builtin_assert` | `Value::Null` | Traps with `RuntimeError::AssertionFailed` if the first argument is falsy |
| `clock`, `now` | `builtin_clock` | `Value::I64` | Returns milliseconds elapsed since `UNIX_EPOCH` as a signed 64-bit integer |
| `__builtin_str_concat` | `builtin_str_concat` | `Value::Ref` | Formats two arguments, concatenates their text, and allocates a `BlockTag::String` |
| `__builtin_str_concat_n` | `builtin_str_concat_n` | `Value::Ref` | Formats three or more chained `+` operands into a single `BlockTag::String` allocation |

---

## Value Formatting & Console Output Intrinsics

The `format_vm_value` helper converts any runtime `Value` into a human-readable Rust `String` for console output, assertion messages, and string concatenation. For scalar values (`Null`, `Bool`, `I32`, `I64`, `F64`, `FnPtr`) and null references (`Value::Ref(0)`), formatting delegates to `Value`'s `Display` implementation.

When `val` is a non-null `Value::Ref(addr)`, `format_vm_value` inspects the `BlockHeader` via `vm.heap.read_header(addr)`. If `header.tag` is `BlockTag::String`, it reads the UTF-8 payload directly using `vm.heap.read_string(addr)`. If `header.tag` is `BlockTag::Object` or `BlockTag::ObjectPod`, it reads the 32-bit `vtable_id` at payload offset `+0` and checks whether the resolved `ClassDef.symbol` ends with `"String"`; when true, it reads the 64-bit word at payload offset `+8` (the boxed inner string reference), verifies that the target block carries `BlockTag::String`, and returns that inner string's text. Any other heap object falls back to `"{val} (tag={tag})"`.

Both `builtin_print` and `builtin_println` format every argument in `args` and join them with single ASCII spaces (`" "`). Output routing honors `vm.output_sink` when an embedder has installed a custom capture callback, passing `(text, is_newline)` to the sink; otherwise, `builtin_print` writes via Rust `print!` and `builtin_println` writes via `println!`. Regardless of sink configuration, both functions record output in `vm.stdout`: `builtin_println` pushes a new line entry, whereas `builtin_print` appends to the last entry in `vm.stdout` (or pushes a new entry if `vm.stdout` is empty). Both return `Ok(Value::Null)`.

---

## Assertions, Wall-Clock Timing & String Concatenation

`builtin_assert` evaluates `args.first().is_some_and(Value::is_truthy)`. When the condition is truthy, execution continues and returns `Ok(Value::Null)`. When the condition is falsy or no arguments are supplied, `builtin_assert` constructs a diagnostic message by formatting `args[1]` with `format_vm_value` if present, or falling back to `"assertion failed in guest VM"`, and returns `Err(RuntimeError::AssertionFailed { message })`. The interpreter converts this error into a runtime trap documented in [Runtime Traps](../errors/runtime_traps.md).

`builtin_clock` (registered under both `"clock"` and `"now"`) queries `SystemTime::now().duration_since(UNIX_EPOCH)` and returns `Ok(Value::I64(duration.as_millis() as i64))`. If the host system clock precedes the Unix epoch, it returns `Err(RuntimeError::NativeFunctionError { name: "clock", reason })`.

`builtin_str_concat` implements runtime string concatenation by formatting `args.first()` and `args.get(1)` with `format_vm_value` (defaulting missing arguments to `""`), joining them into a contiguous byte buffer, and calling `vm.heap.allocate(bytes.len(), BlockTag::String)` followed by `vm.heap.write_bytes(addr, bytes)`. It returns `Ok(Value::Ref(addr))` with an initial reference count of `1`, allowing the ARC subsystem to manage the newly allocated string's lifetime. For left-associative string `+` chains of length `3..=32`, the emitter flattens the operands into a single `CallSymbol "__builtin_str_concat_n"` backed by `builtin_str_concat_n`, which formats every argument into one heap-allocated string buffer without intermediate allocations.

> [!WARNING]
> Because `builtin_str_concat` allocates on `vm.heap`, calling it when the heap is exhausted propagates `RuntimeError::OutOfMemory` (`R0005`). When invoked from Cranelift JIT code via `rt_call_symbol_slow`, the [Slow-Path Bridge](jit/slow_path_bridge.md) refreshes `JitContext.heap_ptr` and `bump_limit` upon return in case the underlying buffer moved or grew.

---

## Math Intrinsics & JIT Lowering Boundary

Unlike I/O and heap-allocating helpers in `builtins.rs`, scalar floating-point math intrinsics such as `Math::sqrt` (or unqualified `sqrt`) are intercepted directly in [Cranelift Codegen](jit/codegen.md) when a `CallSymbol` instruction has `arg_count == 1`, an inferred `RegType::F64` argument, and a `RegType::F64` destination. In that case, the JIT emits Cranelift's native `sqrt` IR instruction without entering `NativeRegistry` or `JitContext` trampolines. Outside JIT-compiled code—or when argument types are not statically `F64`—math calls resolve through `NativeRegistry` and standard library bindings.

## `solix.core.Thread` Native Builtins

All 46 `Thread::native_*` methods declared in `prelude.slx` are auto-registered by `register_thread_builtins` in `crates/solix-runtime/src/native/thread_builtins.rs` (invoked from `register_all_builtins`). They bridge guest `Thread` instances and static queries (`Thread::start`, `Thread::run`, `Thread::join`, `Thread::stop`, `Thread::sleep`, `Thread::set_priority`, `Thread::set_affinity`, `Thread::all_threads`, `Thread::stop_all`, etc.) to `VirtualMachine::thread_manager`, per-thread OS handles, and wait-for deadlock detection. Asynchronous worker startup is gated until its OS join handle is published, so a short-lived worker cannot terminate before a concurrent join can take and reap that handle.

`Thread::stop`, `Thread::stop_all`, RAII thread cleanup, and VM shutdown wait for cooperative Stage 1 cancellation, escalate to Stage 2 after the configured timeout, and allow one additional bounded interval for termination. If a worker remains active, the operation returns `ThreadStateError` rather than blocking indefinitely; host callbacks must cooperate because Rust cannot safely terminate arbitrary native code.

Worker boundaries catch Rust panics, record an uncaught `ThreadStateError`, release retained entry references, finalize thread state, and wake joiners instead of leaving the thread permanently active.

Thread entry values and uncaught handlers must be successfully retained before a start is committed; partial retains are rolled back on failure. `Thread::get_exception` propagates a failed retain instead of exposing an unowned exception reference.

Forced abort uses an atomic lifecycle transition and never overwrites `Terminated`, preserving consistent join and active-thread accounting during shutdown races.

Detaching synchronizes with join-handle publication and drops the OS join handle immediately, including when detach precedes start. Owning `Thread` destruction removes its VM registry entry after required cleanup; non-owning aliases do not remove another object's handle.

Thread startup reserves the configured active-thread limit atomically; concurrent starts cannot collectively exceed it, and the main VM thread is included in the count.

Daemon status and stack size updates share a per-thread configuration lock with startup. Setters reject changes once the thread leaves `New`, keeping non-daemon accounting and OS stack configuration consistent.

## `solix.core` Synchronization Native Builtins (`Atomic`, `Mutex`, `ConditionVariable`)

`register_sync_builtins` in `crates/solix-runtime/src/native/sync_builtins.rs` registers the slow-path and interpreter fallback natives for `Atomic<T>`, `Mutex<T>`, `ReadLock<T>`, `WriteLock<T>`, and `ConditionVariable`. Uncontended `Atomic<T>` and `Mutex<T>` operations are intercepted inline by [Cranelift Codegen](jit/codegen.md), while contended locks and `ConditionVariable` waits park interruptibly on `VmSyncWaitQueue` instances managed by `ThreadManager` (`ThreadState::Waiting` for STW cycle-collector safety, `2ms` safepoint slices for Stage 1/2 cancellation, and wait-for deadlock edge tracking).

`ConditionVariable::notify_one` grants a wake credit only when a waiter has registered before releasing its associated `WriteLock`; unused notifications do not persist and cannot spuriously release a later wait.

---

## References

### Uses / Redirects To
- [Native Registry](native_registry.md) — Registers and resolves all built-in symbols via `NativeRegistry::with_builtins` and `register_all_builtins`.
- [Value Model](value_model.md) — Defines the `Value` variants formatted by `format_vm_value` and returned by built-ins.
- [Virtual Heap](../memory/virtual_heap.md) — Provides safe `read_header`, `read_string`, `allocate`, and `write_bytes` operations used by `format_vm_value` and `builtin_str_concat`.
- [Runtime Traps](../errors/runtime_traps.md) — Specifies how `AssertionFailed`, `OutOfMemory`, and `NativeFunctionError` propagate as VM traps.
- [Cranelift Codegen](jit/codegen.md) — Documents direct `fsqrt` lowering for `Math::sqrt` and `sqrt` in JIT-compiled functions.

### Used By / Referenced From
- [Execution Index](README.md) — Lists built-in intrinsics as part of the VM execution subsystem.
- [Interpreter Dispatch](interpreter.md) — Dispatches `CallNativeDirect` and `CallSymbol` invocations to registered built-in handlers.
- [Inline Quickening](quickening.md) — Quickens `CallSymbol` sites targeting built-in functions into `CallNativeDirect`.
- [JIT Slow-Path Bridge](jit/slow_path_bridge.md) — Invokes built-ins from JIT code through `rt_call_slow` and `rt_call_symbol_slow`.
