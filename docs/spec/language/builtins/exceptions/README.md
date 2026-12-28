# Exception Built-in Types (`solix.core`)

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx) |
| **Last Verified** | `2026-12-27` |

## Summary

All throwable and catchable exception types in Solix derive from `solix.core.Exception`. Note that `ThreadAbortError` extends `Exception` directly (not `RuntimeException`) and cannot be caught in user `catch` blocks.

During unwinding, matching `catch` handlers execute in declaration order, `finally` blocks run deterministically, and destructors release ARC-managed resources including lock guards. Held `WriteLock<T>` guards poison their parent `Mutex<T>` when unwound by `ThreadAbortError`.

## Hierarchy

| Type | Superclass | Specification |
| :--- | :--- | :--- |
| `Exception` | - | [exception.md](exception.md) |
| `RuntimeException` | `Exception` | [runtime_exception.md](runtime_exception.md) |
| `ArithmeticException` | `RuntimeException` | [arithmetic_exception.md](arithmetic_exception.md) |
| `NullPointerException` | `RuntimeException` | [null_pointer_exception.md](null_pointer_exception.md) |
| `IndexOutOfBoundsException` | `RuntimeException` | [index_out_of_bounds_exception.md](index_out_of_bounds_exception.md) |
| `InvalidCastException` | `RuntimeException` | [invalid_cast_exception.md](invalid_cast_exception.md) |
| `ArrayStoreException` | `RuntimeException` | [array_store_exception.md](array_store_exception.md) |
| `OutOfMemoryException` | `RuntimeException` | [out_of_memory_exception.md](out_of_memory_exception.md) |
| `StackOverflowError` | `RuntimeException` | [stack_overflow_error.md](stack_overflow_error.md) |
| `AssertionError` | `RuntimeException` | [assertion_error.md](assertion_error.md) |
| `ThreadInterruptedException` | `RuntimeException` | [thread_interrupted_exception.md](thread_interrupted_exception.md) |
| `ThreadAbortError` | `Exception` | [thread_abort_error.md](thread_abort_error.md) |
| `ThreadStateException` | `RuntimeException` | [thread_state_exception.md](thread_state_exception.md) |
| `LockPoisonedException` | `ThreadStateException` | [lock_poisoned_exception.md](lock_poisoned_exception.md) |
| `LockStateException` | `ThreadStateException` | [lock_state_exception.md](lock_state_exception.md) |

---

## References

### Uses / Redirects To
- [Built-in Prelude Types](../README.md): Parent index of `solix.core` built-ins.
- [Exception](exception.md): Root exception class.
- [RuntimeException](runtime_exception.md): Base class for recoverable runtime exceptions.
- [Runtime Unwinding](../../../runtime/memory/unwinding.md): How exceptions unwind stack frames and run `finally` blocks.

### Used By / Referenced From
- [Built-in Prelude Types](../README.md): Links exception built-ins alongside concurrency and marker bounds.
- [Error Handling Guide](../../../../guide/10_error_handling.md): Hands-on usage guide for `try`/`catch`/`finally` and built-in exceptions.
