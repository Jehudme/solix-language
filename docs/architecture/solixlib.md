# Solixlib Standard Library Architecture

| Field | Value |
| :--- | :--- |
| **Tier** | Architecture |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/`](../../libraries/solixlib/) |
| **Last Verified** | `2026-12-03` |

## Summary
The Solixlib Architecture defines Solix's bundled standard library (`package solix.*`), delivering essential value types, exceptions, generic collections, streams/filesystem I/O, JSON, compression, cryptography, math, networking, system/VM controls, and time utilities backed where necessary by `__native_solixlib` FFI bindings.

> [!IMPORTANT]
> `solixlib` is distributed pre-compiled as a bundled `.slxp` package bootstrapped automatically into `~/.solix/packages/` on first CLI launch and linked transparently unless `--no-std` is passed to the compiler.

---

## Module Domains

```mermaid
flowchart LR
    Solixlib["solixlib Package"] --> Core["core & primitives"]
    Solixlib --> Colls["collections"]
    Solixlib --> Io["io & streams"]
    Solixlib --> Data["json / compress / crypto"]
    Solixlib --> Sys["math / net / system / time"]
    Solixlib --> Native["solixlib_native (Rust FFI)"]
    Solixlib --> Errors["E0330–E0334 Exceptions"]
```

* **Foundational Types & Exceptions:** `String`, `StringBuilder`, `Optional<ItemType>`, `Result<ValueType, ErrorType>`, primitive wrappers, standard interfaces (`IComparable`, `IEquatable`, `IHashable`, `IIterable`, `IStringable`), and exception hierarchy.
* **Generic Collections:** Dynamic `List`, `LinkedList`, `Stack`, `Queue`, `Deque`, `PriorityQueue`, `CircularBuffer`, `HashMap`, `TreeMap`, `HashSet`, `TreeSet`, `BitSet`, plus `Algorithms` and `Collections` utilities.
* **System, I/O & Protocols:** `Console`, `File`, `Directory`, `Path`, `Resource` (`res://` + filesystem fallback), byte/text streams, `JsonValue`, `Gzip`/`Zlib`/`Deflate`, `Hash`/`Base64`/`Hex`, `Math`/`Random`, TCP/UDP/HTTP networking, `Environment`/`Process`/`Vm`/`VmMetrics`, and structured `time` types (`DateTime`, `Duration`, `Instant`, `Stopwatch`).

---

## References

### Uses / Redirects To
- [Solixlib Specifications Index](../spec/solixlib/README.md) — Entrypoint into packaging and all 10 standard library module groups + error codes.
- [Language Architecture](language.md) — Generics, interfaces, exceptions, and `native` method declarations used across `solixlib`.
- [Compilation Architecture](compilation.md) — Builds `solixlib` via `manifest.yaml` library rules and embeds API AST metadata.
- [Runtime VM Architecture](runtime.md) — Hosts `__native_solixlib` FFI dispatch and VM/cycle-collector controls.

### Used By / Referenced From
- [Architectures Index](README.md) — Top-level architecture hub.
- [Solixlib Specifications Index](../spec/solixlib/README.md) — Child specification tree.
- [Toolchain Architecture](toolchain.md) — Auto-bootstraps bundled `solixlib` into the local package store.
- [Bundled Bootstrap Spec](../spec/toolchain/store/bundled_bootstrap.md) — Toolchain auto-installation mechanics.
- [Hello World Tutorial](../guide/03_hello_world.md) — Uses `solix.io.Console` in first program.
