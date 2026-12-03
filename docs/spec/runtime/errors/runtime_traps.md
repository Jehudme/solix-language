# Runtime Trap Codes (`R0000`–`R0027`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/exceptions/errors.rs`](../../../../../crates/solix-runtime/src/exceptions/errors.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Exhaustive reference of every `RuntimeErrorCode` (`R0000`–`R0027`) returned by `VirtualMachine` and surfaced by the Solix CLI.

| Code | Rust Variant | Condition |
| :--- | :--- | :--- |
| **`R0000`** | `Success` | Clean zero-status completion. |
| **`R0001`** | `OutOfMemory` | out of memory: failed to allocate {requested} bytes ({available} bytes available) |
| **`R0002`** | `StackOverflow` | Explicit VM termination or runtime status code. |
| **`R0003`** | `DivideByZero` | division by zero |
| **`R0004`** | `IndexOutOfBounds` | index out of bounds: index {index} is invalid for collection of length {length} |
| **`R0005`** | `NullReferenceAccess` | null reference dereference |
| **`R0006`** | `InvalidCast` | invalid cast: cannot cast instance of '{from}' to '{to}' |
| **`R0007`** | `FunctionNotFound` | function not found: '{symbol_or_id}' |
| **`R0008`** | `EntryPointNotFound` | entry point '{symbol}' not found in loaded binaries |
| **`R0009`** | `InvalidInstruction` | invalid instruction at PC {pc}: raw value 0x{raw:016X} |
| **`R0010`** | `InvalidOpCode` | unrecognized opcode byte 0x{opcode:02X} at PC {pc} |
| **`R0011`** | `InvalidFieldOffset` | invalid field offset {offset} for object of instance size {object_size} |
| **`R0012`** | `InvalidStaticOffset` | invalid static slot offset {offset} (total static partition size {total_static}) |
| **`R0013`** | `BinaryLoadError` | binary load error: {reason} |
| **`R0014`** | `UserException` | unhandled exception: {message} |
| **`R0015`** | `NativeFunctionError` | native call error in '{name}': {reason} |
| **`R0016`** | `SecurityViolation` | security violation: {action} is prohibited in sandboxed mode |
| **`R0017`** | `TypeMismatch` | type mismatch: expected {expected}, found {found} |
| **`R0018`** | `AssertionFailed` | assertion failed: {message} |
| **`R0019`** | `MemoryLeak` | memory leak detected: {unallocated_count} live allocations remaining:\n{report} |
| **`R0020`** | `InvalidEntryPointSignature` | invalid entry point signature in '{symbol}': {reason} |
| **`R0021`** | `ExplicitExit` | Program called exit(code) with non-zero status. |
| **`R0022`** | `SharedLibraryError` | SharedLibraryException: Failed to load library '{path}': {reason} |
| **`R0023`** | `DependencyError` | DependencyException: {reason} |
| **`R0024`** | `DuplicateSymbolDefinition` | Explicit VM termination or runtime status code. |
| **`R0025`** | `NativeLibraryChecksumMismatch` | Explicit VM termination or runtime status code. |
| **`R0026`** | `InvalidOperand` | invalid operand for {operation}: {reason} |
| **`R0027`** | `ArrayStoreMismatch` | Explicit VM termination or runtime status code. |

---

## References

### Uses / Redirects To
- [Runtime Errors Index](README.md) — Parent runtime errors group.
- [Interpreter Dispatch](../execution/interpreter.md) — Produces fast-path `VmTrap` values.
- [Virtual Heap](../memory/virtual_heap.md) — Raises `R0001` OOM traps.

### Used By / Referenced From
- [Runtime Errors Index](README.md) — Parent runtime errors group.
- [Execution Index](../execution/README.md) — Trap conditions during execution.
