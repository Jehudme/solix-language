# Solix Specifications Index

| Field | Value |
| :--- | :--- |
| **Tier** | Specification Hub |
| **Architecture** | All (`language`, `compilation`, `runtime`, `toolchain`, `solixlib`, `cicd`) |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/`](../../crates/), [`ffi/`](../../ffi/), [`libraries/solixlib/`](../../libraries/solixlib/), [`scripts/`](../../scripts/) |
| **Last Verified** | `2026-12-03` |

## Summary

The Solix Specifications Index is the normative reference hub uniting every single-subject contract in the Solix ecosystem beneath six domain trees aligned directly with the [Domain Architectures](../architecture/README.md). Whereas each architecture monograph explains end-to-end system topology, crate isolation, and design rationale across hundreds of lines of continuous narrative, `docs/spec/` partitions those domains into focused directory hierarchies where each folder `README.md` introduces its subsystem and each leaf specification defines exact grammars, invariants, binary layouts, command flags, public APIs, or workflow rules.

Splitting specifications into six orthogonal trees keeps language semantics, compiler internals, VM execution, CLI/IDE tooling, standard library contracts, and CI/CD automation decoupled cleanly. Syntax rules and type-system semantics under [spec/language/](language/README.md) govern surface code without leaking bytecode offsets; [spec/compilation/](compilation/README.md) translates `manifest.yaml` configurations, SemVer dependencies, semantic binder passes, and native bridges into `.slxb` and `.slxp` containers; and [spec/runtime/](runtime/README.md) specifies container verification, the 64-bit register ISA, Cranelift JIT tiers, deterministic ARC heap reclamation, and C/Rust FFI boundaries.

Surrounding the core language and execution stack, [spec/toolchain/](toolchain/README.md) defines the `solix` CLI dispatcher, `~/.solix/packages/` store, all 19 CLI subcommands, and LSP/DAP/VS Code protocol services; [spec/solixlib/](solixlib/README.md) specifies the bundled standard library namespaces and `__native_solixlib` companion crate; and [spec/cicd/](cicd/README.md) documents GitHub Actions workflows, verification gates, cross-language benchmarks, and release automation. Every page follows the prose-first standards in [GL-0010](../guidelines/authoring-docs.md) and [GL-0005](../guidelines/authoring-specs.md), weaving gradual contextual redirects directly into explanatory text alongside symmetric `Uses` / `Used By` links.

> [!NOTE]
> New contributors looking for hands-on walkthroughs before diving into formal contracts should start in [User Guides](../guide/README.md), while systems engineers seeking end-to-end architectural flow should read the corresponding monograph in [Domain Architectures](../architecture/README.md) first.

---

## Specification Domains

| Specification Tree | Governing Architecture | Focus |
| :--- | :--- | :--- |
| [spec/language/](language/README.md) | [Language Architecture](../architecture/language.md) | Lexical rules, type system, 16 primitives, 14 modifiers, statements & expressions |
| [spec/compilation/](compilation/README.md) | [Compilation Architecture](../architecture/compilation.md) | `manifest.yaml`, dependency solver, compiler inputs, 7 pipeline phases, bundling, outputs & diagnostics |
| [spec/runtime/](runtime/README.md) | [Runtime VM Architecture](../architecture/runtime.md) | Loader/verifier, bytecode ISA, JIT, ARC heap & cycle collection, FFI SDKs, embedding & traps |
| [spec/toolchain/](toolchain/README.md) | [Toolchain Architecture](../architecture/toolchain.md) | CLI dispatcher, package store/caches, 19 subcommands, dev tools & LSP/DAP/VS Code services |
| [spec/solixlib/](solixlib/README.md) | [Solixlib Architecture](../architecture/solixlib.md) | Standard library packaging, core, collections, I/O, JSON, compression, crypto, math, net, system, time & errors |
| [spec/cicd/](cicd/README.md) | [CICD Architecture](../architecture/cicd.md) | GitHub workflows, verification scripts, benchmark harness & release automation |

---

## References

### Uses / Redirects To
- [Language Specifications](language/README.md) — Surface grammar, static types, 16 built-in primitives, 14 modifiers, statements, and expressions.
- [Compilation Specifications](compilation/README.md) — Manifest configuration, solver, compiler inputs, pipeline passes, bundling, binary formats, and compiler diagnostics.
- [Runtime Specifications](runtime/README.md) — Container loader, register VM ISA and JIT, ARC heap memory, FFI SDKs, host embedding, and runtime traps.
- [Toolchain Specifications](toolchain/README.md) — CLI core dispatcher, local package store, 19 subcommands, standalone developer tools, and LSP/DAP/VS Code services.
- [Solixlib Specifications](solixlib/README.md) — Bundled standard library classes, collections, I/O, networking, system/time modules, native companions, and `E0330`–`E0334` errors.
- [CICD Specifications](cicd/README.md) — GitHub Actions workflows, parity and security verification gates, benchmark harness, and release publishing pipelines.

### Used By / Referenced From
- [Master Documentation Hub](../README.md) — Routes readers from the top-level documentation portal into all six normative specification trees.
- [Architectures Index](../architecture/README.md) — Connects each Domain Architecture monograph downward to its formal specification hierarchy.
