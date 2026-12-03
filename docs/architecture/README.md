# Solix Domain Architectures

| Field | Value |
| :--- | :--- |
| **Tier** | Architecture Index |
| **Architecture** | All (`language`, `compilation`, `runtime`, `toolchain`, `solixlib`, `cicd`) |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/`](../../crates/), [`ffi/`](../../ffi/), [`libraries/solixlib/`](../../libraries/solixlib/), [`.github/`](../../.github/) |
| **Last Verified** | `2026-12-03` |

## Summary
Master index of Solix's six top-level domain architectures. Each architecture document explains what its subsystem does, why it exists, how components interact, and routes readers directly to single-subject specifications under [`docs/spec/`](../spec/README.md).

```mermaid
flowchart LR
    Toolchain["Toolchain Architecture"] --> Compilation["Compilation Architecture"]
    Toolchain --> Runtime["Runtime VM Architecture"]
    Toolchain --> Solixlib["Solixlib Architecture"]
    Language["Language Architecture"] --> Compilation
    Language --> Runtime
    Compilation --> Runtime
    Solixlib --> Compilation
    Solixlib --> Runtime
    CICD["CICD Architecture"] --> Toolchain
    CICD --> Solixlib
```

---

## Architecture Catalog

| Architecture | Scope & Ownership | Architecture Doc | Specifications Tree |
| :--- | :--- | :--- | :--- |
| **Language** | Lexical rules, type system, primitives, modifiers, statements & expressions | [language.md](language.md) | [spec/language/](../spec/language/README.md) |
| **Compilation** | Project config (`manifest.yaml`), dependency solver, 7-phase compiler, `.slxb`/`.slxp` bundling & diagnostics | [compilation.md](compilation.md) | [spec/compilation/](../spec/compilation/README.md) |
| **Runtime** | Container loading/verification, 64-bit register VM, Cranelift JIT, ARC heap, FFI SDKs, embedding & runtime traps | [runtime.md](runtime.md) | [spec/runtime/](../spec/runtime/README.md) |
| **Toolchain** | Unified `solix` CLI driver, package store/caches, 19 subcommands, formatter/doc/wiki tools, LSP, DAP & VS Code | [toolchain.md](toolchain.md) | [spec/toolchain/](../spec/toolchain/README.md) |
| **Solixlib** | Standard library packages (`core`, `collections`, `io`, `json`, `compress`, `crypto`, `math`, `net`, `system`, `time`) & native companion | [solixlib.md](solixlib.md) | [spec/solixlib/](../spec/solixlib/README.md) |
| **CICD** | GitHub Actions workflows, security/doc verification gates, cross-language benchmarks & release automation | [cicd.md](cicd.md) | [spec/cicd/](../spec/cicd/README.md) |

---

## References

### Uses / Redirects To
- [Language Architecture](language.md) — Core Solix syntax, types, and semantic model.
- [Compilation Architecture](compilation.md) — `manifest.yaml`, solver, compiler phases, bundling & binary formats.
- [Runtime VM Architecture](runtime.md) — Bytecode verification, VM dispatch, Cranelift JIT, ARC memory & FFI.
- [Toolchain Architecture](toolchain.md) — CLI dispatcher, store, commands, formatter, doc/wiki tools & IDE services.
- [Solixlib Architecture](solixlib.md) — Standard library classes and runtime native bindings.
- [CICD Architecture](cicd.md) — Continuous integration, security scanning, benchmarks & release pipelines.

### Used By / Referenced From
- [Master Documentation Hub](../README.md) — Top-level documentation directory hub.
- [Repository Root README](../../README.md) — Project overview entry link.
