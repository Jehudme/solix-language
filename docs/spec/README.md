# Solix Specifications Index

| Field | Value |
| :--- | :--- |
| **Tier** | Specification Hub |
| **Architecture** | All (`language`, `compilation`, `runtime`, `toolchain`, `solixlib`, `cicd`) |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/`](../../crates/), [`ffi/`](../../ffi/), [`libraries/solixlib/`](../../libraries/solixlib/), [`scripts/`](../../scripts/) |
| **Last Verified** | `2026-12-03` |

## Summary
Master specification directory uniting Solix's formal contracts and component reference pages under six domain subdirectories matching the six [Domain Architectures](../architecture/README.md).

> [!NOTE]
> Every file under `docs/spec/` covers one single subject, follows the standard metadata header and callout schema ([GL-0010](../guidelines/authoring-docs.md)), satisfies its Architecture-Specific Ruleset ([GL-0005](../guidelines/authoring-specs.md)), and maintains bidirectional `Uses` / `Used By` links.

---

## Specification Domains

| Specification Tree | Governing Architecture | Focus |
| :--- | :--- | :--- |
| [spec/language/](language/README.md) | [Language Architecture](../architecture/language.md) | Lexical rules, type system, 16 primitives, 13 modifiers, statements & expressions |
| [spec/compilation/](compilation/README.md) | [Compilation Architecture](../architecture/compilation.md) | `manifest.yaml`, dependency solver, compiler inputs, 7 pipeline phases, bundling, outputs & diagnostics |
| [spec/runtime/](runtime/README.md) | [Runtime VM Architecture](../architecture/runtime.md) | Loader/verifier, bytecode ISA, JIT, ARC heap & cycle collection, FFI SDKs, embedding & traps |
| [spec/toolchain/](toolchain/README.md) | [Toolchain Architecture](../architecture/toolchain.md) | CLI dispatcher, package store/caches, 19 subcommands, dev tools & LSP/DAP/VS Code services |
| [spec/solixlib/](solixlib/README.md) | [Solixlib Architecture](../architecture/solixlib.md) | Standard library packaging, core, collections, I/O, JSON, compression, crypto, math, net, system, time & errors |
| [spec/cicd/](cicd/README.md) | [CICD Architecture](../architecture/cicd.md) | GitHub workflows, verification scripts, benchmark harness & release automation |

---

## References

### Uses / Redirects To
- [Language Specifications](language/README.md) — Surface grammar, types, primitives, modifiers, statements & expressions.
- [Compilation Specifications](compilation/README.md) — Config, solver, inputs, pipeline, bundling, binary formats & compiler diagnostics.
- [Runtime Specifications](runtime/README.md) — Loader, VM ISA/JIT, memory, FFI, embedding & runtime traps.
- [Toolchain Specifications](toolchain/README.md) — CLI core, store, commands, tools & editor protocol services.
- [Solixlib Specifications](solixlib/README.md) — Standard library classes, interfaces, native companions & stdlib errors.
- [CICD Specifications](cicd/README.md) — Automation workflows, verification gates, benchmarks & release pipelines.

### Used By / Referenced From
- [Master Documentation Hub](../README.md) — Top-level documentation directory hub.
- [Architectures Index](../architecture/README.md) — Domain architecture index.
