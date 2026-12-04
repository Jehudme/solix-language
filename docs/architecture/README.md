# Solix Domain Architectures

| Field | Value |
| :--- | :--- |
| **Tier** | Architecture Index |
| **Architecture** | All (`language`, `compilation`, `runtime`, `toolchain`, `solixlib`, `cicd`) |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/`](../../crates/), [`ffi/`](../../ffi/), [`libraries/solixlib/`](../../libraries/solixlib/), [`.github/`](../../.github/) |
| **Last Verified** | `2026-12-03` |

## Summary

The Solix platform separates cleanly into six orthogonal domain architectures so language design, deterministic compilation, safe runtime execution, developer ergonomics, standard library evolution, and release automation remain decoupled behind explicit contracts. Rather than concentrating syntax parsing, bytecode emission, VM scheduling, package downloads, and CLI flags inside one monolithic driver, each architectural domain owns strict Rust workspace crates, clear intermediate representations, and hard safety boundaries verified continuously in CI.

At the foundation, the [Language Architecture](language.md) defines the statically typed, class-oriented surface syntax and deterministic RAII ownership semantics consumed by frontend analyzers. Those rules flow into the `#![forbid(unsafe_code)]` kernel of the [Compilation Architecture](compilation.md), which translates declarative `manifest.yaml` configurations and `.slx` translation units into content-addressed `.slxb` register bytecode containers and cross-platform `.slxp` distribution archives. Once packaged or invoked directly, the [Runtime VM Architecture](runtime.md) executes those containers inside a verified 64-bit register virtual machine equipped with tiered or eager Cranelift `0.138` JIT compilation, immediate deterministic ARC reclamation (`~ClassName()`), bounded cycle collection, and C/Rust FFI bridges.

Developer tooling, standard libraries, and automated release engineering wrap those three execution layers without diluting core crate boundaries. The [Toolchain Architecture](toolchain.md) exposes the unified `solix` CLI binary, local content-addressed package store, embedded offline HTML portal (`solix wiki`), LSP 3.17 language server, DAP debugger, and VS Code extension; the [Solixlib Architecture](solixlib.md) supplies bundled standard library namespaces backed selectively by the `solixlib_native` Rust FFI companion crate; and the [CICD Architecture](cicd.md) automates cross-OS test matrices, supply-chain security audits, documentation parity verification, benchmark comparisons, Dependabot automation, and the `dev -> master` release train. Every architecture monograph explains its full end-to-end mechanics in depth and redirects gradually into the formal contracts organized under [`docs/spec/`](../spec/README.md).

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

> [!TIP]
> Start with the domain monograph matching your subsystem below. Each monograph explains how that entire pillar works from first principles and links gradually to exact single-subject specifications whenever you need grammar productions, binary byte offsets, CLI flags, or error catalogs.

---

## Architecture Catalog

| Architecture | Scope & Ownership | Architecture Monograph | Specifications Tree |
| :--- | :--- | :--- | :--- |
| **Language** | Lexical rules, static type system, primitives, modifiers, declarations, control flow & expressions | [language.md](language.md) | [spec/language/](../spec/language/README.md) |
| **Compilation** | Project config (`manifest.yaml`), dependency solver, 7-phase compiler, `.slxb`/`.slxp` bundling & diagnostics | [compilation.md](compilation.md) | [spec/compilation/](../spec/compilation/README.md) |
| **Runtime** | Container loading/verification, 64-bit register VM, Cranelift JIT, ARC heap, FFI SDKs, embedding & runtime traps | [runtime.md](runtime.md) | [spec/runtime/](../spec/runtime/README.md) |
| **Toolchain** | Unified `solix` CLI driver, package store/caches, 19 subcommands, formatter/doc/wiki tools, LSP, DAP & VS Code | [toolchain.md](toolchain.md) | [spec/toolchain/](../spec/toolchain/README.md) |
| **Solixlib** | Standard library packages (`core`, `collections`, `io`, `json`, `compress`, `crypto`, `math`, `net`, `system`, `time`) & native companion | [solixlib.md](solixlib.md) | [spec/solixlib/](../spec/solixlib/README.md) |
| **CICD** | GitHub Actions workflows, security/doc verification gates, cross-language benchmarks & release pipelines | [cicd.md](cicd.md) | [spec/cicd/](../spec/cicd/README.md) |

---

## References

### Uses / Redirects To
- [Language Architecture](language.md) — Explains Solix lexical structure, static nominal/structural types, modifiers, statements, expressions, and ownership semantics end-to-end.
- [Compilation Architecture](compilation.md) — Explains `manifest.yaml` resolution, dependency graphs, `#![forbid(unsafe_code)]` compiler passes, native bridges, and binary packaging.
- [Runtime VM Architecture](runtime.md) — Explains bytecode verification, relocation, register ISA dispatch, Cranelift JIT compilation, deterministic ARC memory, and C/Rust FFI bridges.
- [Toolchain Architecture](toolchain.md) — Explains the CLI driver, local package store, 19 user subcommands, embedded portal builder, LSP 3.17, DAP, and VS Code integration.
- [Solixlib Architecture](solixlib.md) — Explains bundled standard library namespaces, `solixlib_native` FFI boundaries, ARC collections semantics, and `E0330`–`E0334` diagnostics.
- [CICD Architecture](cicd.md) — Explains workflow orchestration, security and documentation parity gates, performance benchmarks, Dependabot automation, and production releases.

### Used By / Referenced From
- [Master Documentation Hub](../README.md) — Routes contributors and readers from the documentation entry portal into all six domain architectures.
- [Repository Root README](../../README.md) — Links repository visitors directly to the core architectural pillars.
