# Runtime VM Specifications Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/`](../../../crates/solix-runtime/src/) |
| **Last Verified** | `2026-12-03` |

## Summary

The Solix Runtime VM specification tree defines the normative contracts governing how compiled `.slxb` bytecode containers and `.slxp` archives are loaded, verified, initialized, executed, and bridged to native host code. Rather than treating the virtual machine as an opaque interpreter loop, the runtime separates cold startup and verification from hot execution paths so that container parsing, dependency resolution, and static bytecode proofs never share unsafe boundaries with register-window dispatch or machine-code generation.

Every cold-path subsystem—including [container loading](loader/README.md), heap metadata management under [the memory subsystem](memory/README.md), and structured exception unwinding under [the errors subsystem](errors/README.md)—is compiled under `#![forbid(unsafe_code)]`. These pure-Rust gates establish structural invariants before a single guest instruction runs, ensuring that deserialized class tables, relocated function indices, register windows, and branch targets are proven in-bounds ahead of execution.

> [!IMPORTANT]
> Performance-critical dispatch in [the execution engine](execution/README.md), Cranelift JIT trampolines, and C-ABI native bridges enforce `#![deny(unsafe_op_in_unsafe_fn)]` inside leaf runtime modules while loader, verifier, and heap metadata paths remain pure safe Rust under `#![forbid(unsafe_code)]`.

Once the loader and verifier establish those invariants, [the embedding layer](embedding/README.md) hands an immutable, relocated `RuntimeContext` to `VirtualMachine`, which executes topologically ordered `@init` static initializers and dispatches guest code through either the quickened register interpreter or Cranelift-compiled native code. Native plugins and standard library bindings integrate through [the FFI subsystem](ffi/README.md), which enforces ABI layout compatibility and checksum validation before exposing host symbols.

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
- [Loader Index](loader/README.md) — Specifies container deserialization, dependency SHA-256 verification, AOT bytecode verification, topological `@init` execution, and entrypoint resolution.
- [Execution Index](execution/README.md) — Specifies the 64-bit register ISA, `Value` representation, `CallFrame` layout, interpreter loop, instruction quickening, builtins, `NativeRegistry`, and Cranelift JIT.
- [Memory Index](memory/README.md) — Specifies `VirtualHeap`, the 8-byte `BlockHeader`, deterministic ARC reference counting, free-list deallocation, cycle collection, and stack unwinding.
- [FFI Index](ffi/README.md) — Specifies the C-ABI struct layout, dynamic shared library loader, host callbacks, and the C and Rust native plugin SDKs.
- [Embedding Index](embedding/README.md) — Specifies `RuntimeOptions`, `RuntimeContext`, and `VirtualMachine` host construction and invocation APIs.
- [Runtime Errors Index](errors/README.md) — Specifies all runtime trap codes `R0000`–`R0027` and cycle-collector configuration error `E0341`.

### Used By / Referenced From
- [Runtime VM Architecture](../../architecture/runtime.md) — Delegates formal subsystem contracts from the end-to-end runtime architecture monograph to this specification index.
- [Specifications Hub](../README.md) — Lists the runtime specification tree as one of the six normative architecture domains.
- [Loader Index](loader/README.md) — Links back to this root index as its parent runtime specification category.
- [Execution Index](execution/README.md) — Links back to this root index as its parent runtime specification category.
- [Memory Index](memory/README.md) — Links back to this root index as its parent runtime specification category.
- [FFI Index](ffi/README.md) — Links back to this root index as its parent runtime specification category.
- [Embedding Index](embedding/README.md) — Links back to this root index as its parent runtime specification category.
- [Runtime Errors Index](errors/README.md) — Links back to this root index as its parent runtime specification category.
