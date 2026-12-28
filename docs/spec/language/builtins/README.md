# Built-in Prelude Types (`solix.core`)

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../crates/solix-compilation/src/prelude.slx) |
| **Last Verified** | `2026-12-27` |

## Summary

The `docs/spec/language/builtins/` hierarchy specifies every non-attribute built-in class and enum automatically injected into every compilation unit under `package solix.core;` from [`prelude.slx`](../../../../crates/solix-compilation/src/prelude.slx). Built-in attributes and their supporting enums (`Attribute`, `RetentionPolicy`, `AttributeTarget`, `InlineMode`, `JitMode`) are specified under [Built-in Attributes](../attributes/builtins.md).

Because these declarations are injected by the compiler prelude, they are always available without declaring a package dependency or adding an explicit `import`. Each leaf specification documents the public constructors, fields, methods, variants, and runtime-observable contracts backed by the Solix VM.

## Categories

| Category | Built-in Types | Entrypoint |
| :--- | :--- | :--- |
| **Concurrency** | `Thread`, `ThreadState`, `ThreadPriority`, `Atomic<T>`, `Mutex<T>`, `ReadLock<T>`, `WriteLock<T>`, `ConditionVariable` | [concurrency/README.md](concurrency/README.md) |
| **Exceptions** | `Exception`, `RuntimeException`, `ArithmeticException`, `NullPointerException`, `IndexOutOfBoundsException`, `InvalidCastException`, `ArrayStoreException`, `OutOfMemoryException`, `StackOverflowError`, `AssertionError`, `ThreadInterruptedException`, `ThreadAbortError`, `ThreadStateException`, `LockPoisonedException`, `LockStateException` | [exceptions/README.md](exceptions/README.md) |
| **Generic Marker Bounds** | `PrimitiveNumber`, `PrimitiveArray`, `PrimitiveNumberArray` | [markers/README.md](markers/README.md) |
| **Built-in Attributes** | `Attribute`, meta-attributes, compiler hints & diagnostic attributes | [../attributes/builtins.md](../attributes/builtins.md) |

---

## References

### Uses / Redirects To
- [Concurrency Built-ins](concurrency/README.md): `Thread`, `Atomic<T>`, `Mutex<T>`, lock guards, and `ConditionVariable`.
- [Exception Built-ins](exceptions/README.md): Base `Exception` hierarchy and runtime/concurrency exceptions.
- [Generic Marker Bounds](markers/README.md): Compiler-enforced generic type bounds.
- [Built-in Attributes](../attributes/builtins.md): All built-in attributes and meta-attributes in `solix.core`.
- [VM Built-in Intrinsics](../../runtime/execution/builtins.md): Runtime native handlers backing `Thread`, `Atomic`, `Mutex`, and `ConditionVariable`.

### Used By / Referenced From
- [Language Specifications Index](../README.md): Parent language specification category.
