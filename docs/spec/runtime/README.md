# Runtime VM Specifications Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/`](../../../../crates/solix-runtime/src/) |
| **Last Verified** | `2026-12-03` |

## Summary
Organizes all normative specifications for container loading, bytecode verification, 64-bit register VM dispatch, Cranelift JIT codegen, ARC heap management, FFI SDKs, embedding APIs, and runtime traps.

> [!IMPORTANT]
> Performance-critical dispatch, JIT trampolines, and FFI ABI bridges enforce `#![deny(unsafe_op_in_unsafe_fn)]` inside leaf runtime modules while loader/verifier/heap metadata paths remain pure safe Rust.

## Runtime Subsystems

| Group | Scope | Link |
| :--- | :--- | :--- |
| **Loader** | Binary deserialization, dependency SHA-256 verification, bytecode verifier, `@init` & entrypoint resolution | [loader/README.md](loader/README.md) |
| **Execution** | 64-bit ISA, `Value`, 32B `CallFrame`, interpreter, quickening, builtins, `NativeRegistry` & Cranelift JIT | [execution/README.md](execution/README.md) |
| **Memory** | `VirtualHeap`, 8B `BlockHeader`, deterministic ARC, free-list deallocator, cycle collector & unwinder | [memory/README.md](memory/README.md) |
| **FFI** | C-ABI layout, shared library loader, host callbacks, C SDK (`solix_ffi.h`) & Rust SDK (`solix-ffi`) | [ffi/README.md](ffi/README.md) |
| **Embedding** | `RuntimeOptions`, `RuntimeContext` & `VirtualMachine` host lifecycle APIs | [embedding/README.md](embedding/README.md) |
| **Errors** | Runtime traps `R0000`–`R0027` & cycle configuration error `E0341` | [errors/README.md](errors/README.md) |

---

## References

### Uses / Redirects To
- [Loader Index](loader/README.md) — Container verification and initialization.
- [Execution Index](execution/README.md) — ISA, VM dispatch, quickening & Cranelift JIT.
- [Memory Index](memory/README.md) — VirtualHeap, ARC, cycle collection & unwinding.
- [FFI Index](ffi/README.md) — C and Rust native plugin SDKs.
- [Embedding Index](embedding/README.md) — Host VM construction and invocation APIs.
- [Runtime Errors Index](errors/README.md) — Trap codes `R0000`–`R0027` & `E0341`.

### Used By / Referenced From
- [Runtime VM Architecture](../../architecture/runtime.md) — Parent domain architecture.
- [Specifications Hub](../README.md) — Top-level specification tree.
- [Loader Index](loader/README.md) — Child group.
- [Execution Index](execution/README.md) — Child group.
- [Memory Index](memory/README.md) — Child group.
- [FFI Index](ffi/README.md) — Child group.
- [Embedding Index](embedding/README.md) — Child group.
- [Runtime Errors Index](errors/README.md) — Child group.
